//! The settings as a file, to have the same ones on another device.

use super::{Engine, Inner, int, lock, text};
use crate::settings::{self, Prefs};
use crate::model::Change;
use crate::{look, vault};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng, Payload, rand_core::RngCore};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde_json::{Map, Value, json};

const KIND: &str = "TeleLink settings";
/// Far more than the settings need.
const LARGEST: usize = 256 * 1024;
const REPLIES: usize = 100;
/// A theme that came with a file, and that Telegram has not told this device about yet.
pub(super) const WANTED: &str = "theme-wanted";

/// The AI assistants from a file, locked until the user enters the password of the file.
pub(crate) const WAITING: &str = "carried-ai";
/// Checked together with what is locked.
const HEAD: &[u8] = b"TeleLink assistants 1";
/// How often the password is stirred, so that guessing it takes long. Builds for tests would wait for minutes.
const ROUNDS: u32 = if cfg!(debug_assertions) { 2_000 } else { 600_000 };
const SHORTEST: usize = 12;

/// Whether a password takes long to guess: the file may get into the hands of others.
fn strong(password: &str) -> bool {
    let mut kinds: Vec<char> = password.chars().collect();
    let long = kinds.len() >= SHORTEST;
    kinds.sort_unstable();
    kinds.dedup();
    long && kinds.len() > 4 && !password.chars().all(|c| c.is_ascii_digit())
}

fn cipher(password: &str, salt: &[u8], rounds: u32) -> XChaCha20Poly1305 {
    let mut key = [0; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), salt, rounds, &mut key);
    XChaCha20Poly1305::new(&key.into())
}

fn lock_up(password: &str, plain: &str) -> Option<String> {
    let mut salt = [0; 16];
    OsRng.fill_bytes(&mut salt);
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let body = cipher(password, &salt, ROUNDS).encrypt(&nonce, Payload { msg: plain.as_bytes(), aad: HEAD }).ok()?;
    Some(format!("{ROUNDS}.{}", BASE64_STANDARD.encode([&salt[..], nonce.as_slice(), &body].concat())))
}

fn open_up(password: &str, locked: &str) -> Option<String> {
    let (rounds, all) = locked.split_once('.')?;
    // A number from a stranger must not keep the app busy for hours.
    let rounds = rounds.parse().ok().filter(|r| (1..=5_000_000).contains(r))?;
    let all = BASE64_STANDARD.decode(all).ok()?;
    let (salt, rest) = all.split_at_checked(16)?;
    let (nonce, body) = rest.split_at_checked(24)?;
    String::from_utf8(cipher(password, salt, rounds).decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad: HEAD }).ok()?).ok()
}

/// Reads the settings from such a file into `prefs`, and says what came of it. The file may come from anybody, so only
/// values that can also be chosen in the settings count.
fn take(prefs: &mut Prefs, file: &str) -> Result<String, String> {
    let file: Value = if file.len() > LARGEST { Value::Null } else { serde_json::from_str(file.trim_start_matches('\u{feff}')).unwrap_or_default() };
    let Some(all) = file["settings"].as_object().filter(|_| file["kind"] == KIND) else {
        return Err("This is not a settings file of TeleLink. Nothing was changed.".into());
    };
    let allowed = settings::carried();
    let mut unknown = 0;
    for (name, value) in all {
        let value = value.as_str().unwrap_or_default();
        match name.as_str() {
            "theme" if look::themes(true, &[]).iter().any(|t| t.id == value) => {
                prefs.insert(name.clone(), value.into());
                prefs.insert(WANTED.into(), String::new());
            }
            "theme" if value.starts_with("sent:") && value.len() < 100 => drop(prefs.insert(WANTED.into(), value.into())),
            "wallpaper" if value == "theme" => drop(prefs.insert(name.clone(), value.into())),
            "quick" => {}
            _ if allowed.get(name).is_some_and(|a| a.iter().any(|v| v == value)) => drop(prefs.insert(name.clone(), value.into())),
            _ => unknown += 1,
        }
    }
    // What is here already stays.
    let mut quick = settings::quick(prefs);
    for reply in all.get("quick").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if quick.len() < REPLIES && !reply.trim().is_empty() && reply.chars().count() <= 4096 && !quick.iter().any(|q| q == reply) {
            quick.push(reply.into());
        }
    }
    prefs.insert("quick".into(), serde_json::to_string(&quick).unwrap_or_default());
    let mut said = match unknown {
        0 => "TeleLink now has the settings from the file".into(),
        1 => "TeleLink now has the settings from the file, except one it does not know".into(),
        n => format!("TeleLink now has the settings from the file, except {n} it does not know"),
    };
    if let Some(locked) = file["assistants"].as_str().filter(|l| !l.is_empty()) {
        prefs.insert(WAITING.into(), locked.into());
        said += ". For the AI assistants in it, enter its password in Settings, Settings file";
    }
    Ok(said)
}

