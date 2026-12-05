use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use sha2::{Digest, Sha256};
use super::{disc, identity, paths::{relative, Paths}, profile::{Input, InputFormat, Profile}};

pub fn normalize(profile: &mut Profile) -> Result<(), String> {
    let mut skipped = BTreeSet::new();
    profile.input_ids = profile.inputs.iter().map(|input| input.id.clone()).collect();
    for input in &mut profile.inputs {
        let role = input.role.as_deref().unwrap_or("game");
        let known_role = ["game", "disc", "dlc", "update", "key", "runtime", "other"].contains(&role);
        let known_shared = input.shared.as_deref().is_none_or(|s| ["switch.prod-keys", "switch.title-keys", "wiiu.common-key", "nvidia.dlss"].contains(&s));
        if !known_role || !known_shared {
            if input.optional { skipped.insert(input.id.clone()); }
            else { return Err(format!("Unsupported required input {}", input.label)); }
        }
        if input.formats.is_empty() && input.shared.is_some() {
            input.formats.push(InputFormat { kind: "file".into(), extensions: if input.shared.as_ref().is_some_and(|s| s.starts_with("switch.")) { vec!["keys".into()] } else { vec![] }, requires: vec![] });
        }
    }
    profile.inputs.retain(|i| !skipped.contains(&i.id));
    for input in &mut profile.inputs { for format in &mut input.formats { format.requires.retain(|id| !skipped.contains(id)); } }
    if let Some(game) = profile.game.take() {
        if profile.inputs.iter().any(|i| i.id == "game") { return Err("A manifest cannot declare both game and inputs.game".into()); }
        if let Some(mut update) = game.update {
            let object = update.as_object_mut().ok_or("game.update must be an object")?;
            let accepts = object.remove("accepts").and_then(|v| v.as_str().map(str::to_string)).unwrap_or("file".into());
            let kinds = match accepts.as_str() { "file" => vec!["file"], "folder" => vec!["folder"], "file or folder" => vec!["file", "folder"], _ => return Err("Invalid game.update.accepts".into()) };
            object.insert("id".into(), "update".into()); object.insert("role".into(), "update".into());
            object.entry("label").or_insert("Your game's update".into());
            object.insert("formats".into(), serde_json::Value::Array(kinds.into_iter().map(|kind| serde_json::json!({"type":kind})).collect()));
            profile.inputs.push(serde_json::from_value(update).map_err(|e| format!("Invalid legacy update: {e}"))?);
        }
        let kinds = match game.kind.as_deref().unwrap_or("iso") { "folder" => vec!["folder"], "iso_or_folder" => vec!["file", "folder"], "iso" => vec!["file"], _ => return Err("Unknown legacy game kind".into()) };
        profile.inputs.push(Input { id: "game".into(), label: game.label.unwrap_or("Your copy of the game".into()), help: None, role: Some("game".into()), optional: false, shared: None,
            formats: kinds.into_iter().map(|kind| InputFormat { kind: kind.into(), extensions: vec![], requires: vec![] }).collect(), destination: None, into: None, name: None, extract: None, contains: vec![], sha256: None, check: game.check, dumps: game.dumps });
    }
    profile.input_ids.extend(profile.inputs.iter().map(|input| input.id.clone()));
    if profile.inputs.len() > 32 { return Err("A setup can have at most 32 inputs".into()); }
    let mut ids = BTreeSet::new();
    let mut destinations = BTreeSet::new();
    for input in &profile.inputs {
        if input.id.is_empty() || input.id.len() > 64 || !input.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') || !ids.insert(input.id.clone()) { return Err(format!("Invalid or duplicate input id {}", input.id)); }
        if input.label.trim().is_empty() || input.formats.is_empty() { return Err(format!("{} needs a label and accepted formats", input.id)); }
        if let Some(destination) = &input.destination {
            if !destinations.insert(destination.replace('\\', "/").to_ascii_lowercase()) { return Err("Two inputs have the same delivery destination".into()); }
        }
        for format in &input.formats {
            if !["file", "folder"].contains(&format.kind.as_str()) || format.kind == "folder" && !format.extensions.is_empty() { return Err(format!("Invalid accepted format for {}", input.label)); }
            if format.extensions.iter().any(|e| e.is_empty() || !e.chars().all(|c| c.is_ascii_alphanumeric())) { return Err("Input extensions must contain only letters and digits".into()); }
        }
    }
    fn visit(id: &str, profile: &Profile, chain: &mut BTreeSet<String>) -> Result<(), String> {
        if !chain.insert(id.into()) { return Err("The setup has a cycle of required inputs".into()); }
        let input = profile.inputs.iter().find(|i| i.id == id).ok_or_else(|| format!("Unknown required input {id}"))?;
        for dep in input.formats.iter().flat_map(|f| &f.requires) { visit(dep, profile, chain)?; }
        chain.remove(id);
        Ok(())
    }
    for id in ids { visit(&id, profile, &mut BTreeSet::new())?; }
    let declared: BTreeSet<_> = profile.inputs.iter().map(|i| i.id.as_str()).chain(skipped.iter().map(String::as_str)).collect();
    let mut templates: Vec<&str> = profile.start.iter().flat_map(|s| s.args.iter().chain(s.env.values())).map(String::as_str).collect();
    if let Some(prepare) = &profile.prepare {
        templates.extend(prepare.args.iter().chain(prepare.env.values()).map(String::as_str));
        templates.extend(prepare.options.iter().flat_map(|o| o.args.iter().map(String::as_str)));
    }
    templates.extend(profile.games.iter().flat_map(|g| g.args.iter().map(String::as_str)));
    for text in templates {
        for tail in text.split("{input:").skip(1) {
            let id = tail.split_once('}').ok_or("Unclosed input placeholder")?.0;
            if !declared.contains(id) { return Err(format!("Unknown input placeholder {id}")); }
        }
    }
    Ok(())
}

