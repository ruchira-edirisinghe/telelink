//! How the assistant in the app reaches the internet. The apps bring their own way, so there is no web library here.

use std::collections::HashMap;

#[derive(Clone, Debug)]
#[cfg_attr(feature = "phone", derive(uniffi::Record))]
pub struct WireReply {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

/// Sends a request with the system's own network code. Nothing if no answer came.
#[cfg_attr(feature = "phone", uniffi::export(with_foreign))]
pub trait Wire: Send + Sync {
    fn post(&self, url: String, headers: HashMap<String, String>, body: Vec<u8>) -> Option<WireReply>;
}
