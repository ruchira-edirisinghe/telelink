//! Shared core of the phone and desktop apps: chat state, the link to TDLib and the reconnect logic.
//! The interface is small on purpose: call a method, wait for `Listener::changed`, read a fresh snapshot.

mod apikey;
mod art;
mod demo;
mod engine;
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
mod vault;

pub use art::{ArtPart, art_parts};
pub use apikey::{ApiCheck, ApiKey, ApiStep, ApiValue, api_steps, check_api, forget_api, keep_api, kept_api};
pub use engine::{Answer, Config, Engine, Found, Listener, Pixels};
pub use model::*;
pub use report::{ReportOption, ReportStep, report_request, report_step};
pub use safety::{paper, safe_link};
pub use settings::{Field, Page, Pick, Row, RowKind, Section};
pub use tdjson::Transport;
pub use wallpaper::{HEIGHT as WALLPAPER_HEIGHT, WIDTH as WALLPAPER_WIDTH, Wallpaper, wallpaper_pixels};

uniffi::setup_scaffolding!();
