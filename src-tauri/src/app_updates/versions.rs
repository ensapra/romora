//! Telling releases apart by their version, however each project spells it: `v1.2.3`,
//! `release-1.2.3`, `2024-12-15`, or the version name Android gives an installed app.

use std::cmp::Ordering;

use crate::addons::releases::Release;

/// A version as numbers. A prerelease (`-beta.2`) sorts before the release it leads to.
#[derive(Debug, PartialEq, Eq)]
struct Version {
    numbers: Vec<u64>,
    /// Kind (alpha, beta, rc) and its number.
    prerelease: Option<(u8, u64)>,
}

impl Version {
    /// None: there is no version number in it (`nightly`, a commit id).
    fn parse(text: &str) -> Option<Self> {
        let text = text.to_ascii_lowercase();
        let start = regex_lite::Regex::new(r"(?:^|[^a-z0-9.])[vr]?(\d+(?:\.\d+)*)").ok()?;
        start.captures_iter(&text).find_map(|c| {
            let found = c.get(1)?;
            let (more, prerelease) = tail(&text[found.end()..])?;
            let mut numbers: Vec<u64> = found.as_str().split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
            numbers.extend(more);
            // 1.2 and 1.2.0 are the same version.
            while numbers.len() > 1 && numbers.last() == Some(&0) {
                numbers.pop();
            }
            Some(Version { numbers, prerelease })
        })
    }

    /// Numbered by date (`2024.12.15`) or by build year, not by release.
    fn dated(&self) -> bool {
        self.numbers[0] >= 1900
    }

    /// None when the two number their releases in different ways (dates and versions).
    fn compare(&self, other: &Self) -> Option<Ordering> {
        if self.dated() != other.dated() {
            return None;
        }
        let stage = |v: &Self| v.prerelease.unwrap_or((u8::MAX, 0));
        Some(self.numbers.cmp(&other.numbers).then_with(|| stage(self).cmp(&stage(other))))
    }
}

/// What follows a version's first number: more numbers (`2024-12-15`, a build number) and the
/// kind of prerelease. None when that was no version after all (`3f2a1c`).
fn tail(mut rest: &str) -> Option<(Vec<u64>, Option<(u8, u64)>)> {
    let number = regex_lite::Regex::new(r"^[-_](\d+)(?:$|[^a-z0-9.])").ok()?;
    let kind = regex_lite::Regex::new(r"^[-_. ]?(alpha|beta|preview|pre|rc)[-_. ]?(\d*)(?:$|[^a-z0-9])").ok()?;
    let mut more = Vec::new();
    while let Some(c) = number.captures(rest) {
        more.push(c[1].parse().ok()?);
        rest = &rest[c[1].len() + 1..];
    }
    if let Some(c) = kind.captures(rest) {
        let rank = match &c[1] {
            "alpha" => 0,
            "rc" => 2,
            _ => 1,
        };
        return Some((more, Some((rank, c[2].parse().unwrap_or(0)))));
    }
    (!rest.starts_with(|c: char| c.is_ascii_alphanumeric())).then_some((more, None))
}

fn compare(a: &str, b: &str) -> Option<Ordering> {
    Version::parse(a)?.compare(&Version::parse(b)?)
}

/// Whether two spellings name the same version.
pub fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || compare(a, b) == Some(Ordering::Equal)
}

/// The release in `list` that `version` names: as spelled there, else the only one that is the
/// same version. Two that read alike (`1.2`, `1.2-hotfix`) can't be told apart.
pub fn find<'a>(list: &'a [Release], version: &str) -> Option<&'a Release> {
    list.iter().find(|r| r.version == version).or_else(|| {
        let mut alike = list.iter().filter(|r| same(&r.version, version));
        alike.next().filter(|_| alike.next().is_none())
    })
}

/// Whether `release` is newer than the installed version `have`. The version numbers decide
/// (a fix for an older version may come out after a newer one), else the dates. None: there is
/// no telling.
pub fn newer(release: &Release, have: &str, list: &[Release]) -> Option<bool> {
    if release.version == have {
        return Some(false);
    }
    let installed = find(list, have);
    match compare(&release.version, have) {
        Some(Ordering::Greater) => return Some(true),
        Some(Ordering::Less) => return Some(false),
        // Read alike, but spelled apart in the same list: two releases, told apart by date.
        Some(Ordering::Equal) if installed.is_none_or(|i| i.version == release.version) => return Some(false),
        _ => {}
    }
    installed.map(|i| match (release.published, i.published) {
        (Some(new), Some(old)) => new > old,
        // Undated lists are newest first.
        _ => list.iter().position(|r| r.version == release.version) < list.iter().position(|r| r.version == i.version),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_version_is_recognised_in_any_spelling() {
        for (a, b) in [
            ("v1.2.3", "1.2.3"),
            ("release-1.2.3", "1.2.3"),
            ("Azahar-v2.0", "2.0.0"),
            ("1.2.3", "1.2.3 (45678)"),
            ("v0.9.4", "0.9.4-arm64"),
            ("2024-12-15", "2024-12-15"),
            ("V1.0-RC1", "1.0rc1"),
            ("PCSX2 v2.1.0", "v2.1"),
        ] {
            assert!(same(a, b), "{a} is {b}");
        }
        for (a, b) in [("1.2.3", "1.2.4"), ("1.2.3-beta", "1.2.3"), ("nightly", "1.0"), ("3f2a1c", "3.0"), ("1.10", "1.1")] {
            assert!(!same(a, b), "{a} is not {b}");
        }
    }

    #[test]
    fn versions_sort_by_number_not_by_text() {
        for (old, new) in [("1.9", "v1.10"), ("1.2.3-beta.2", "1.2.3"), ("1.2-alpha", "1.2-beta"), ("1.2-rc1", "1.2-rc2"), ("2024-12-15", "2025-01-01"), ("1.2.3", "1.2.3-5-gabcdef")] {
            assert_eq!(compare(old, new), Some(Ordering::Less), "{old} is older than {new}");
        }
        assert_eq!(compare("2024.12.15", "1.0"), None, "dates and versions don't compare");
        assert_eq!(compare("nightly", "1.0"), None);
    }
}
