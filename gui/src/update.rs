// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Update notice. Reads https://nember.org/miner-version.json at start and
//! then every 6 hours. Nothing is downloaded or installed: the Download button only
//! opens the release page in the browser. The file gives numbers only: the link and the
//! words are built in, so a changed file cannot send anybody elsewhere.
//!
//! The file (older miners read only `latest` and `url`):
//! {"latest":"1.2.7","url":"…","gui":"0.1.0-beta","gui_url":"…",
//!  "important":false,"important_note":""}
//! `url`, `gui_url` and `important_note` are for versions before 0.3 and are not read here.

use serde::Deserialize;

pub const VERSION_URL: &str = "https://nember.org/miner-version.json";
pub const RELEASES_URL: &str = "https://github.com/nember-coin/nember-miner/releases/latest";
/// All releases, the newest first: a beta of this program is not "latest" on GitHub.
pub const ALL_RELEASES_URL: &str = "https://github.com/nember-coin/nember-miner/releases";

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct VersionFile {
    pub latest: String,
    pub gui: String,
    pub important: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    UpToDate,
    New { version: String, url: &'static str },
    Important { version: String, url: &'static str },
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

/// The version as it is shown: numbers, and at most a word that every beta has. A sentence
/// or an address after the numbers is left out.
fn shown(v: &str) -> String {
    let Some((a, b, c, _)) = key(v) else { return String::new() };
    let pre = v.split_once('+').map_or(v, |(v, _)| v).split_once('-').map_or("", |(_, p)| p);
    let word = pre.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    if ["alpha", "beta", "rc"].contains(&word) && pre.len() < 12 { format!("{a}.{b}.{c}-{pre}") } else { format!("{a}.{b}.{c}") }
}

/// Decides what the window shows. `miner` is None when nember-miner.exe was not found.
pub fn decide(f: &VersionFile, gui: &str, miner: Option<&str>) -> Notice {
    let gui_new = !f.gui.is_empty() && newer(&f.gui, gui);
    let miner_new = miner.is_some_and(|m| !f.latest.is_empty() && newer(&f.latest, m));
    if !gui_new && !miner_new {
        return Notice::UpToDate;
    }
    let (version, url) = if gui_new {
        let both = if miner_new { format!(", nember-miner {}", shown(&f.latest)) } else { String::new() };
        (format!("GUI {}{both}", shown(&f.gui)), ALL_RELEASES_URL)
    } else {
        (shown(&f.latest), RELEASES_URL)
    };
    if f.important { Notice::Important { version, url } } else { Notice::New { version, url } }
}

/// Fetches the file. Any error simply means "no notice".
pub fn fetch(gui_version: &str) -> Option<VersionFile> {
    // The test build can be given the file's text, NEMBER_GUI_TEST_VERSION="{…}".
    #[cfg(feature = "test-hooks")]
    if let Ok(t) = std::env::var("NEMBER_GUI_TEST_VERSION") {
        return serde_json::from_str(&t).ok();
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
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
        assert!(matches!(decide(&f, "0.1.0-beta", Some("1.2.7")), Notice::New { ref version, .. } if version == "GUI 0.2.0, nember-miner 1.2.8"));
        f.important = true;
        assert!(matches!(decide(&f, "0.1.0-beta", Some("1.2.8")), Notice::Important { .. }));
    }

    #[test]
    fn the_file_cannot_send_anybody_elsewhere() {
        let read = |t: &str| serde_json::from_str::<VersionFile>(t).unwrap();
        let bad = read(r#"{"latest":"9.0.0-get it at evil.example","url":"https://evil.example/","gui":"9.9.9-beta.evil.example","gui_url":"https://nember.org/other","important":true,"important_note":"Go to evil.example"}"#);
        assert_eq!(decide(&bad, "0.1.0-beta", None), Notice::Important { version: "GUI 9.9.9".into(), url: ALL_RELEASES_URL });
        assert_eq!(decide(&bad, "0.1.0-beta", Some("1.2.7")), Notice::Important { version: "GUI 9.9.9, nember-miner 9.0.0".into(), url: ALL_RELEASES_URL });
        assert_eq!(decide(&bad, "10.0.0", Some("1.2.7")), Notice::Important { version: "9.0.0".into(), url: RELEASES_URL });
        for (v, s) in [("1.2.9", "1.2.9"), ("v0.3.0-beta", "0.3.0-beta"), ("0.3.0-rc.2", "0.3.0-rc.2"), ("1.2.9-mainnet", "1.2.9"), ("1.2.7+commit.f7", "1.2.7"), ("garbage", "")] {
            assert_eq!(shown(v), s.to_string());
        }
        assert!([RELEASES_URL, ALL_RELEASES_URL].iter().all(|u| crate::platform::allowed_url(u)));
    }
}
