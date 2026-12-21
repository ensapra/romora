//! Sandboxed Addon scripts, in Rhai (https://rhai.rs). A script only turns data into data:
//! it gets what Romora fetched for it and returns entries or releases. It can't open files,
//! reach the network, load modules or `eval` code, and its operations, sizes, nesting and
//! running time are capped, so a broken or hostile script fails alone.

use std::time::{Duration, Instant};

use rhai::{Dynamic, Engine, Scope};
use serde_json::Value;

/// Far above what reading a few thousand catalog entries takes.
const MAX_OPERATIONS: u64 = 200_000_000;
/// Unoptimized test builds run scripts many times slower, so they get more time; the app
/// (a release build) keeps the tight limit. Cargo also optimizes the interpreter
/// in dev/test builds so growing catalogs can be checked within this budget.
const MAX_TIME: Duration = Duration::from_secs(if cfg!(debug_assertions) { 180 } else { 20 });
/// Items in one array or map. Quiver's release status alone has well over 50,000; answers are
/// already capped at 48 MB when fetched.
const MAX_ITEMS: usize = 2_000_000;
/// One string can be as large as anything fetched for the script (RecompLauncher's catalog
/// passed the old 8 MB limit in December 2026), so a source growing never breaks its Addon
/// before the fetch limit does.
const MAX_STRING: usize = super::fetch::MAX_BYTES;

fn engine(started: Instant) -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(MAX_OPERATIONS)
        .set_max_call_levels(48)
        .set_max_expr_depths(96, 48)
        .set_max_string_size(MAX_STRING)
        .set_max_array_size(MAX_ITEMS)
        .set_max_map_size(MAX_ITEMS)
        .set_strict_variables(true);
    e.disable_symbol("eval");
    e.on_print(|s| log::debug!("addon script: {s}"));
    e.on_debug(|s, _, _| log::debug!("addon script: {s}"));
    e.on_progress(move |_| (started.elapsed() > MAX_TIME).then(|| Dynamic::from("took too long")));
    e.register_fn("github_repo", github_repo);
    e.register_fn("glob_regex", glob_regex);
    e.register_fn("iso_date", iso_date);
    e.register_fn("console_slug", console_slug);
    e.register_fn("parse_json", parse_json);
    e.register_fn("url_encode", url_encode);
    e.register_fn("strip_accents", strip_accents);
    // Romora's one rule for "same game" titles (tags, articles, accents, numerals).
    e.register_fn("same_title", |a: &str, b: &str| crate::titles::same(a, b));
    // Sources written in JavaScript send times as floats.
    e.register_fn("iso_date", |ms: f64| iso_date(ms as i64));
    e
}

/// Compiles a script without running it, to refuse a broken Addon before it is installed.
pub fn check(source: &str) -> Result<(), String> {
    engine(Instant::now()).compile(source).map(|_| ()).map_err(|e| format!("script: {e}"))
}

/// Calls `function(args…)` in `source` and returns what it returns, as JSON.
pub fn call(source: &str, function: &str, args: Vec<Value>) -> Result<Value, String> {
    call_compiled(&compile(source)?, function, args)
}

/// A script compiled once, to call many times (picture Addons run once per game or app).
pub fn compile(source: &str) -> Result<rhai::AST, String> {
    engine(Instant::now()).compile(source).map_err(|e| format!("script: {e}"))
}

/// Calls `function(args…)` in a compiled script.
pub fn call_compiled(ast: &rhai::AST, function: &str, args: Vec<Value>) -> Result<Value, String> {
    let engine = engine(Instant::now());
    let args: Vec<Dynamic> = args
        .into_iter()
        .map(|a| rhai::serde::to_dynamic(a).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let out: Dynamic = engine
        .call_fn(&mut Scope::new(), ast, function, args)
        .map_err(|e| format!("script {function}: {e}"))?;
    rhai::serde::from_dynamic::<Value>(&out).map_err(|e| format!("script {function} returned {e}"))
}

/// JSON text a source keeps inside a string field, as a value; `()` when it isn't JSON.
fn parse_json(text: &str) -> Dynamic {
    serde_json::from_str::<Value>(text).ok().and_then(|v| rhai::serde::to_dynamic(v).ok()).unwrap_or(Dynamic::UNIT)
}

/// Romora's slug (RomM's) for a console name as sources write it ("psx", "PlayStation",
/// "Sony - PlayStation", "n3ds"), or "" when unknown.
fn console_slug(name: &str) -> String {
    let tail = name.rsplit(" - ").next().unwrap_or(name);
    crate::platforms::canonical(name).or_else(|| crate::platforms::canonical(tail)).unwrap_or_default().to_string()
}

/// Text made safe for one part of an address (a path segment or a query value), as
/// JavaScript's `encodeURIComponent` does: everything but letters, digits and `-_.!~*'()`
/// becomes `%XX` (UTF-8). Servers such as libretro's expect `(` and `)` as they are.
pub fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Latin letters without their accents ("Pokémon" -> "Pokemon"), as dump names write them.
fn strip_accents(text: &str) -> String {
    const FROM: &str = "àáâãäåèéêëìíîïòóôõöùúûüýÿñçÀÁÂÃÄÅÈÉÊËÌÍÎÏÒÓÔÕÖÙÚÛÜÝÑÇ";
    const TO: &str = "aaaaaaeeeeiiiiooooouuuuyyncAAAAAAEEEEIIIIOOOOOUUUUYNC";
    text.chars().map(|c| FROM.chars().position(|f| f == c).and_then(|i| TO.chars().nth(i)).unwrap_or(c)).collect()
}

/// `owner/repo` from a GitHub address (`https://github.com/o/r/...`), else "".
fn github_repo(url: &str) -> String {
    let rest = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("https://raw.githubusercontent.com/"));
    let Some(rest) = rest else { return String::new() };
    let mut parts = rest.split('/');
    match (parts.next(), parts.next()) {
        (Some(o), Some(r)) if !o.is_empty() && !r.is_empty() => format!("{o}/{}", r.trim_end_matches(".git")),
        _ => String::new(),
    }
}

