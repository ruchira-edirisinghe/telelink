//! The settings as a file, to have the same ones on another device.

use super::{Engine, Inner, int, lock, text};
use crate::settings::{self, Prefs};
use crate::model::Change;
use crate::{look, vault};
use serde_json::{Map, Value, json};

const KIND: &str = "TeleLink settings";
/// Far more than the settings need.
const LARGEST: usize = 256 * 1024;
const REPLIES: usize = 100;
/// A theme that came with a file, and that Telegram has not told this device about yet.
pub(super) const WANTED: &str = "theme-wanted";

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
    Ok(match unknown {
        0 => "TeleLink now has the settings from the file".into(),
        1 => "TeleLink now has the settings from the file, except one it does not know".into(),
        n => format!("TeleLink now has the settings from the file, except {n} it does not know"),
    })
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
        format!("{:#}\n", json!({"kind": KIND, "from": crate::updates::MINE, "settings": all}))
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
