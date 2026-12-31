//! The settings as a file, to have the same ones on another device.

use super::{Engine, lock};
use crate::settings::{self, Prefs};
use serde_json::{Map, Value, json};

const KIND: &str = "TeleLink settings";
/// Far more than the settings need.
const LARGEST: usize = 256 * 1024;
const REPLIES: usize = 100;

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
        all.insert("theme".into(), settings::pref(&prefs, "theme").into());
        // A picture of one's own is only on this device.
        if settings::pref(&prefs, "wallpaper") == "theme" {
            all.insert("wallpaper".into(), "theme".into());
        }
        all.insert("quick".into(), settings::quick(&prefs).into());
        format!("{:#}\n", json!({"kind": KIND, "from": crate::updates::MINE, "settings": all}))
    }

    /// Takes the settings from such a file, and says what came of it. The file may come from anybody, so only values
    /// that can also be chosen in the settings count.
    pub fn use_settings_file(&self, text: String) -> String {
        let file: Value = if text.len() > LARGEST { Value::Null } else { serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default() };
        let Some(all) = file["settings"].as_object().filter(|_| file["kind"] == KIND) else {
            return "This is not a settings file of TeleLink. Nothing was changed.".into();
        };
        let now = lock(&self.inner.prefs).clone();
        let mut new = Prefs::new();
        let mut unknown = 0;
        let allowed = settings::carried();
        for (name, value) in all {
            let value = value.as_str().unwrap_or_default();
            match name.as_str() {
                "theme" if value == settings::pref(&now, "theme") => {}
                // A theme brings its background, and sometimes light or dark, so it goes first.
                "theme" if self.themes(true).iter().any(|t| t.id == value) => {
                    self.set_theme(value.into());
                    // This device's own picture stays unless the file has something else.
                    new.entry("wallpaper".into()).or_insert_with(|| settings::pref(&now, "wallpaper"));
                }
                "wallpaper" if value == "theme" => drop(new.insert(name.clone(), value.into())),
                "quick" => {}
                _ if allowed.get(name).is_some_and(|a| a.iter().any(|v| v == value)) => drop(new.insert(name.clone(), value.into())),
                _ => unknown += 1,
            }
        }
        // What is here already stays.
        let mut quick = settings::quick(&now);
        for reply in all.get("quick").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if quick.len() < REPLIES && !reply.trim().is_empty() && reply.chars().count() <= 4096 && !quick.iter().any(|q| q == reply) {
                quick.push(reply.into());
            }
        }
        new.insert("quick".into(), serde_json::to_string(&quick).unwrap_or_default());
        // Telegram has to know this one too.
        let markdown = new.remove("markdown");
        self.inner.keep_prefs(new);
        self.set_pref("markdown".into(), markdown.unwrap_or_else(|| settings::pref(&now, "markdown")));
        match unknown {
            0 => "TeleLink now has the settings from the file".into(),
            1 => "TeleLink now has the settings from the file, except one it does not know".into(),
            n => format!("TeleLink now has the settings from the file, except {n} it does not know"),
        }
    }
}
