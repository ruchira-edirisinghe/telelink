//! Newer versions of TeleLink. The app asks GitHub for the last release; everything about the answer is decided here.

use crate::settings::{Prefs, pref};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::sync::{Mutex, PoisonError};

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
    /// Where it is described.
    pub page: String,
    /// How large the file is, and its SHA-256. Without them the apps leave the download to a browser.
    pub size: u64,
    pub digest: String,
    /// What is new in it.
    pub notes: Vec<Note>,
}

/// One line about what is new.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Note {
    /// The heading of the lines after it.
    pub title: bool,
    pub text: String,
    /// Its first sentence, for places without much room.
    pub short: String,
}

/// How far the download is. It belongs to the program, not to one account.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Enum)]
pub enum UpdateStep {
    #[default]
    Idle,
    Loading { percent: u8 },
    /// It is here, it is the right file, and it can be installed.
    Ready,
    Failed { why: String },
}

static STEP: Mutex<UpdateStep> = Mutex::new(UpdateStep::Idle);

pub(crate) fn step() -> UpdateStep {
    STEP.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub(crate) fn go_to(new: UpdateStep) -> bool {
    let mut now = STEP.lock().unwrap_or_else(PoisonError::into_inner);
    let other = *now != new;
    *now = new;
    other
}

/// Whether the file at `path` is the one the release describes, byte for byte.
#[uniffi::export]
pub fn update_fits(path: String, digest: String) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let (mut sum, mut some) = (Sha256::new(), vec![0; 1 << 16]);
    loop {
        match file.read(&mut some) {
            Ok(0) => break,
            Ok(n) => sum.update(&some[..n]),
            Err(_) => return false,
        }
    }
    let is: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    !digest.is_empty() && is.eq_ignore_ascii_case(&digest)
}

/// What is new in the version that is running.
#[uniffi::export]
pub fn news() -> Vec<Note> {
    notes(include_str!("news.md"))
}

/// The version that is running.
#[uniffi::export]
pub fn my_version() -> String {
    MINE.into()
}

/// The text of a line without Markdown, and without the numbers of issues.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find('[') {
        let link = rest[at..].find("](").and_then(|m| rest[at + m..].find(')').map(|end| (at + m, at + m + end)));
        let Some((middle, end)) = link else { break };
        out.push_str(&rest[..at]);
        let words = &rest[at + 1..middle];
        if !words.starts_with('#') {
            out.push_str(words);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    let out = out.replace("**", "").replace('`', "").replace("()", "");
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ").replace(" .", ".");
    out.chars().filter(|c| !c.is_control()).take(400).collect()
}

fn short(text: &str) -> String {
    let first = text.split_once(". ").map_or(text, |(a, _)| a);
    if first.chars().count() <= 84 {
        return first.to_owned();
    }
    let cut: String = first.chars().take(80).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(&*cut, |(a, _)| a).trim_end_matches([',', ':', ';']))
}

/// The parts of a release's description that say what changed: "New", "Better", "Fixed" and the like. How to
/// download and install it is left out.
pub(crate) fn notes(text: &str) -> Vec<Note> {
    let mut out: Vec<Note> = Vec::new();
    let mut inside = false;
    let mut add = |title: bool, text: String| {
        if text.is_empty() || out.len() >= 80 {
            return;
        }
        // A heading with nothing below it says nothing.
        if title && out.last().is_some_and(|n| n.title) {
            out.pop();
        }
        let short = short(&text);
        out.push(Note { title, text, short });
    };
    for line in text.lines().map(str::trim) {
        if let Some(head) = line.strip_prefix("## ") {
            let low = head.to_lowercase();
            inside = ["new", "better", "fixed", "changed", "faster", "safer", "security"].iter().any(|w| low.contains(w));
            if inside {
                add(true, plain(head));
            }
        } else if !inside {
        } else if line.len() > 4 && line.starts_with("**") && line.ends_with("**") {
            add(true, plain(line));
        } else if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            if !item.starts_with("[All ") {
                add(false, plain(item));
            }
        }
    }
    if out.last().is_some_and(|n| n.title) {
        out.pop();
    }
    out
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