pub fn format<'a>(input: &'a Input, path: &Path) -> Result<&'a InputFormat, String> {
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    input.formats.iter().find(|f| {
        ((f.kind == "file" && path.is_file()) || (f.kind == "folder" && path.is_dir())) && (f.extensions.is_empty() || f.extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext)))
    }).ok_or_else(|| format!("{} does not accept {}", input.label, path.display()))
}

pub fn verify(input: &Input, path: &Path) -> Result<Option<String>, String> {
    if input.role.as_deref() == Some("update") && input.sha256.is_none() {
        if let Some(name) = &input.name {
            if !path.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name)) { return Err(format!("{} must be named {name}", input.label)); }
        }
    }
    if let Some(hash) = &input.sha256 {
        let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut digest = Sha256::new();
        let mut buffer = [0u8; 65536];
        loop { let n = file.read(&mut buffer).map_err(|e| e.to_string())?; if n == 0 { break; } digest.update(&buffer[..n]); }
        if !format!("{:x}", digest.finalize()).eq_ignore_ascii_case(hash) { return Err(format!("{} does not match the required SHA-256", input.label)); }
    }
    for (kind, value) in &input.check {
        match kind.as_str() {
            "file" if path.is_dir() => {
                let name = value.as_str().ok_or("check.file must be a path")?;
                if !relative(path, name)?.is_file() { return Err(format!("{} must contain {name}", input.label)); }
            }
            "file" if input.check.contains_key("xdvdfs") || input.check.contains_key("iso9660") => {},
            "xdvdfs" | "iso9660" if path.is_dir() => {
                if !input.check.contains_key("file") {
                    let name = value.as_str().ok_or("Disc check must be a path")?;
                    if !relative(path, name)?.is_file() { return Err(format!("The extracted game must contain {name}")); }
                }
            },
            "xdvdfs" | "iso9660" => { disc::read_file(path, kind, value.as_str().ok_or("Disc check must be a path")?, 1)?; }
            "ids" => {
                let expected = value.as_array().ok_or("check.ids must be an array")?;
                let ids = identity::ids(path)?;
                if !expected.iter().filter_map(|v| v.as_str()).any(|expected| ids.iter().any(|id| identity::id_matches(id, expected))) { return Err(format!("{} is the wrong game or region (found {})", input.label, ids.join(", "))); }
            }
            "n64_id" => {
                let expected = value.as_str().ok_or("check.n64_id must be a string")?;
                if !identity::ids(path)?.iter().any(|id| identity::id_matches(id, expected)) { return Err("The N64 game code does not match".into()); }
            }
            "nup_build_id" => {
                let expected = value.as_str().ok_or("check.nup_build_id must be a string")?;
                if !identity::build_id(path)?.to_ascii_lowercase().starts_with(&expected.to_ascii_lowercase()) { return Err("The game's build ID does not match the required version".into()); }
            }
            _ => return Err(format!("Romora cannot perform the required {kind} game check")),
        }
    }
    if !input.dumps.is_empty() && path.is_file() {
        // Known-dump matches establish verification; an unknown dump remains playable.
        // Game/region constraints come from check and sha256, not this advisory list.
        let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut crc = crc32fast::Hasher::new(); let mut bytes = [0u8; 65536];
        loop { let n = file.read(&mut bytes).map_err(|e| e.to_string())?; if n == 0 { break; } crc.update(&bytes[..n]); }
        let fingerprint = format!("{:08x}", crc.finalize());
        let matched = input.dumps.iter().find(|dump| dump.crc32.eq_ignore_ascii_case(&fingerprint) && dump.size.is_none_or(|s| path.metadata().is_ok_and(|m| m.len() == s)));
        return Ok(matched.map(|dump| dump.name.clone()));
    }
    Ok(None)
}

