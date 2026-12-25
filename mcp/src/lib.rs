//! Lets AI assistants use the user's Telegram account through the running app, over the Model Context
//! Protocol, and only as far as the user's rules allow. Nothing here runs unless the user switches it on.

/// What people call the computer TeleLink runs on.
#[cfg(target_os = "macos")]
macro_rules! pc {
    () => {
        "Mac"
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! pc {
    () => {
        "PC"
    };
}

mod away;
mod config;
mod files;
mod link;
mod pages;
mod sample;
mod service;
mod text;
#[cfg(test)]
mod tests;
mod tools;

pub use link::{Host, events, proxy};
pub use pages::{Act, Around};
pub use sample::Sample;
pub use service::{Note, Real, RingView, Service, Setup, Telegram, WaitView};