/// `YYYY-MM-DD` (UTC) of a time in Unix milliseconds, as catalogs give dates.
fn iso_date(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// A file-name glob (`Game-*-Windows.zip`, `*` and `?`) as an anchored, case-blind regex.
pub fn glob_regex(glob: &str) -> String {
    let mut re = String::from("(?i)^");
    for c in glob.chars() {
        match c {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            c if c.is_alphanumeric() || c == '_' || c == '-' || c == ' ' => re.push(c),
            c => {
                re.push('\\');
                re.push(c);
            }
        }
    }
    re.push('$');
    re
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn turns_data_into_data() {
        let src = r#"fn catalog(r, ctx) { let out = []; for a in r.list { out.push(#{ id: a.slug, name: a.title + "!", n: ctx.n }); } out }"#;
        let v = call(src, "catalog", vec![json!({"list":[{"slug":"a","title":"A"}]}), json!({"n": 2})]).unwrap();
        assert_eq!(v, json!([{ "id": "a", "name": "A!", "n": 2 }]));
    }

    #[test]
    fn large_catalog_strings_fit() {
        // RecompLauncher's catalog text passed the old 8 MB string limit.
        let big = "x".repeat(12 * 1024 * 1024);
        let v = call("fn catalog(r) { (r.text + \"!\").len() }", "catalog", vec![json!({ "text": big })]).unwrap();
        assert_eq!(v, json!(12 * 1024 * 1024 + 1));
    }

    #[test]
    fn runaway_scripts_stop() {
        let e = call("fn catalog() { loop { } }", "catalog", vec![]).unwrap_err();
        assert!(e.contains("catalog"), "{e}");
    }

    #[test]
    fn has_no_eval_or_modules() {
        assert!(check(r#"fn f() { eval("1") }"#).is_err());
        assert!(check(r#"import "x" as y; fn f() { 1 }"#).is_err());
    }

    #[test]
    fn helpers() {
        assert_eq!(iso_date(1_794_861_960_512), "2026-11-16");
        assert_eq!(iso_date(0), "1970-01-01");
        assert_eq!(github_repo("https://github.com/mgba-emu/mgba/releases/download/1/x.zip"), "mgba-emu/mgba");
        assert_eq!(github_repo("https://example.org/a/b"), "");
        let re = regex_lite::Regex::new(&glob_regex("Zelda64Recompiled-*-Windows.zip")).unwrap();
        assert!(re.is_match("Zelda64Recompiled-v1.2.2-windows.zip"));
        assert!(!re.is_match("Zelda64Recompiled-v1.2.2-Windows.zip.sig"));
    }

    #[test]
    fn large_sources_fit() {
        let status: Vec<_> = (0..60_000).map(|i| json!({"slug": format!("app-{i}"), "repository": "o/r"})).collect();
        let src = r#"fn catalog(r, c) { let m = #{}; for s in r.status { m[s.slug] = s.repository; } m.len() }"#;
        assert_eq!(call(src, "catalog", vec![json!({"status": status}), json!({})]).unwrap(), json!(60_000));
    }

    #[test]
    fn iso_date_takes_floats() {
        let v = call(r#"fn catalog(r, c) { [iso_date(r.a), iso_date(r.b)] }"#, "catalog", vec![json!({"a": 1733443200000.5_f64, "b": 1733443200000_i64}), json!({})]).unwrap();
        assert_eq!(v, json!(["2024-12-06", "2024-12-06"]));
    }

    #[test]
    fn console_names_become_slugs() {
        for (name, slug) in [("psx", "psx"), ("Sony - PlayStation", "psx"), ("Nintendo - Game Boy Advance", "gba"), ("Sega - Dreamcast", "dc"), ("n3ds", "3ds"), ("gc", "ngc"), ("Nothing like this", "")] {
            assert_eq!(console_slug(name), slug, "{name}");
        }
    }

    #[test]
    fn address_and_name_helpers() {
        let out = call(r#"fn f() { [url_encode("Sega - Mega Drive (USA).png"), strip_accents("Pokémon Café")] }"#, "f", vec![]).unwrap();
        assert_eq!(out, json!(["Sega%20-%20Mega%20Drive%20(USA).png", "Pokemon Cafe"]));
    }

    #[test]
    fn json_in_a_string_becomes_a_value() {
        let out = call(r#"fn f(t) { let v = parse_json(t); [v.a, parse_json("not json") == ()] }"#, "f", vec![Value::from(r#"{"a":1}"#)]).unwrap();
        assert_eq!(out, serde_json::json!([1, true]));
    }
}