/// What came of a settings file: whether it was one, and the sentence for the user.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Carried {
    pub good: bool,
    pub said: String,
}

impl From<Result<String, String>> for Carried {
    fn from(r: Result<String, String>) -> Self {
        let good = r.is_ok();
        Self { good, said: r.unwrap_or_else(|e| e) }
    }
}

/// The same before the first start, when nothing runs yet. `folder` and `key` are those of the chat database.
#[uniffi::export]
pub fn use_settings_file_first(folder: String, key: String, text: String) -> Carried {
    let mut prefs = vault::load(&folder, &key);
    take(&mut prefs, &text).and_then(|said| vault::save(&folder, &key, &prefs).map(|()| said).map_err(|e| format!("The settings could not be saved: {e}"))).into()
}

#[uniffi::export]
impl Engine {
    /// How TeleLink looks and behaves here. No chats, names, keys or passwords, and nothing that protects this device.
    pub fn settings_file(&self) -> String {
        self.file(None)
    }

    /// The same with `assistants`, what the AI assistants have to know, locked with a password the user makes up.
    /// Says the text of the file if the password will do, and otherwise what is wrong with it.
    pub fn settings_file_with(&self, assistants: String, password: String, again: String) -> Carried {
        let (password, again) = (password.trim(), again.trim());
        if !strong(password) {
            return Carried { good: false, said: format!("Use at least {SHORTEST} letters and numbers, not only numbers. A few words are easy to remember.") };
        }
        if password != again {
            return Carried { good: false, said: "The two passwords are not the same.".into() };
        }
        let Some(file) = lock_up(password, &assistants).map(|locked| self.file(Some(locked))) else {
            return Carried { good: false, said: "The file could not be locked.".into() };
        };
        if file.len() > LARGEST {
            return Carried { good: false, said: "The names and guides of your assistants are too long for this file. Shorten the guides, or take the rules over with their own file in Settings, AI assistants.".into() };
        }
        Carried { good: true, said: file }
    }

    /// Whether AI assistants from a file wait for its password.
    pub fn assistants_wait(&self) -> bool {
        lock(&self.inner.prefs).get(WAITING).is_some_and(|w| !w.is_empty())
    }

    /// The AI assistants that wait, or nothing if the password is wrong. They wait until `forget_assistants`.
    pub fn open_assistants(&self, password: String) -> Option<String> {
        let locked = lock(&self.inner.prefs).get(WAITING).cloned()?;
        open_up(password.trim(), &locked)
    }

    pub fn forget_assistants(&self) {
        self.set_pref(WAITING.into(), String::new());
    }

    /// Takes the settings from such a file.
    pub fn use_settings_file(&self, text: String) -> Carried {
        let mut prefs = lock(&self.inner.prefs).clone();
        let done = take(&mut prefs, &text);
        if done.is_ok() {
            // Telegram has to know this one too.
            let markdown = settings::pref(&prefs, "markdown");
            self.inner.keep_prefs(prefs);
            self.inner.wanted_theme();
            self.set_pref("markdown".into(), markdown);
        }
        done.into()
    }
}

impl Engine {
    fn file(&self, assistants: Option<String>) -> String {
        let prefs = lock(&self.inner.prefs).clone();
        let mut all = Map::new();
        for (name, allowed) in settings::carried() {
            let value = settings::pref(&prefs, &name);
            if allowed.contains(&value) {
                all.insert(name, value.into());
            }
        }
        all.insert("theme".into(), prefs.get(WANTED).filter(|w| !w.is_empty()).cloned().unwrap_or_else(|| settings::pref(&prefs, "theme")).into());
        // A picture of one's own is only on this device.
        if settings::pref(&prefs, "wallpaper") == "theme" {
            all.insert("wallpaper".into(), "theme".into());
        }
        all.insert("quick".into(), settings::quick(&prefs).into());
        let mut file = json!({"kind": KIND, "from": crate::updates::MINE, "settings": all});
        if let Some(a) = assistants {
            file["assistants"] = a.into();
        }
        format!("{file:#}\n")
    }
}

impl Inner {
    /// Takes the theme a settings file asked for, once Telegram has sent it.
    pub(super) fn wanted_theme(&self) {
        let Some(id) = lock(&self.prefs).get(WANTED).filter(|w| !w.is_empty()).cloned() else { return };
        let Some(sent) = lock(&self.state).themes.iter().find(|v| id.strip_prefix("sent:") == Some(&text(&v["name"]))).cloned() else { return };
        self.keep_prefs(Prefs::from([("theme".into(), id), ("theme-sent".into(), sent.to_string()), (WANTED.into(), String::new())]));
        for look in ["light_settings", "dark_settings"] {
            let file = int(&sent[look]["background"]["document"]["document"]["id"]);
            if file != 0 {
                self.download(file, 8);
            }
        }
        self.emit(Change::Settings);
    }
}
