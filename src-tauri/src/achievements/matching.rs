//! Finding a game's RetroAchievements set in its console's game list: by ROM hash when the
//! dump is known, else by title.

use super::api::ListedGame;

/// Lowercase letters and digits only, without region and dump tags, a leading or moved
/// "The", or "&" spelled differently. `Legend of Zelda, The - A Link to the Past (USA) [!]`
/// and `The Legend of Zelda: A Link to the Past` both become `legendofzeldaalinktothepast`.
pub fn normalize(title: &str) -> String {
    let mut s = String::new();
    let mut depth = 0;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => s.push(c),
            _ => {}
        }
    }
    let s = s.to_lowercase().replace('&', " and ").replace(", the", " ");
    let s = s.trim_start();
    let s = s.strip_prefix("the ").unwrap_or(s);
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The game with this ROM hash.
pub fn by_hash(list: &[ListedGame], hash: &str) -> Option<u64> {
    list.iter().find(|g| g.hashes.iter().any(|h| h.eq_ignore_ascii_case(hash))).map(|g| g.id)
}

/// The game with this title, skipping hacks, homebrew and other `~Tagged~` sets.
pub fn by_title(list: &[ListedGame], title: &str) -> Option<u64> {
    let want = normalize(title);
    if want.is_empty() {
        return None;
    }
    list.iter().filter(|g| !g.title.starts_with('~')).find(|g| normalize(&g.title) == want).map(|g| g.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: u64, title: &str, hashes: &[&str]) -> ListedGame {
        ListedGame { id, title: title.into(), hashes: hashes.iter().map(|h| h.to_string()).collect() }
    }

    #[test]
    fn normalizes_titles() {
        let want = "legendofzeldaalinktothepast";
        assert_eq!(normalize("Legend of Zelda, The - A Link to the Past (USA) [!]"), want);
        assert_eq!(normalize("The Legend of Zelda: A Link to the Past"), want);
        assert_eq!(normalize("Mario & Luigi"), normalize("Mario and Luigi"));
        assert_eq!(normalize("Pokémon Gold"), "pokémongold");
    }

    #[test]
    fn matches_by_hash_then_title_skipping_hacks() {
        let list = [
            game(1, "~Hack~ Super Mario World: Kaizo", &["aaa"]),
            game(2, "Super Mario World", &["BBB", "ccc"]),
        ];
        assert_eq!(by_hash(&list, "bbb"), Some(2));
        assert_eq!(by_hash(&list, "ddd"), None);
        assert_eq!(by_title(&list, "Super Mario World (USA)"), Some(2));
        assert_eq!(by_title(&list, "Super Mario World: Kaizo"), None);
        assert_eq!(by_title(&list, "(USA)"), None);
    }
}
