//! Shared core of the phone and desktop apps: chat state, the link to TDLib and the reconnect logic.
//! The interface is small on purpose: call a method, wait for `Listener::changed`, read a fresh snapshot.

mod apikey;
mod art;
mod demo;
mod drawing;
mod emoji;
mod film;
mod engine;
mod look;
mod manage;
mod model;
mod outgoing;
mod parse;
mod report;
mod safety;
mod settings;
mod spam;
pub mod supervisor;
mod wallpaper;
mod tdjson;
mod updates;
mod vault;

pub use art::{ArtPart, art_parts};
pub use apikey::{ApiCheck, ApiKey, ApiStep, ApiValue, api_steps, check_api, forget_api, keep_api, kept_api};
pub use engine::carry::{Carried, use_settings_file_first};
pub use engine::{Answer, Config, Engine, Found, Listener, Pixels, Setup, UpdateTap, veiled};
pub use emoji::{Emoji, EmojiGroup, EmojiSpot, emoji_groups, emoji_in, find_emoji};
pub use film::{Film, film};
pub use look::{Colors, Official, Theme, contrast, plain_theme};
pub use model::*;
pub use outgoing::quote;
pub use report::{ReportOption, ReportStep, report_request, report_step};
pub use safety::{paper, safe_link};
pub use settings::{Field, Page, Pick, Row, RowKind, Section, SettingHit, Slice};
pub use tdjson::{Transport, close_all};
pub use updates::{Note, Update, UpdateStep, my_version, news, update_fits, update_source};
pub use wallpaper::{HEIGHT as WALLPAPER_HEIGHT, WIDTH as WALLPAPER_WIDTH, Wallpaper, wallpaper_pixels};

/// Keeps something small encrypted next to the chat database. `key` is the database's password.
pub fn keep_locked(folder: &str, name: &str, key: &str, plain: &[u8]) -> bool {
    vault::write(folder, name, key, plain).is_ok()
}

pub fn kept_locked(folder: &str, name: &str, key: &str) -> Option<Vec<u8>> {
    vault::read(folder, name, key)
}

uniffi::setup_scaffolding!();
