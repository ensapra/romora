//! Checks an entry's setup when the catalog is read, so a mistake shows there and not at launch.

use crate::catalog::Manifest;

use super::values;

/// Checks the `[setup]` and `[[bios]]` parts of a manifest when the catalog is read.
pub fn validate(m: &Manifest) -> Result<(), String> {
    let ids: Vec<&str> = m.bios.iter().filter_map(|b| b.id.as_deref()).collect();
    let check_with = |text: &str, ra: bool, user_dirs: bool| -> Result<(), String> {
        let known = |n: &str| {
            (values::is_known(n, &ids) && (user_dirs || !values::USER_DIRS.contains(&n))) || (ra && values::RA.contains(&n))
        };
        match values::names(text).into_iter().find(|n| !known(n)) {
            Some(bad) => Err(format!("unknown placeholder `{{{bad}}}` in `{text}`")),
            None => Ok(()),
        }
    };
    let check = |text: &str| check_with(text, false, false);
    let check_path = |what: &str, path: &str| -> Result<(), String> {
        check_with(path, false, what == "config path" || what == "[[bios]] place")?;
        if !path.starts_with('{') || path.contains("..") {
            return Err(format!("{what} `{path}` must start with a folder placeholder such as {{program_dir}}"));
        }
        if path.contains("{config_dir}") {
            return Err(format!("{what} `{path}` cannot use {{config_dir}}"));
        }
        Ok(())
    };
    for b in &m.bios {
        if b.files.is_empty() {
            return Err(format!("[[bios]] {} lists no files", b.name));
        }
        for path in b.place.values() {
            check_path("[[bios]] place", path)?;
        }
    }
    for build in &m.builds {
        if build.platform == "android" && build.window.all().next().is_some() {
            return Err("android builds cannot have window arguments: the emulator app decides".into());
        }
        for arg in build.args.iter().flatten().chain(build.window.all().flatten()) {
            // `{rom_uri}` is Android's, and Android builds have no arguments to fill.
            let bad = values::names(arg)
                .into_iter()
                .find(|n| !(values::is_known(n, &ids) && *n != "config_dir" && !values::USER_DIRS.contains(n)));
            if let Some(bad) = bad {
                return Err(format!("unknown placeholder `{{{bad}}}` in launch argument `{arg}`"));
            }
        }
    }
    let Some(setup) = &m.setup else { return Ok(()) };
    if !setup.config.is_empty() && setup.format.is_none() {
        return Err("[setup] lists config files but no format".into());
    }
    for path in setup.config.values() {
        check_path("config path", path)?;
    }
    for file in &setup.sync {
        if file.keys.is_empty() || file.keys.values().any(Vec::is_empty) {
            return Err("[setup.sync] names a file without keys".into());
        }
        if file.format.or(setup.format).is_none() {
            return Err("[setup.sync] needs a format".into());
        }
        if file.config.is_empty() && setup.config.is_empty() {
            return Err("[setup.sync] needs config files".into());
        }
        for (platform, path) in &file.config {
            // Android apps keep their settings in their own storage: only Romora's shared
            // folder is reachable there.
            if platform == "android" {
                if !path.starts_with("{shared}/") || path.contains("..") || values::names(path).len() != 1 {
                    return Err(format!("android sync file `{path}` must be inside {{shared}}/"));
                }
                continue;
            }
            check_path("config path", path)?;
        }
    }
    for p in &setup.portable {
        let name = p.strip_suffix('/').unwrap_or(p);
        if name.is_empty() || name.contains(['/', '\\']) || name.contains("..") {
            return Err(format!("portable entry `{p}` must be a plain file or folder name"));
        }
    }
    // Portable folders and adopted data live inside the install; old data comes only from the
    // player's own folders.
    let in_install = |what: &str, path: &str| -> Result<(), String> {
        let inside = ["{install}", "{program_dir}", "{config_home}", "{data_home}", "{cache_home}", "{profile_home}"];
        if !inside.iter().any(|p| path.starts_with(p)) || path.contains("..") {
            return Err(format!("{what} `{path}` must be inside the install ({{install}}, {{program_dir}} or its own folders such as {{config_home}})"));
        }
        check(path)
    };
    for vars in setup.env.values() {
        for (var, path) in vars {
            if var.is_empty() || !var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err(format!("environment variable `{var}` must be letters, digits and _"));
            }
            in_install("environment folder", path)?;
        }
    }
    for adopt in setup.adopt.values().flatten() {
        in_install("adopt destination", &adopt.to)?;
        check_with(&adopt.from, false, true)?;
        let user_dir = values::names(&adopt.from).first().is_some_and(|n| values::USER_DIRS.contains(n));
        // Programs that kept their data in the folder of each release.
        let old_release = adopt.from.strip_prefix("{install}/").is_some_and(|rest| rest.split('/').next().is_some_and(|dir| dir.contains('*') && dir != "*"));
        if !adopt.from.starts_with('{') || !(user_dir || old_release) || adopt.from.contains("..") {
            return Err(format!("adopt source `{}` must start with one of the player's folders such as {{local_app_data}}, or name earlier releases ({{install}}/Game-*/...)", adopt.from));
        }
    }
    fn strings<'a>(t: &'a toml::Table, out: &mut Vec<&'a str>) {
        for v in t.values() {
            match v {
                toml::Value::String(s) => out.push(s),
                toml::Value::Table(t) => strings(t, out),
                _ => {}
            }
        }
    }
    let mut all = Vec::new();
    strings(&setup.always, &mut all);
    strings(&setup.defaults, &mut all);
    for t in setup.window.all() {
        strings(t, &mut all);
    }
    all.into_iter().try_for_each(check)?;
    if let Some(ra) = &setup.achievements {
        let mut all = Vec::new();
        strings(&ra.values, &mut all);
        all.into_iter().try_for_each(|t| check_with(t, true, false))?;
        if let Some(file) = &ra.token_file {
            check(file)?;
            if !file.starts_with('{') {
                return Err(format!("token file `{file}` must start with a folder placeholder such as {{config_dir}}"));
            }
        }
    }
    Ok(())
}