/// What the last release says about itself.
#[derive(Default, Debug, PartialEq)]
pub(crate) struct Release {
    pub version: String,
    pub file: String,
    pub size: u64,
    pub digest: String,
    pub notes: Vec<Note>,
}

/// The release with the file for this device, whose name ends with `ending`. Nothing if the answer is no release.
/// Addresses in the answer are not used: they are put together from the names here.
pub(crate) fn read(answer: &str, ending: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(answer).ok()?;
    let version = v["tag_name"].as_str()?.strip_prefix('v')?;
    numbers(version)?;
    let plain = |n: &&str| n.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    let fits = |a: &&Value| a["name"].as_str().filter(plain).is_some_and(|n| !ending.is_empty() && n.ends_with(ending));
    let asset = v["assets"].as_array().into_iter().flatten().find(fits).unwrap_or(&Value::Null);
    let digest = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()));
    Some(Release {
        version: version.to_owned(),
        file: asset["name"].as_str().unwrap_or_default().to_owned(),
        size: asset["size"].as_u64().unwrap_or(0),
        digest: digest.unwrap_or_default().to_owned(),
        notes: notes(v["body"].as_str().unwrap_or_default()),
    })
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
    let digest = Some(pref(p, "update-digest")).filter(|d| d.len() == 64).unwrap_or_default();
    Some(Update { version, file, page, size: pref(p, "update-size").parse().unwrap_or(0), digest, notes: serde_json::from_str(&pref(p, "update-notes")).unwrap_or_default() })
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
        let file = |ending| read(answer, ending).map(|r| (r.version, r.file));
        assert_eq!(file("-x64.exe"), Some(("99.1.0".into(), "TeleLink-Setup-99.1.0-x64.exe".into())));
        assert_eq!(file("-high.apk"), Some(("99.1.0".into(), String::new())));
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

    #[test]
    fn the_description_becomes_a_few_lines() {
        let text = "Hello.\n\n![x](https://a/b.webp)\n## Download\n- not this\n## New\n\n**Your chats**\n- It is **fast** in [Settings](https://a/b), `here`\n**Empty**\n## Fixed\n- Gone ([#37](https://a/37))\n- [All closed issues](https://a)\n## Good to know\n- nor this";
        let line = |title, text: &str| Note { title, text: text.into(), short: text.into() };
        assert_eq!((short("One. Two"), short(&"word, ".repeat(30)).chars().count() < 82), ("One".into(), true));
        assert_eq!(notes(text), [line(true, "Your chats"), line(false, "It is fast in Settings, here"), line(true, "Fixed"), line(false, "Gone")]);
        assert!(notes("").is_empty() && notes("## New").is_empty() && notes("## New\n- [a](b [c").len() == 2);
        assert!(news().iter().any(|n| !n.title), "news.md says nothing");
    }

    #[test]
    fn only_the_right_file_fits() {
        let path = std::env::temp_dir().join(format!("telelink-fits-{}", std::process::id()));
        std::fs::write(&path, "abc").unwrap();
        let fits = |d: &str| update_fits(path.to_string_lossy().into_owned(), d.into());
        assert!(fits("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert!(!fits("") && !fits("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ae"));
        std::fs::remove_file(&path).unwrap();
        assert!(!fits("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        let sum = "a".repeat(64);
        let r = read(&format!(r###"{{"tag_name": "v99.1.0", "body": "## New\n- Yes", "assets": [{{"name": "a.dmg", "size": 7, "digest": "sha256:{sum}"}}]}}"###), ".dmg").unwrap();
        assert_eq!((r.size, r.digest, r.notes.len()), (7, sum, 2));
    }
}
