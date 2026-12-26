//! Newer versions of TeleLink. The app asks GitHub for the last release; everything about the answer is decided here.

use crate::settings::{Prefs, pref};
use serde_json::Value;

const REPO: &str = env!("CARGO_PKG_REPOSITORY");
pub(crate) const MINE: &str = env!("CARGO_PKG_VERSION");
/// Not a whole day, so somebody who opens the app at the same time every morning is not a day late.
const EVERY: i64 = 20 * 60 * 60;

/// A version newer than this one.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Update {
    pub version: String,
    /// The file for this device.
    pub file: String,
    /// What is new in it.
    pub page: String,
}

/// Where the last release is described. The question carries nothing about the user.
#[uniffi::export]
pub fn update_source() -> String {
    format!("{}/releases/latest", REPO.replace("https://github.com/", "https://api.github.com/repos/"))
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut next = || parts.next().filter(|p| p.len() < 7 && p.bytes().all(|b| b.is_ascii_digit()))?.parse().ok();
    let all = [next()?, next()?, next()?];
    parts.next().is_none().then_some(all)
}

fn newer(version: &str) -> bool {
    matches!((numbers(version), numbers(MINE)), (Some(a), Some(b)) if a > b)
}

/// The version and the file for this device, whose name ends with `ending`. Nothing if the answer is no release.
/// Addresses in the answer are not used: they are put together from the names here.
pub(crate) fn read(answer: &str, ending: &str) -> Option<(String, String)> {
    let v: Value = serde_json::from_str(answer).ok()?;
    let version = v["tag_name"].as_str()?.strip_prefix('v')?;
    numbers(version)?;
    let plain = |n: &&str| n.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    let file = v["assets"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).filter(plain).find(|n| !ending.is_empty() && n.ends_with(ending));
    Some((version.to_owned(), file.unwrap_or_default().to_owned()))
}

/// The newer version found last. After the update it is this one, and there is nothing to say any more.
pub(crate) fn known(p: &Prefs) -> Option<Update> {
    let version = pref(p, "update-version");
    if !newer(&version) {
        return None;
    }
    let page = format!("{REPO}/releases/tag/v{version}");
    let file = match pref(p, "update-file").as_str() {
        "" | "0" => page.clone(),
        name => format!("{REPO}/releases/download/v{version}/{name}"),
    };
    Some(Update { version, file, page })
}

pub(crate) fn due(p: &Prefs, now: i64) -> bool {
    let last: i64 = pref(p, "update-looked").parse().unwrap_or(0);
    // A clock that was set back must not stop it for ever.
    pref(p, "updates") == "1" && !(last..last + EVERY).contains(&now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_higher_numbers_are_newer() {
        assert!(newer("99.0.0") && newer(&MINE.replace("0.", "1.")));
        for v in [MINE, "0.0.9", "0", "", "99.0", "99.0.0.0", "99.0.0-beta", "+99.0.0", "99999999.0.0"] {
            assert!(!newer(v), "{v}");
        }
    }

    #[test]
    fn a_release_is_read_with_care() {
        let answer = r#"{"tag_name": "v99.1.0", "assets": [{"name": "../x-x64.exe"}, {"name": "TeleLink-Setup-99.1.0-x64.exe", "browser_download_url": "https://bad.example"}]}"#;
        assert_eq!(read(answer, "-x64.exe"), Some(("99.1.0".into(), "TeleLink-Setup-99.1.0-x64.exe".into())));
        assert_eq!(read(answer, "-high.apk"), Some(("99.1.0".into(), String::new())));
        for bad in ["", "{}", "<html>", r#"{"tag_name": "v1/../..", "assets": []}"#, r#"{"message": "API rate limit exceeded"}"#] {
            assert_eq!(read(bad, ".dmg"), None);
        }
        let mut p = Prefs::new();
        assert!(known(&p).is_none() && due(&p, 1_000_000));
        p.insert("update-version".into(), "99.1.0".into());
        assert_eq!(known(&p).unwrap().file, known(&p).unwrap().page);
        p.insert("update-file".into(), "a.dmg".into());
        p.insert("update-looked".into(), "1000000".into());
        assert_eq!(known(&p).unwrap().file, format!("{REPO}/releases/download/v99.1.0/a.dmg"));
        assert!(!due(&p, 1_000_100) && due(&p, 1_000_000 + EVERY) && due(&p, 5));
        p.insert("updates".into(), "0".into());
        assert!(!due(&p, 9_000_000));
    }
}
