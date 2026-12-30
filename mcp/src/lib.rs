//! Lets AI assistants use the user's Telegram account through the running app, over the Model Context
//! Protocol, and only as far as the user's rules allow. Nothing here runs unless the user switches it on.

/// What people call the computer TeleLink runs on.
#[cfg(target_os = "macos")]
macro_rules! pc {
    () => {
        "Mac"
    };
}
#[cfg(target_os = "android")]
macro_rules! pc {
    () => {
        "phone"
    };
}
#[cfg(not(any(target_os = "macos", target_os = "android")))]
macro_rules! pc {
    () => {
        "PC"
    };
}

mod away;
mod config;
mod files;
mod inside;
mod link;
#[cfg(feature = "phone")]
mod mind;
mod own;
mod pages;
#[cfg(feature = "phone")]
mod phone;
mod sample;
mod service;
mod text;
#[cfg(test)]
mod tests;
mod tools;
mod wire;

pub use inside::Inside;
pub use link::{Host, events, proxy};
pub use pages::{Act, Around};
pub use sample::Sample;
#[cfg(feature = "phone")]
pub use phone::{Account, Changed, Helper, HelperNews, HelperNote};
pub use service::{Note, Real, RingView, Service, Setup, Telegram, WaitView, topic_on_screen};
pub use wire::{Wire, WireReply};

#[cfg(feature = "phone")]
uniffi::setup_scaffolding!();
// One library for the phone app holds both.
#[cfg(feature = "phone")]
telelink_core::uniffi_reexport_scaffolding!();
