//! Stands in where there is no call engine, so that everything else works.

use super::{Heard, Order};
use futures::channel::mpsc::UnboundedSender;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use telelink_core::CallProtocol;
use tokio::sync::mpsc;

#[cfg(windows)]
const WHY: &str = "calls need the 64-bit version of TeleLink for Intel and AMD";
#[cfg(not(windows))]
const WHY: &str = "calls need a Mac with an Apple chip";

pub fn protocol() -> Result<CallProtocol, String> {
    Err(WHY.into())
}

pub async fn run(call: i64, _: mpsc::UnboundedReceiver<Order>, _: [Arc<AtomicBool>; 2], tell: UnboundedSender<(i32, Heard)>) {
    let _ = tell.unbounded_send((call as i32, Heard::Failed(WHY.into())));
}
