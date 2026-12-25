//! Sound and picture of a one-to-one call. TDLib rings the other side and agrees on the keys;
//! NTgCalls does the rest on its own thread.

use futures::channel::mpsc::UnboundedSender;
use image::RgbaImage;
use ntgcalls::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use telelink_core::{CallProtocol, CallServer};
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

pub fn protocol() -> std::result::Result<CallProtocol, String> {
    let p = NTgCalls::get_protocol().map_err(|e| e.to_string())?;
    Ok(CallProtocol { min_layer: p.min_layer, max_layer: p.max_layer, p2p: p.udp_p2p, reflector: p.udp_reflector, versions: p.library_versions })
}

impl Line {
    pub fn open(call: i32, tell: UnboundedSender<(i32, Heard)>) -> Self {
        let (to, orders) = mpsc::unbounded_channel();
        let busy = [Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false))];
        let flags = busy.clone();
        std::thread::spawn(move || match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt.block_on(run(call as i64, orders, flags, tell)),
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

async fn run(chat: i64, mut orders: mpsc::UnboundedReceiver<Order>, busy: [Arc<AtomicBool>; 2], tell: UnboundedSender<(i32, Heard)>) {
    let call = chat as i32;
    let say = move |h: Heard| drop(tell.unbounded_send((call, h)));
    let mut n = NTgCalls::new();
    n.on_signaling_data({
        let say = say.clone();
        move |_, data| say(Heard::Signal(data))
    });
    n.on_connection_change({
        let say = say.clone();
        move |_, info| match info.state {
            ConnectionState::Connecting => say(Heard::Connecting),
            ConnectionState::Connected => say(Heard::Connected),
            ConnectionState::Failed | ConnectionState::Timeout => say(Heard::Lost),
            ConnectionState::Closed => {}
        }
    });
    n.on_remote_source_change({
        let say = say.clone();
        move |_, s| {
            if s.device == StreamDevice::Camera && s.state != StreamStatus::Active {
                say(Heard::Dark);
            }
        }
    });
    n.on_frames({
        let say = say.clone();
        move |_, mode, device, frames| {
            let mine = mode == StreamMode::Capture;
            if device != StreamDevice::Camera || busy[mine as usize].swap(true, Ordering::Relaxed) {
                return;
            }
            match frames.last().and_then(|f| upright(&f.data, f.frame_data.width as usize, f.frame_data.height as usize, f.frame_data.rotation)) {
                Some(picture) => say(Heard::Picture { mine, picture }),
                None => busy[mine as usize].store(false, Ordering::Relaxed),
            }
        }
    });
    // The other side may already be talking while this one is still setting up.
    let mut early: Vec<Vec<u8>> = Vec::new();
    let (mut linked, mut quiet) = (false, false);
    while let Some(order) = orders.recv().await {
        let done = match order {
            Order::Connect(r) => {
                let done = connect(&n, chat, &r, quiet).await;
                if done.is_ok() {
                    linked = true;
                    for data in early.drain(..) {
                        let _ = n.send_signaling_data(chat, &data).await;
                    }
                }
                done
            }
            Order::Signal(data) if linked => n.send_signaling_data(chat, &data).await.map_err(|e| e.to_string()),
            Order::Signal(data) => {
                early.push(data);
                Ok(())
            }
            Order::Mute(on) => {
                quiet = on;
                if linked { if on { n.mute(chat).await } else { n.unmute(chat).await }.map(|_| ()).map_err(|e| e.to_string()) } else { Ok(()) }
            }
            Order::Camera(on) if linked => capture(&n, chat, on).await,
            Order::Camera(_) => Ok(()),
        };
        if let Err(e) = done {
            say(Heard::Failed(e));
        }
    }
    let _ = n.stop(chat).await;
}

fn sound(input: &DeviceInfo) -> Option<AudioDescription> {
    Some(AudioDescription {
        media_source: MediaSource::Device,
        sample_rate: 48000,
        channel_count: 2,
        input: input.metadata.clone(),
        keep_open: false,
        bitrate: None,
        format: None,
        max_delay_ms: None,
    })
}

fn film(media_source: MediaSource, input: String) -> Option<VideoDescription> {
    Some(VideoDescription {
        media_source,
        width: 1280,
        height: 720,
        fps: 30,
        input,
        keep_open: false,
        format: None,
        decoder: None,
        encoder: None,
        hdr: None,
        adaptive_fps: None,
    })
}

async fn capture(n: &NTgCalls, chat: i64, camera: bool) -> std::result::Result<(), String> {
    let all = NTgCalls::get_media_devices().map_err(|e| e.to_string())?;
    let mic = all.microphone.first().ok_or("no microphone was found")?;
    let camera = if camera { Some(all.camera.first().ok_or("no camera was found")?) } else { None };
    let what = MediaDescription {
        microphone: sound(mic),
        speaker: None,
        camera: camera.and_then(|c| film(MediaSource::Device, c.metadata.clone())),
        screen: None,
    };
    n.set_stream_sources(chat, StreamMode::Capture, &what).await.map_err(|e| e.to_string())
}

async fn connect(n: &NTgCalls, chat: i64, r: &Ready, quiet: bool) -> std::result::Result<(), String> {
    let bad = |e: Error| e.to_string();
    n.create_p2p_call(chat).await.map_err(bad)?;
    if let Err(e) = capture(n, chat, r.camera).await {
        // Without a camera it is still a good voice call.
        if !r.camera {
            return Err(e);
        }
        capture(n, chat, false).await?;
    }
    let all = NTgCalls::get_media_devices().map_err(bad)?;
    let out = all.speaker.first().ok_or("no loudspeaker was found")?;
    // What the other side says arrives as their microphone and is played on this speaker.
    let play = MediaDescription { microphone: sound(out), speaker: None, camera: film(MediaSource::External, String::new()), screen: None };
    n.set_stream_sources(chat, StreamMode::Playback, &play).await.map_err(bad)?;
    n.skip_exchange(chat, &r.key, r.outgoing).await.map_err(bad)?;
    let servers: Vec<RTCServer> = r
        .servers
        .iter()
        .map(|s| RTCServer {
            id: s.id as u64,
            ipv4: s.ipv4.clone(),
            ipv6: s.ipv6.clone(),
            port: s.port as u16,
            username: s.username.clone(),
            password: s.password.clone(),
            turn: s.turn,
            stun: s.stun,
            tcp: s.tcp,
            peer_tag: s.peer_tag.clone(),
        })
        .collect();
    n.connect_p2p(chat, &servers, &r.versions, r.p2p, Some(&r.parameters)).await.map_err(bad)?;
    if quiet {
        n.mute(chat).await.map_err(bad)?;
    }
    Ok(())
}

/// Planes Y, U and V to a picture, turned the right way up.
fn upright(d: &[u8], w: usize, h: usize, turn: VideoRotation) -> Option<RgbaImage> {
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    if w == 0 || h == 0 || d.len() < w * h + 2 * cw * ch {
        return None;
    }
    let (us, vs) = (w * h, w * h + cw * ch);
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            // The usual video-range constants in 1/1024 steps.
            let c = y / 2 * cw + x / 2;
            let l = 1192 * (d[y * w + x] as i32 - 16).max(0);
            let (u, v) = (d[us + c] as i32 - 128, d[vs + c] as i32 - 128);
            out.extend([l + 1634 * v, l - 833 * v - 400 * u, l + 2066 * u].map(|v| (v >> 10).clamp(0, 255) as u8));
            out.push(255);
        }
    }
    let p = RgbaImage::from_raw(w as u32, h as u32, out)?;
    Some(match turn {
        VideoRotation::VideoRotation0 => p,
        VideoRotation::VideoRotation90 => image::imageops::rotate90(&p),
        VideoRotation::VideoRotation180 => image::imageops::rotate180(&p),
        VideoRotation::VideoRotation270 => image::imageops::rotate270(&p),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_turning() {
        // Left column white, right column black, no colour.
        let d = [235, 16, 235, 16, 128, 128];
        let p = upright(&d, 2, 2, VideoRotation::VideoRotation0).unwrap();
        assert!(p.get_pixel(0, 0).0[0] > 250 && p.get_pixel(1, 0).0[0] < 5);
        let p = upright(&d, 2, 2, VideoRotation::VideoRotation90).unwrap();
        assert!(p.get_pixel(0, 0).0[0] > 250 && p.get_pixel(1, 0).0[0] > 250 && p.get_pixel(0, 1).0[0] < 5);
        assert!(upright(&d, 4, 4, VideoRotation::VideoRotation0).is_none());
        // Red has little blue and much V.
        let red = upright(&[81, 90, 240], 1, 1, VideoRotation::VideoRotation0).unwrap().get_pixel(0, 0).0;
        assert!(red[0] > 240 && red[1] < 15 && red[2] < 15, "{red:?}");
    }

    #[test]
    fn engine_speaks_a_protocol() {
        assert!(!protocol().unwrap().versions.is_empty());
    }

    #[test]
    fn a_line_that_never_connects_ends_quietly() {
        let (tell, mut heard) = futures::channel::mpsc::unbounded();
        let line = Line::open(5, tell);
        line.signal(vec![1, 2, 3]);
        line.mute(true);
        line.camera(true);
        drop(line);
        // The channel closes when the thread is done, and nothing went wrong before that.
        let all: Vec<_> = futures::executor::block_on(async {
            use futures::StreamExt;
            let mut all = vec![];
            while let Some(h) = heard.next().await { all.push(h) }
            all
        });
        assert!(!all.iter().any(|(_, h)| matches!(h, Heard::Failed(_))));
    }
}
