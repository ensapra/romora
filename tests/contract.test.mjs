// Checks that the UI and the Rust core agree on every command, without running either:
//   - each command the UI calls (src/lib/api/api.ts) is registered in src-tauri/src/lib.rs, and each
//     registered command is called by the UI, so commands nothing uses don't pile up,
//   - the argument names the UI sends match the Rust parameters (Tauri turns camelCase into snake_case),
//   - the preview's mock backend (src/lib/api/mock/) answers it, so the UI tests cover it.
// Run with `npm run test:contract`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
/** The only files that call commands. */
const callers = ["src/lib/api/api.ts", "src/lib/platform/pickers.ts"];
const read = (p) => readFileSync(join(root, p), "utf8");

function rustFiles(dir) {
  return readdirSync(join(root, dir)).flatMap((name) => {
    const rel = join(dir, name);
    return statSync(join(root, rel)).isDirectory() ? rustFiles(rel) : rel.endsWith(".rs") ? [rel] : [];
  });
}

/** Every `#[tauri::command]` function: name → parameters the UI has to send. */
function rustCommands() {
  const commands = new Map();
  const injected = /^(?:tauri::)?(AppHandle|State|Window|WebviewWindow|Webview)\b|^&?(?:tauri::)?(?:AppHandle|State)/;
  for (const file of rustFiles("src-tauri/src")) {
    const src = read(file);
    const re = /#\[tauri::command[^\]]*\]\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)\s*(?:<[^>]*>)?\s*\(/g;
    for (let m; (m = re.exec(src)); ) {
      // Read the parameter list up to its matching parenthesis.
      let depth = 1, i = re.lastIndex;
      for (; depth > 0; i++) depth += src[i] === "(" ? 1 : src[i] === ")" ? -1 : 0;
      const params = splitTopLevel(src.slice(re.lastIndex, i - 1))
        .map((p) => p.trim())
        .filter(Boolean)
        .map((p) => {
          const [name, ...type] = p.split(":");
          return { name: name.replace(/^mut\s+/, "").trim(), type: type.join(":").trim() };
        })
        .filter((p) => !injected.test(p.type));
      commands.set(m[1], { file, params });
    }
  }
  return commands;
}

function splitTopLevel(s) {
  const out = [];
  let depth = 0, start = 0;
  for (let i = 0; i < s.length; i++) {
    if ("<([".includes(s[i])) depth++;
    else if (">)]".includes(s[i]) && s[i - 1] !== "-") depth--;
    else if (s[i] === "," && depth === 0) out.push(s.slice(start, i)), (start = i + 1);
  }
  out.push(s.slice(start));
  return out;
}

/** Names in `generate_handler![...]`, without their module path. */
function registered() {
  const block = read("src-tauri/src/lib.rs").match(/generate_handler!\[([\s\S]*?)\]/)[1];
  return new Set(block.split(",").map((s) => s.trim().split("::").pop()).filter(Boolean));
}

/** Every `call("cmd", { args })` of the UI: command → argument names. */
function uiCalls() {
  const src = callers.map(read).join("\n");
  const calls = new Map();
  // The type may hold others (`call<Record<string, string[]>>`), so it runs up to `>(`.
  const re = /\bcall<[^(]*>\(\s*"(\w+)"\s*(?:,\s*\{([^}]*)\})?/g;
  for (let m; (m = re.exec(src)); ) {
    const keys = (m[2] ?? "")
      .split(",")
      .map((k) => k.split(":")[0].trim())
      .filter(Boolean);
    calls.set(m[1], keys);
  }
  return calls;
}

/** Commands the mock answers → the files with a case for them. */
function mockCases() {
  const cases = new Map();
  for (const name of readdirSync(join(root, "src/lib/api/mock")).filter((n) => n.endsWith(".ts"))) {
    const file = `src/lib/api/mock/${name}`;
    // Every part's `switch (cmd)`, up to its default: other switches do not answer commands.
    for (const [body] of read(file).matchAll(/switch \(cmd\) \{[\s\S]*?\n    default:/g))
      for (const [, cmd] of body.matchAll(/^    case\s+"(\w+)"\s*:/gm)) cases.set(cmd, [...(cases.get(cmd) ?? []), file]);
  }
  return cases;
}

const snake = (s) => s.replace(/[A-Z]/g, (c) => "_" + c.toLowerCase());
const commands = rustCommands();
const handlers = registered();
const calls = uiCalls();
const mocked = mockCases();

test("the UI calls at least the core commands", () => {
  for (const cmd of ["setup_state", "list_games", "play_game", "sync_game_saves"]) assert.ok(calls.has(cmd), cmd);
});

for (const [cmd, keys] of calls) {
  test(`${cmd}: registered, arguments match, mocked`, () => {
    assert.ok(handlers.has(cmd), `${cmd} is called by the UI but not in generate_handler! (src-tauri/src/lib.rs)`);
    const rust = commands.get(cmd);
    assert.ok(rust, `${cmd} has no #[tauri::command] function`);
    const sent = new Set(keys.map(snake));
    for (const p of rust.params) {
      if (/^Option</.test(p.type)) continue;
      assert.ok(sent.has(p.name), `${cmd} needs "${p.name}" (${rust.file}) but the UI does not send it`);
    }
    const known = new Set(rust.params.map((p) => p.name));
    for (const k of keys) assert.ok(known.has(snake(k)), `${cmd}: the UI sends "${k}", which ${rust.file} does not take`);
    assert.ok(mocked.has(cmd), `${cmd} has no case in src/lib/api/mock/, so the preview and UI tests cannot run it`);
  });
}

test("every registered command exists", () => {
  for (const h of handlers) assert.ok(commands.has(h), `${h} is registered but no #[tauri::command] fn has that name`);
});

test("every registered command is called by the UI", () => {
  const unused = [...handlers].filter((h) => !calls.has(h));
  assert.deepEqual(unused, [], `registered in src-tauri/src/lib.rs but nothing in ${callers.join(" or ")} calls them: remove the commands`);
});

test("each command is mocked once, and only if it exists", () => {
  for (const [cmd, files] of mocked) {
    assert.equal(files.length, 1, `${cmd} is answered in ${files.join(" and ")}: only the first is used`);
    assert.ok(handlers.has(cmd), `${cmd} (${files[0]}) is not a registered command`);
  }
});
