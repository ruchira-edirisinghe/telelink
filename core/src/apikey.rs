//! Telegram lets an app log in only with an API ID and its hash. TeleLink comes without any: everybody makes
//! their own at my.telegram.org. This is the guide for that, the check of what was typed, and where it is kept.

use crate::vault;
use serde::{Deserialize, Serialize};

const FILE: &str = "api.bin";
/// Published with Telegram's own apps and examples. Telegram blocks logins that borrow them.
const NOT_YOURS: [i32; 9] = [4, 5, 6, 8, 2040, 2496, 10840, 17349, 94575];

#[derive(Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ApiKey {
    pub id: i32,
    pub hash: String,
}

/// The hash works like a password, so it never ends up in a log.
impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ApiKey({})", self.id)
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum ApiCheck {
    Good { key: ApiKey },
    Bad { text: String },
}

/// Something to type into Telegram's form, or an example of what it shows.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ApiValue {
    pub name: String,
    pub value: String,
    pub copy: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ApiStep {
    pub title: String,
    pub text: String,
    /// A smaller line for when something looks different.
    pub hint: String,
    pub button: String,
    pub url: String,
    pub values: Vec<ApiValue>,
}

#[uniffi::export]
pub fn api_steps() -> Vec<ApiStep> {
    let step = |title: &str, text: &str, hint: &str, button: &str, url: &str, values: &[(&str, &str, bool)]| ApiStep {
        title: title.into(),
        text: text.into(),
        hint: hint.into(),
        button: button.into(),
        url: url.into(),
        values: values.iter().map(|(n, v, c)| ApiValue { name: (*n).into(), value: (*v).into(), copy: *c }).collect(),
    };
    const APPS: &str = "https://my.telegram.org/apps";
    vec![
        step(
            "Log in to Telegram's website",
            "Enter your phone number with the country code and press Next. Telegram sends a code as a message to the Telegram app you use now. Type it on the website.",
            "The code does not come by SMS. It is made of letters and numbers.",
            "Open my.telegram.org",
            "https://my.telegram.org",
            &[],
        ),
        step(
            "Create your app",
            "Open API development tools. Fill in the two names below, choose Android or Desktop, and leave the rest empty. Then press Create application.",
            "Already see an api_id? Then you made one before, and this step is done. If the website only says ERROR, turn off your VPN and ad blocker or try another browser.",
            "Open API development tools",
            APPS,
            &[("App title", "My TeleLink", true), ("Short name", "mytelelink", true)],
        ),
        step(
            "Find your two values",
            "The page now shows your app. You need api_id and api_hash from it. Copy them one after the other into the next step.",
            "The hash works like a password. Do not send it to anybody, and do not post pictures of that page.",
            "Open the page again",
            APPS,
            &[("App api_id", "a number, like 12345678", false), ("App api_hash", "32 letters and numbers", false)],
        ),
    ]
}

/// Checks the form of both values. Only Telegram can say whether they are right, and it does so at the login.
#[uniffi::export]
pub fn check_api(id: String, hash: String) -> ApiCheck {
    let bare = |s: String| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let (id, hash) = (bare(id), bare(hash).to_ascii_lowercase());
    let bad = |text: &str| ApiCheck::Bad { text: text.into() };
    let is_hash = |s: &str| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit());
    if id.is_empty() || hash.is_empty() {
        return bad("Fill in both values.");
    }
    if is_hash(&id.to_ascii_lowercase()) && hash.parse::<i32>().is_ok() {
        return bad("The two values are the wrong way round.");
    }
    let Some(id) = id.parse::<i32>().ok().filter(|n| *n > 0) else {
        return bad("The api_id is a number without letters. Copy it again from the page.");
    };
    if !is_hash(&hash) {
        return bad("The api_hash has exactly 32 characters, only 0 to 9 and a to f. Copy it again from the page.");
    }
    if NOT_YOURS.contains(&id) {
        return bad("This api_id belongs to another app, and Telegram blocks borrowed ones. Create your own.");
    }
    ApiCheck::Good { key: ApiKey { id, hash } }
}

/// Keeps the details encrypted next to the chat database. `key` is the database's password.
#[uniffi::export]
pub fn keep_api(folder: String, key: String, api: ApiKey) -> bool {
    serde_json::to_vec(&api).is_ok_and(|plain| vault::write(&folder, FILE, &key, &plain).is_ok())
}

#[uniffi::export]
pub fn kept_api(folder: String, key: String) -> Option<ApiKey> {
    serde_json::from_slice(&vault::read(&folder, FILE, &key)?).ok()
}

#[uniffi::export]
pub fn forget_api(folder: String) {
    let _ = std::fs::remove_file(vault::path(&folder, FILE));
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine as _, prelude::BASE64_STANDARD};

    const HASH: &str = "0123456789abcdef0123456789abcdef";

    fn check(id: &str, hash: &str) -> Result<ApiKey, String> {
        match check_api(id.into(), hash.into()) {
            ApiCheck::Good { key } => Ok(key),
            ApiCheck::Bad { text } => Err(text),
        }
    }

    #[test]
    fn copied_values_pass() {
        let want = ApiKey { id: 12_345_678, hash: HASH.into() };
        assert_eq!(check("12345678", HASH), Ok(want.clone()));
        assert_eq!(check(" 12345678\n", &format!(" {} ", HASH.to_uppercase())), Ok(want));
    }

    #[test]
    fn mistakes_are_explained() {
        assert!(check("", HASH).unwrap_err().contains("both"));
        assert!(check("12345678", " ").unwrap_err().contains("both"));
        assert!(check(HASH, "12345678").unwrap_err().contains("wrong way round"));
        for id in ["0", "-5", "12a", "99999999999"] {
            assert!(check(id, HASH).unwrap_err().contains("api_id"), "{id}");
        }
        for hash in ["abc", &HASH[1..], &format!("{HASH}0"), &HASH.replace('a', "g")] {
            assert!(check("12345678", hash).unwrap_err().contains("32"), "{hash}");
        }
        assert!(check("94575", HASH).unwrap_err().contains("another app"));
    }

    #[test]
    fn kept_locked_and_forgotten() {
        let dir = std::env::temp_dir().join(format!("telelink-api-{}", std::process::id()));
        let folder = dir.to_string_lossy().into_owned();
        let key = |n: u8| BASE64_STANDARD.encode([n; 32]);
        let api = ApiKey { id: 12_345_678, hash: HASH.into() };
        assert_eq!(kept_api(folder.clone(), key(1)), None);
        assert!(!keep_api(folder.clone(), String::new(), api.clone()), "never without a key");
        assert!(keep_api(folder.clone(), key(1), api.clone()));
        let raw = std::fs::read(dir.join(FILE)).unwrap();
        assert!(!raw.windows(8).any(|w| w == &HASH.as_bytes()[..8] || w == b"12345678"));
        assert_eq!(kept_api(folder.clone(), key(1)), Some(api.clone()));
        assert_eq!(kept_api(folder.clone(), key(2)), None);
        assert!(!format!("{api:?}").contains(HASH));
        forget_api(folder.clone());
        assert_eq!(kept_api(folder, key(1)), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_link_of_the_guide_may_open() {
        for s in api_steps() {
            assert_eq!(crate::safe_link(s.url.clone()), Some(s.url));
        }
    }
}
