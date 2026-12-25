//! Sound and picture of a one-to-one call. TDLib rings the other side and agrees on the keys;
//! NTgCalls does the rest on its own thread. There is no NTgCalls for Macs with an Intel processor.

#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
mod engine;
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
#[path = "line/none.rs"]
mod engine;

pub use engine::protocol;
use futures::channel::mpsc::UnboundedSender;
use image::RgbaImage;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use telelink_core::CallServer;
use tokio::sync::mpsc;

pub struct Ready {
    pub outgoing: bool,
    pub camera: bool,
    pub servers: Vec<CallServer>,
    pub key: Vec<u8>,
    pub versions: Vec<String>,
    pub p2p: bool,
    pub parameters: String,
}

#[cfg_attr(all(target_os = "macos", target_arch = "x86_64"), allow(dead_code))]
enum Order {
    Connect(Ready),
    Signal(Vec<u8>),
    Mute(bool),
    Camera(bool),
}

pub enum Heard {
    Signal(Vec<u8>),
    Connecting,
    Connected,
    Lost,
    Failed(String),
    /// A picture from the other side, or from this camera.
    Picture { mine: bool, picture: RgbaImage },
    /// The other side's camera went off.
    Dark,
}

/// The connection ends when this is dropped.
pub struct Line {
    to: mpsc::UnboundedSender<Order>,
    /// Pictures still on their way to the screen; more are skipped until those are drawn.
    pub busy: [Arc<AtomicBool>; 2],
}

impl Line {
    pub fn open(call: i32, tell: UnboundedSender<(i32, Heard)>) -> Self {
        let (to, orders) = mpsc::unbounded_channel();
        let busy = [Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false))];
        let flags = busy.clone();
        std::thread::spawn(move || match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt.block_on(engine::run(call as i64, orders, flags, tell)),
            Err(e) => drop(tell.unbounded_send((call, Heard::Failed(e.to_string())))),
        });
        Self { to, busy }
    }

    pub fn connect(&self, r: Ready) {
        let _ = self.to.send(Order::Connect(r));
    }
    pub fn signal(&self, data: Vec<u8>) {
        let _ = self.to.send(Order::Signal(data));
    }
    pub fn mute(&self, on: bool) {
        let _ = self.to.send(Order::Mute(on));
    }
    pub fn camera(&self, on: bool) {
        let _ = self.to.send(Order::Camera(on));
    }
}
