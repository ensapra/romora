//! Whether two game titles name the same game.
//!
//! Ports and play options name a game by its title (and IGDB id when known), while the player's
//! copy is named by RomM (IGDB's title, or the file name when RomM didn't match it) or by its file
//! name in a folder. So titles are compared by a key that ignores what differs between those
//! namings and not what tells games apart: tags in brackets ("(USA)", "[GZ2E01]"), punctuation,
//! case, accents, a moved article ("Legend of Zelda, The"), "&" for "and" and Roman numerals.
//! A longer title stays another game ("Ocarina of Time 3D", "Master Quest").
//!
//! The UI does exactly the same in `src/lib/utils/titles.ts`; both test against
//! `title_cases.json`.

/// Accented Latin letters and their plain letter.
const FOLD: (&str, &str) = ("àáâãäåāăąçćčďèéêëēĕėęěìíîïīĭįñńňòóôõöøōŏőùúûüūŭůűųýÿźżž", "aaaaaaaaacccdeeeeeeeeeiiiiiiinnnooooooooouuuuuuuuuyyzzz");

/// Roman numerals read as numbers. Not "i" (a word) or "x" (Mega Man X isn't Mega Man 10).
const ROMAN: [&str; 18] = ["ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "", "xi", "xii", "xiii", "xiv", "xv", "xvi", "xvii", "xviii", "xix"];

fn fold(c: char) -> char {
    FOLD.0.chars().position(|a| a == c).and_then(|i| FOLD.1.chars().nth(i)).unwrap_or(c)
}

/// The key two titles of the same game share.
pub fn key(title: &str) -> String {
    // Drop bracketed tags.
    let mut plain = String::new();
    let mut depth = 0i32;
    for c in title.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = (depth - 1).max(0),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let plain = plain.replace('&', " and ");
    let mut out = String::new();
    // Each part between separators (":", " - ", ","), as words; an article opening or closing a
    // part is dropped, so "The Legend of Zelda: …" and "Legend of Zelda, The - …" agree.
    for part in plain.split([':', ',', ';', '/', '|']).flat_map(|p| p.split(" - ")) {
        let words: Vec<String> = part
            .split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’')
            .map(|w| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).map(fold).collect::<String>())
            .filter(|w| !w.is_empty())
            .collect();
        let article = |w: &str| matches!(w, "the" | "a" | "an");
        let start = usize::from(words.first().is_some_and(|w| article(w)));
        let end = words.len() - usize::from(words.len() > start && words.last().is_some_and(|w| article(w)));
        for w in &words[start..end.max(start)] {
            match ROMAN.iter().position(|r| !r.is_empty() && r == w) {
                Some(i) => out.push_str(&(i + 2).to_string()),
                None => out.push_str(w),
            }
        }
    }
    out
}

/// Whether two titles name the same game (see the module docs).
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (key(a), key(b));
    !a.is_empty() && a == b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_cases() {
        let cases: serde_json::Value = serde_json::from_str(include_str!("title_cases.json")).unwrap();
        for pair in cases["same"].as_array().unwrap() {
            let (a, b) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
            assert!(same(a, b), "{a} = {b}: {} vs {}", key(a), key(b));
        }
        for pair in cases["different"].as_array().unwrap() {
            let (a, b) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
            assert!(!same(a, b), "{a} != {b}: {}", key(a));
        }
    }
}
