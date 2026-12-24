//! Twitch tabs that wait for a streamer: noticing that a channel went live, and a light page to
//! play its sound in until the user opens the tab.
use crate::store::host;
use std::{os::windows::process::CommandExt, path::PathBuf, process::Command, sync::Mutex};

/// Filled by the checking thread: channel, and whether it is live.
pub static RESULTS: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());

/// Marks the player page as ours, so the script in `web.rs` turns the picture off only there.
pub const MARK: &str = "#aqualite-sound";

/// The channel a Twitch address is about, unless it is one of Twitch's other pages.
pub fn channel(url: &str) -> Option<String> {
    const PAGES: [&str; 20] = ["directory", "downloads", "drops", "following", "friends", "inventory", "jobs", "login", "logout", "messages",
        "prime", "search", "settings", "signup", "store", "subscriptions", "team", "turbo", "videos", "wallet"];
    if !matches!(host(url), "twitch.tv" | "www.twitch.tv" | "m.twitch.tv") {
        return None;
    }
    let path = url.split_once("://")?.1.split(['?', '#']).next()?.split_once('/')?.1;
    let name = path.trim_end_matches('/').to_ascii_lowercase();
    let valid = (3..=25).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    (valid && !PAGES.contains(&name.as_str())).then_some(name)
}

/// Twitch's own pop-out player: no chat, no page around it.
pub fn player(channel: &str, volume: f64) -> String {
    format!("https://player.twitch.tv/?channel={channel}&parent=twitch.tv&player=popout&muted=false&volume={volume}{MARK}")
}

/// Ask whether a channel is live. Needs no login or key: Twitch has a public preview picture for
/// every live channel and answers with a redirect when there is none. Slow, so not for the
/// window's own thread. `None` when Twitch can't be reached or answers something else.
pub fn is_live(channel: &str) -> Option<bool> {
    let curl = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\curl.exe");
    // AQUALITE_PREVIEWS is only for testing
    let base = std::env::var("AQUALITE_PREVIEWS").unwrap_or_else(|_| "https://static-cdn.jtvnw.net/previews-ttv".into());
    let url = format!("{base}/live_user_{channel}-80x45.jpg");
    let out = Command::new(curl).args(["-qs", "-m", "20", "-o", "NUL", "-w", "%{http_code}", &url]).creation_flags(0x0800_0000).output().ok()?;
    match out.stdout.as_slice() {
        b"200" => Some(true),
        b"302" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels() {
        assert_eq!(channel("https://www.twitch.tv/Some_One?x=1").as_deref(), Some("some_one"));
        assert_eq!(channel("https://twitch.tv/abc/").as_deref(), Some("abc"));
        for other in ["https://www.twitch.tv/", "https://www.twitch.tv", "https://www.twitch.tv/directory", "https://www.twitch.tv/abc/videos",
            "https://player.twitch.tv/?channel=abc", "https://evil.com/abc", "https://www.twitch.tv/a%20b", ""] {
            assert_eq!(channel(other), None, "{other}");
        }
    }
}