pub fn place(input: &Input, source: &Path, paths: &Paths, delivery: &mut super::managed::Delivery) -> Result<PathBuf, String> {
    if let Some(kind) = &input.extract {
        let into = relative(&paths.install, input.into.as_deref().unwrap_or("game-files"))?;
        if source.is_dir() {
            std::fs::create_dir_all(&into).map_err(|e| e.to_string())?;
            if source.canonicalize().ok() != into.canonicalize().ok() { copy_tree(source, &into, delivery)?; }
            return Ok(into);
        }
        let metadata = source.metadata().map_err(|e| e.to_string())?;
        let stamp = format!("{}:{}:{:?}", source.canonicalize().map_err(|e| e.to_string())?.display(), metadata.len(), metadata.modified().ok());
        let marker = into.join(".romora-extracted");
        if std::fs::read_to_string(&marker).ok().as_deref() != Some(stamp.as_str()) {
            let staging = into.with_file_name(format!(".romora-extract-{}-{}", input.id, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
            let result = disc::extract(source, kind, &staging);
            if let Err(error) = result { let _ = std::fs::remove_dir_all(&staging); return Err(error); }
            std::fs::write(staging.join(".romora-extracted"), stamp).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&into).map_err(|e| e.to_string())?;
            let result = copy_tree(&staging, &into, delivery);
            let _ = std::fs::remove_dir_all(staging);
            result?;
        }
        delivery.keep_under(&into);
        return Ok(into);
    }
    let Some(destination) = input.destination.as_ref().map(|p| relative(&paths.install, p)).transpose()? else {
        if let Some(into) = &input.into {
            let into = relative(&paths.install, into)?;
            std::fs::create_dir_all(&into).map_err(|e| e.to_string())?;
            if source.is_dir() { copy_tree(source, &into, delivery)?; }
            else {
                let name = input.name.as_deref().map(str::to_string).unwrap_or_else(|| source.file_name().unwrap_or_default().to_string_lossy().into_owned());
                let destination = relative(&into, &name)?;
                delivery.copy(source, &destination)?;
            }
        }
        return if input.into.is_none() && source.is_file() { input_delivery_path(input, source) } else { Ok(source.to_path_buf()) };
    };
    if !source.is_file() { return Err("input.destination needs a file".into()); }
    delivery.copy(source, &destination)?;
    // destination is a delivery copy; placeholders still name the selected source.
    Ok(source.to_path_buf())
}

fn input_delivery_path(input: &Input, source: &Path) -> Result<PathBuf, String> {
    if source.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cue"))
        && !input.label.to_ascii_lowercase().contains(".cue")
    {
        return disc::tracks(source)?.into_iter().next().ok_or_else(|| "The CUE sheet has no data files".into());
    }
    disc::delivery_path(source)
}

pub fn preplaced(input: &Input, paths: &Paths) -> Result<Option<PathBuf>, String> {
    let Some(into) = input.into.as_deref().or_else(|| input.extract.as_ref().map(|_| "game-files")) else { return Ok(None); };
    let into = relative(&paths.install, into)?;
    if !into.is_dir() { return Ok(None); }
    let marker = input.extract.is_some() && into.join(".romora-extracted").is_file();
    let contents = !input.contains.is_empty() && input.contains.iter().map(|p| relative(&into, p).map(|p| p.exists())).collect::<Result<Vec<_>, _>>()?.into_iter().all(|v| v);
    Ok((marker || contents).then_some(into))
}

fn copy_tree(source: &Path, destination: &Path, delivery: &mut super::managed::Delivery) -> Result<(), String> {
    if destination.starts_with(source) || source.starts_with(destination) { return Err("Setup source and destination folders overlap".into()); }
    for entry in std::fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let target = relative(destination, &entry.file_name().to_string_lossy())?;
        if kind.is_symlink() { return Err("Game inputs containing links are not copied automatically".into()); }
        if kind.is_dir() { std::fs::create_dir_all(&target).map_err(|e| e.to_string())?; copy_tree(&entry.path(), &target, delivery)?; }
        else if kind.is_file() { delivery.copy(&entry.path(), &target)?; }
    }
    Ok(())
}
