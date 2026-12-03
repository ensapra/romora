//! RetroAchievements Web API (`/API/API_*.php`, needs the player's own web API key) and the
//! client sign-in emulators use (`dorequest.php?r=login2`), which turns the password into
//! the login token emulators keep. Docs: https://api-docs.retroachievements.org
//!
//! Parsing is kept apart from the requests so it is tested without the network.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SITE: &str = "https://retroachievements.org";
const MEDIA: &str = "https://media.retroachievements.org";

async fn web<T: DeserializeOwned>(endpoint: &str, key: &str, query: &[(&str, &str)]) -> Result<T, String> {
    let r = crate::romm::http()
        .get(format!("{SITE}/API/{endpoint}.php"))
        .query(&[("y", key)])
        .query(query)
        .send()
        .await
        .map_err(|e| format!("Could not reach RetroAchievements: {e}"))?;
    match r.status().as_u16() {
        200..=299 => r.json().await.map_err(|e| format!("RetroAchievements sent something unexpected: {e}")),
        401 | 403 => Err("RetroAchievements did not accept the web API key".into()),
        404 => Err("RetroAchievements does not know that user or game".into()),
        429 => Err("RetroAchievements is busy. Try again in a minute.".into()),
        s => Err(format!("RetroAchievements answered with {s}")),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Profile {
    /// The user name as RetroAchievements spells it.
    pub user: String,
}

/// Checks the web API key by reading the player's profile.
pub async fn profile(user: &str, key: &str) -> Result<Profile, String> {
    web("API_GetUserProfile", key, &[("u", user)]).await
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LoginReply {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

/// The user name and login token for emulators, from the player's password.
fn parse_login(body: &str) -> Result<(String, String), String> {
    let r: LoginReply = serde_json::from_str(body).map_err(|_| "RetroAchievements sent something unexpected".to_string())?;
    match (r.success, r.user, r.token) {
        (true, Some(user), Some(token)) if !token.is_empty() => Ok((user, token)),
        _ => Err(r.error.unwrap_or_else(|| "Wrong user name or password".into())),
    }
}

pub async fn login(user: &str, password: &str) -> Result<(String, String), String> {
    let r = crate::romm::http()
        .post(format!("{SITE}/dorequest.php"))
        .form(&[("r", "login2"), ("u", user), ("p", password)])
        .send()
        .await
        .map_err(|e| format!("Could not reach RetroAchievements: {e}"))?;
    let body = r.text().await.map_err(|e| e.to_string())?;
    parse_login(&body)
}

/// A game in a console's list, with the ROM hashes its achievements work with.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ListedGame {
    #[serde(rename = "ID")]
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub hashes: Vec<String>,
}

/// Every game with achievements on a console, with hashes.
pub async fn game_list(console: u32, key: &str) -> Result<Vec<ListedGame>, String> {
    web("API_GetGameList", key, &[("i", &console.to_string()), ("f", "1"), ("h", "1")]).await
}

/// One achievement as the info panel shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Achievement {
    pub id: u64,
    pub title: String,
    pub description: String,
    pub points: u32,
    /// Badge image; a grey one while locked.
    pub badge: String,
    /// When the player unlocked it (ISO 8601, UTC), hardcore or not.
    pub unlocked: Option<String>,
    pub hardcore: bool,
    #[serde(skip)]
    order: i64,
}

/// A game's achievements and the player's progress.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    pub game_id: u64,
    pub title: String,
    pub console: String,
    pub icon: Option<String>,
    /// The game's page on RetroAchievements.
    pub url: String,
    pub total: u32,
    pub earned: u32,
    pub earned_hardcore: u32,
    pub points: u32,
    pub points_earned: u32,
    /// `mastered`, `completed`, `beaten-hardcore` or `beaten-softcore`, when awarded.
    pub award: Option<String>,
    /// Unlocked ones first, newest first; then the rest in the set's own order.
    pub achievements: Vec<Achievement>,
}

/// `2016-03-12 17:47:29` (UTC) as ISO 8601.
fn iso(date: &str) -> String {
    format!("{}Z", date.trim().replacen(' ', "T", 1))
}

fn num(v: &Value, key: &str) -> u64 {
    match &v[key] {
        Value::Number(n) => n.as_u64().unwrap_or(0),
        Value::String(s) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// Reads `API_GetGameInfoAndUserProgress`. `Achievements` is an object keyed by id, or an
/// empty array for games without any.
pub fn parse_progress(v: &Value) -> Result<Progress, String> {
    let game_id = num(v, "ID");
    if game_id == 0 {
        return Err("RetroAchievements does not know this game".into());
    }
    let list: Vec<&Value> = match &v["Achievements"] {
        Value::Object(m) => m.values().collect(),
        Value::Array(a) => a.iter().collect(),
        _ => Vec::new(),
    };
    let mut achievements: Vec<Achievement> = list
        .into_iter()
        .map(|a| {
            let hardcore = text(a, "DateEarnedHardcore");
            let unlocked = text(a, "DateEarned").or_else(|| hardcore.clone());
            let badge = text(a, "BadgeName").unwrap_or_else(|| "00000".into());
            Achievement {
                id: num(a, "ID"),
                title: text(a, "Title").unwrap_or_default(),
                description: text(a, "Description").unwrap_or_default(),
                points: num(a, "Points") as u32,
                badge: if unlocked.is_some() { format!("{MEDIA}/Badge/{badge}.png") } else { format!("{MEDIA}/Badge/{badge}_lock.png") },
                unlocked: unlocked.as_deref().map(iso),
                hardcore: hardcore.is_some(),
                order: num(a, "DisplayOrder") as i64,
            }
        })
        .collect();
    achievements.sort_by(|a, b| match (&a.unlocked, &b.unlocked) {
        (Some(x), Some(y)) => y.cmp(x),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => (a.order, a.id).cmp(&(b.order, b.id)),
    });
    let points = achievements.iter().map(|a| a.points).sum();
    let points_earned = achievements.iter().filter(|a| a.unlocked.is_some()).map(|a| a.points).sum();
    let earned = achievements.iter().filter(|a| a.unlocked.is_some()).count() as u32;
    Ok(Progress {
        game_id,
        title: text(v, "Title").unwrap_or_default(),
        console: text(v, "ConsoleName").unwrap_or_default(),
        icon: text(v, "ImageIcon").map(|p| format!("{MEDIA}{p}")),
        url: format!("{SITE}/game/{game_id}"),
        total: achievements.len() as u32,
        earned,
        earned_hardcore: achievements.iter().filter(|a| a.hardcore).count() as u32,
        points,
        points_earned,
        award: text(v, "HighestAwardKind"),
        achievements,
    })
}

pub async fn progress(game: u64, user: &str, key: &str) -> Result<Progress, String> {
    let v: Value = web("API_GetGameInfoAndUserProgress", key, &[("g", &game.to_string()), ("u", user), ("a", "1")]).await?;
    parse_progress(&v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_progress_newest_unlocks_first() {
        let v: Value = serde_json::from_str(
            r#"{"ID":1,"Title":"Sonic the Hedgehog","ConsoleName":"Mega Drive","ImageIcon":"/Images/067895.png",
            "Achievements":{
              "9":{"ID":9,"Title":"That Was Easy","Description":"Act 1","Points":3,"BadgeName":"250336","DisplayOrder":1,
                   "DateEarned":"2016-03-12 17:47:29","DateEarnedHardcore":"2016-03-12 17:47:29"},
              "10":{"ID":10,"Title":"Later","Description":"","Points":10,"BadgeName":"250337","DisplayOrder":2,
                   "DateEarned":"2020-01-01 00:00:00"},
              "12":{"ID":12,"Title":"Locked B","Description":"","Points":5,"BadgeName":"3","DisplayOrder":4},
              "11":{"ID":11,"Title":"Locked A","Description":"","Points":25,"BadgeName":"2","DisplayOrder":3}
            },
            "NumAwardedToUser":2,"HighestAwardKind":null}"#,
        )
        .unwrap();
        let p = parse_progress(&v).unwrap();
        assert_eq!((p.total, p.earned, p.earned_hardcore), (4, 2, 1));
        assert_eq!((p.points, p.points_earned), (43, 13));
        let titles: Vec<&str> = p.achievements.iter().map(|a| a.title.as_str()).collect();
        assert_eq!(titles, ["Later", "That Was Easy", "Locked A", "Locked B"]);
        assert_eq!(p.achievements[0].unlocked.as_deref(), Some("2020-01-01T00:00:00Z"));
        assert!(p.achievements[2].badge.ends_with("/Badge/2_lock.png"));
        assert_eq!(p.icon.as_deref(), Some("https://media.retroachievements.org/Images/067895.png"));
        assert_eq!(p.url, "https://retroachievements.org/game/1");
        assert_eq!(p.award, None);
    }

    #[test]
    fn games_without_achievements_and_unknown_games() {
        let v: Value = serde_json::from_str(r#"{"ID":5,"Title":"X","Achievements":[]}"#).unwrap();
        assert_eq!(parse_progress(&v).unwrap().total, 0);
        let v: Value = serde_json::from_str(r#"{"ID":0}"#).unwrap();
        assert!(parse_progress(&v).is_err());
    }

    #[test]
    fn reads_the_emulator_login() {
        assert_eq!(
            parse_login(r#"{"Success":true,"User":"Player","Token":"abc","Score":1}"#).unwrap(),
            ("Player".to_string(), "abc".to_string())
        );
        assert_eq!(
            parse_login(r#"{"Success":false,"Error":"Invalid user/password combination. Please try again.","Code":"invalid_credentials"}"#)
                .unwrap_err(),
            "Invalid user/password combination. Please try again."
        );
        assert!(parse_login("<html>").is_err());
    }

    #[test]
    fn reads_the_game_list() {
        let list: Vec<ListedGame> =
            serde_json::from_str(r#"[{"Title":"Advanced Busterhawk","ID":3684,"ConsoleID":1,"Hashes":["8bd4a97783cda077c342173df0a9b51e"]}]"#)
                .unwrap();
        assert_eq!(list[0].id, 3684);
        assert_eq!(list[0].hashes.len(), 1);
    }
}
