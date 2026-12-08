//! The order games, BIOS and covers are looked for in: the lists in Settings › Library and
//! Settings › Appearance. The first one that has something wins. Ports and emulators have
//! theirs in `addons`.

use crate::addons::OrderItem;
use crate::config::{AppConfig, LibrarySource};
use crate::settings::{ArtworkSource, BiosFrom};

use super::Library;

fn item(id: &str, name: &str) -> OrderItem {
    OrderItem { id: id.into(), name: name.into() }
}

fn romm_connected(cfg: &AppConfig) -> bool {
    matches!(cfg.source, Some(LibrarySource::Romm(_))) || cfg.romm.is_some()
}

fn artwork_id(s: ArtworkSource) -> &'static str {
    match s {
        ArtworkSource::Local => "local",
        ArtworkSource::Romm => "romm",
        ArtworkSource::Online => "online",
    }
}

/// How the order list names a cover source; online covers by the Addons giving them.
fn artwork_name(s: ArtworkSource) -> String {
    match s {
        ArtworkSource::Local => "Beside the game file".into(),
        ArtworkSource::Romm => "RomM".into(),
        ArtworkSource::Online => {
            let names: Vec<String> = crate::addons::pictures::covers_names().into_iter().map(|(_, n)| n).collect();
            if names.is_empty() { "Cover Addons".into() } else { names.join(", ") }
        }
    }
}

fn bios_id(s: BiosFrom) -> (&'static str, &'static str) {
    match s {
        BiosFrom::Romm => ("romm", "RomM"),
        BiosFrom::Folder => ("folder", "BIOS folder"),
    }
}

/// Game sources in the player's order: sources not placed yet follow in the order added.
pub fn sources_in_order(cfg: &AppConfig) -> Vec<crate::config::SourceConfig> {
    let mut all = cfg.all_sources();
    let order = &cfg.settings.roms_order;
    all.sort_by_key(|s| order.iter().position(|o| *o == s.id).unwrap_or(usize::MAX));
    all
}

/// Who gives `kind` ("roms", "bios" or "artwork"), first asked first. Only what is in use
/// shows: RomM once signed in, online covers while a covers Addon is on.
pub fn list(lib: &Library, kind: &str) -> Result<Vec<OrderItem>, String> {
    let cfg = lib.config();
    let romm = romm_connected(&cfg);
    Ok(match kind {
        "roms" => sources_in_order(&cfg).iter().map(|s| item(&s.id, &s.name)).collect(),
        "bios" => cfg.settings.bios().into_iter().filter(|b| romm || *b != BiosFrom::Romm).map(|b| { let (id, n) = bios_id(b); item(id, n) }).collect(),
        "artwork" => {
            let a = cfg.settings.artwork();
            let shown = |s: &ArtworkSource| match s {
                ArtworkSource::Local => true,
                ArtworkSource::Romm => romm || cfg.all_sources().iter().any(|x| matches!(x.source, LibrarySource::Romm(_))),
                ArtworkSource::Online => a.online,
            };
            a.order.iter().filter(|s| shown(s)).map(|s| item(artwork_id(*s), &artwork_name(*s))).collect()
        }
        "saves" => Vec::new(),
        _ => return Err(format!("Nothing gives {kind}")),
    })
}

/// Swaps `v[i]` with the next shown item before (`up`) or after it.
fn swap_shown<T: PartialEq + Copy>(v: &mut [T], shown: &[T], id: T, up: bool) {
    let Some(at) = shown.iter().position(|x| *x == id) else { return };
    let Some(other) = (if up { at.checked_sub(1) } else { Some(at + 1) }).and_then(|j| shown.get(j)).copied() else { return };
    let (Some(a), Some(b)) = (v.iter().position(|x| *x == id), v.iter().position(|x| *x == other)) else { return };
    v.swap(a, b);
}

pub fn move_in(lib: &Library, kind: &str, id: &str, up: bool) -> Result<(), String> {
    let shown: Vec<String> = list(lib, kind)?.into_iter().map(|i| i.id).collect();
    if !shown.iter().any(|s| s == id) {
        return Err(format!("{id} doesn't give {kind}"));
    }
    match kind {
        "roms" => lib.update_config(|c| {
            let mut all: Vec<String> = sources_in_order(c).into_iter().map(|s| s.id).collect();
            let at = all.iter().position(|x| x == id).unwrap_or(0);
            let j = if up { at.checked_sub(1) } else { Some(at + 1).filter(|j| *j < all.len()) };
            if let Some(j) = j {
                all.swap(at, j);
            }
            c.settings.roms_order = all;
        }),
        "bios" => lib.update_config(|c| {
            let ids = |s: &[String]| s.iter().filter_map(|x| [BiosFrom::Romm, BiosFrom::Folder].into_iter().find(|b| bios_id(*b).0 == x)).collect::<Vec<_>>();
            let mut order = c.settings.bios();
            let target = ids(&[id.to_string()])[0];
            swap_shown(&mut order, &ids(&shown), target, up);
            c.settings.bios_order = order;
        }),
        "artwork" => lib.update_config(|c| {
            let all = [ArtworkSource::Local, ArtworkSource::Romm, ArtworkSource::Online];
            let ids = |s: &[String]| s.iter().filter_map(|x| all.into_iter().find(|a| artwork_id(*a) == x)).collect::<Vec<_>>();
            let mut order = c.settings.artwork().order;
            let target = ids(&[id.to_string()])[0];
            swap_shown(&mut order, &ids(&shown), target, up);
            c.settings.artwork_order = order;
        }),
        _ => Err(format!("Nothing gives {kind}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_skips_hidden_items() {
        let mut v = [ArtworkSource::Local, ArtworkSource::Romm, ArtworkSource::Online];
        // RomM hidden: moving libretro up passes Local's neighbour, not RomM.
        swap_shown(&mut v, &[ArtworkSource::Local, ArtworkSource::Online], ArtworkSource::Online, true);
        assert_eq!(v, [ArtworkSource::Online, ArtworkSource::Romm, ArtworkSource::Local]);
        // The first can't move up.
        swap_shown(&mut v, &[ArtworkSource::Online, ArtworkSource::Local], ArtworkSource::Online, true);
        assert_eq!(v[0], ArtworkSource::Online);
    }
}
