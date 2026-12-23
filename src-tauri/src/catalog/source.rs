//! Where an entry is downloaded from, and the ids made from that.

use serde::{Deserialize, Serialize};

use super::manifest::Support;
use super::all;

/// A game a recomp is built from. The player's ROM of this game is used to set it up.
/// Where a project lives: its repository, which is also its identity across Addons.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Source {
    /// `owner/repo` (GitLab: `group/project`).
    pub repo: String,
    /// Host name of the Forgejo or Gitea server the repository lives on instead of GitHub,
    /// e.g. `git.eden-emu.dev`. Its releases API has the same shape as GitHub's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forge: Option<String>,
    /// On GitLab. Romora reads no GitLab releases itself, so such an entry installs only when
    /// its Addon lists the releases.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gitlab: bool,
    /// Earlier `owner/repo` names of a renamed or moved repository, so an install made under
    /// the old name is still found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub renamed_from: Vec<String>,
    /// Releases read from a web page instead of a forge, for projects that publish their
    /// builds on their own site. Such an entry may have no repository: its Android app id is
    /// then its identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<Page>,
}

/// A download page and how to find the newest build on it, the way Obtainium reads one.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Page {
    /// https address of the page (HTML, or JSON listing download addresses).
    pub url: String,
    /// Regular expression a download address must match.
    #[serde(default)]
    pub links: String,
    /// Pages to go through first: each pattern picks the link to open next.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub follow: Vec<String>,
    /// Find addresses anywhere in the page's text, not only in links.
    #[serde(default)]
    pub anywhere: bool,
    /// Take the first matching address as the page lists it instead of sorting them.
    #[serde(default)]
    pub no_sort: bool,
    /// Take the lowest address after sorting rather than the highest.
    #[serde(default)]
    pub reverse: bool,
    /// Sort by the address's last part (the file name) only.
    #[serde(default)]
    pub by_file: bool,
    /// Regular expression for the version, matched against the address (or the whole page).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// How the version is put together from the expression's groups, e.g. `$1` (the default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_groups: Option<String>,
    /// Match the version against the whole page instead of the address.
    #[serde(default)]
    pub version_from_page: bool,    /// The User-Agent the site wants, when it answers only some clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
}

impl Source {
    /// The project's identity: host and repository, lower case (GitHub and its kin treat
    /// names case-blind), e.g. `github.com/zelda64recomp/zelda64recomp`.
    pub fn key(&self) -> String {
        key_of(self.host(), &self.repo)
    }

    pub fn host(&self) -> &str {
        match (&self.forge, self.gitlab) {
            (Some(h), _) => h,
            (None, true) => "gitlab.com",
            (None, false) => "github.com",
        }
    }

    /// Identity keys of the names it had before.
    pub fn old_keys(&self) -> impl Iterator<Item = String> + '_ {
        self.renamed_from.iter().map(|r| key_of(self.host(), r))
    }
}

pub fn key_of(host: &str, repo: &str) -> String {
    format!("{}/{}", host.to_ascii_lowercase(), repo.trim_matches('/').trim_end_matches(".git").to_ascii_lowercase())
}

/// One Addon's listing of a merged project: where it came from and what it offers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceRef {
    pub addon: String,
    pub addon_name: String,
    /// The entry's id in that Addon.
    pub source_id: String,
    pub support: Support,
    /// Its page on the source's own site, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// Romora's id for a project: `owner--repo` on GitHub, `host--owner--repo` elsewhere, lower
/// case, other characters as `-`. GitHub owners can't hold `--`, so ids don't collide.
pub fn id_for(source: &Source) -> String {
    let path = source.repo.trim_matches('/').trim_end_matches(".git").split('/').map(clean_id).collect::<Vec<_>>().join("--");
    match source.host() {
        "github.com" => path,
        host => format!("{}--{path}", clean_id(host)),
    }
}

pub(super) fn clean_id(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect()
}

pub(super) fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._".contains(c))
        && !id.starts_with(['.', '-'])
}

/// A bare host name: letters, digits, `-` and dots, with at least one dot.
pub(super) fn forge_host_ok(host: &str) -> bool {
    host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}
