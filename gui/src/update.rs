// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Update notice. Reads https://nember.org/miner-version.json once at start and
//! then once a day. Nothing is downloaded or installed: the Download button only
//! opens the release page in the browser.
//!
//! The file (older miners read only `latest` and `url`):
//! {"latest":"1.2.7","url":"…","gui":"0.1.0-beta","gui_url":"…",
//!  "important":false,"important_note":""}

use serde::Deserialize;

pub const VERSION_URL: &str = "https://nember.org/miner-version.json";
pub const RELEASES_URL: &str = "https://github.com/nember-coin/nember-miner/releases/latest";

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct VersionFile {
    pub latest: String,
    pub url: String,
    pub gui: String,
    pub gui_url: String,
    pub important: bool,
    pub important_note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    UpToDate,
    New { version: String, url: String },
    Important { version: String, url: String, note: String },
}

/// "1.2.7" → (1,2,7,true); "0.1.0-beta" → (0,1,0,false): a beta is older than the release.
fn key(v: &str) -> Option<(u32, u32, u32, bool)> {
    let v = v.trim().trim_start_matches('v');
    // Build metadata ("1.2.7+commit.f73165a") does not change the order.
    let v = v.split_once('+').map_or(v, |(c, _)| c);
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let mut it = core.split('.').map(|p| p.parse::<u32>());
    let k = (it.next()?.ok()?, it.next().unwrap_or(Ok(0)).ok()?, it.next().unwrap_or(Ok(0)).ok()?, pre.is_none());
    Some(k)
}

pub fn newer(remote: &str, local: &str) -> bool {
    match (key(remote), key(local)) {
        (Some(r), Some(l)) => r > l,
        _ => false,
    }
}

/// A download link from the version file may only lead to Nember's releases or website,
/// not to a chat invite, even if the file on the website was changed by someone else.
fn safe_url(u: &str) -> String {
    let download = u.starts_with("https://github.com/nember-coin/") || u.starts_with("https://nember.org/");
    if download && crate::platform::allowed_url(u) { u.to_string() } else { RELEASES_URL.to_string() }
}

/// Decides what the window shows. `miner` is None when nember-miner.exe was not found.
pub fn decide(f: &VersionFile, gui: &str, miner: Option<&str>) -> Notice {
    let gui_new = !f.gui.is_empty() && newer(&f.gui, gui);
    let miner_new = miner.is_some_and(|m| !f.latest.is_empty() && newer(&f.latest, m));
    if !gui_new && !miner_new {
        return Notice::UpToDate;
    }
    let (version, url) = if gui_new {
        (format!("GUI {}", f.gui), safe_url(if f.gui_url.is_empty() { &f.url } else { &f.gui_url }))
    } else {
        (f.latest.clone(), safe_url(&f.url))
    };
    if f.important {
        Notice::Important { version, url, note: f.important_note.chars().take(200).collect() }
    } else {
        Notice::New { version, url }
    }
}

/// Fetches the file. Any error simply means "no notice".
pub fn fetch(gui_version: &str) -> Option<VersionFile> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .user_agent(format!("nember-miner-gui/{gui_version}"))
        .build()
        .into();
    let body = agent.get(VERSION_URL).call().ok()?.body_mut().with_config().limit(64 * 1024).read_to_string().ok()?;
    serde_json::from_str(&body).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_order() {
        assert!(newer("1.2.8", "1.2.7"));
        assert!(newer("1.10.0", "1.9.9"));
        assert!(!newer("1.2.7", "1.2.7"));
        assert!(!newer("1.2.6", "1.2.7"));
        assert!(newer("0.1.0", "0.1.0-beta"));
        assert!(!newer("0.1.0-beta", "0.1.0"));
        assert!(newer("v1.3.0-mainnet", "1.2.7") || newer("1.3.0", "1.2.7"));
        assert!(!newer("garbage", "1.2.7"));
        assert!(newer("1.2.8", "1.2.7+commit.f73165a"));
        assert!(!newer("1.2.7", "1.2.7+commit.f73165a"));
    }

    #[test]
    fn today_file_means_up_to_date() {
        // the live file as it is today, without the new fields
        let f: VersionFile = serde_json::from_str(r#"{"latest":"1.2.7","url":"https://github.com/nember-coin/nember-miner/releases/latest"}"#).unwrap();
        assert_eq!(decide(&f, "0.1.0-beta", Some("1.2.7")), Notice::UpToDate);
        assert_eq!(decide(&f, "0.1.0-beta", None), Notice::UpToDate);
    }

    #[test]
    fn new_and_important() {
        let mut f: VersionFile = serde_json::from_str(r#"{"latest":"1.2.8","url":"https://github.com/nember-coin/nember-miner/releases/latest"}"#).unwrap();
        assert!(matches!(decide(&f, "0.1.0-beta", Some("1.2.7")), Notice::New { ref version, .. } if version == "1.2.8"));
        f.gui = "0.2.0".into();
        assert!(matches!(decide(&f, "0.1.0-beta", Some("1.2.8")), Notice::New { ref version, .. } if version == "GUI 0.2.0"));
        f.important = true;
        f.important_note = "Network upgrade at block 50000.".into();
        assert!(matches!(decide(&f, "0.1.0-beta", Some("1.2.8")), Notice::Important { .. }));
    }

    #[test]
    fn foreign_links_are_replaced() {
        let f: VersionFile = serde_json::from_str(r#"{"latest":"9.0.0","url":"https://evil.example/download"}"#).unwrap();
        match decide(&f, "0.1.0-beta", Some("1.2.7")) {
            Notice::New { url, .. } => assert_eq!(url, RELEASES_URL),
            n => panic!("{n:?}"),
        }
        for bad in ["https://discord.gg/someinvite", "https://github.com/nember-coin/../x/y"] {
            assert_eq!(safe_url(bad), RELEASES_URL);
        }
        assert_eq!(safe_url("https://github.com/nember-coin/nember-miner/releases/tag/v1.2.8"), "https://github.com/nember-coin/nember-miner/releases/tag/v1.2.8");
    }
}
