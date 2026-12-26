//! Turns Telegram's moving stickers and emoji into pictures: ".tgs" (drawn from curves) and ".webm" (video with
//! see-through parts). Both come from strangers, so everything here has a limit and nothing here can bring the app down.

use rusty_vp9::Vp9Decoder;
use std::io::Read;
use std::time::{Duration, Instant};

/// All pictures of a short film, ready to be shown one after the other.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Film {
    pub width: u32,
    pub height: u32,
    /// How long each picture stays, in thousandths of a second.
    pub delay: u32,
    /// Red, green, blue and alpha, one byte each.
    pub frames: Vec<Vec<u8>>,
}

const MOST_JSON: u64 = 12 << 20;
const MOST_FILE: u64 = 4 << 20;
const MOST_FRAMES: usize = 200;
const MOST_BYTES: usize = 64 << 20;
const PATIENCE: Duration = Duration::from_secs(8);

/// Reads a sticker file. `edge` is the longer side of the pictures, `rate` the most of them in a second. With
/// `mixed` the colours are already multiplied with their alpha, as Android wants them. `tone` is a skin tone, 0 for none.
#[uniffi::export]
pub fn film(path: String, edge: u32, rate: u32, mixed: bool, tone: u8) -> Option<Film> {
    let edge = edge.clamp(16, 640);
    let rate = rate.clamp(1, 60) as f32;
    // A strange file may trip a library. That is no reason to stop anything but this one sticker.
    let video = path.ends_with(".webm");
    let mut film = std::panic::catch_unwind(|| {
        let file = std::fs::File::open(&path).ok()?;
        if file.metadata().ok()?.len() > MOST_FILE {
            return None;
        }
        if video { webm(file, edge, rate) } else { tgs(file, edge, rate, tone) }
    })
    .ok()??;
    // Curves are drawn with mixed colours, a video has them pure.
    if mixed == video {
        for p in film.frames.iter_mut().flat_map(|f| f.chunks_exact_mut(4)).filter(|p| p[3] != 255) {
            let a = u32::from(p[3]);
            p[..3].iter_mut().for_each(|c| *c = if mixed { (u32::from(*c) * a + 127) / 255 } else { (u32::from(*c) * 255).checked_div(a).unwrap_or(0).min(255) } as u8);
        }
    }
    (!film.frames.is_empty()).then_some(film)
}

/// The yellow of a hand or face, darkest part first, and what takes its place for each skin tone.
const YELLOW: [u32; 4] = [0xf77e41, 0xffb139, 0xffd140, 0xffdf79];
const TONES: [[u32; 4]; 5] = [
    [0xcb7b55, 0xf6b689, 0xffcda7, 0xffdfc5], [0xa45a38, 0xdf986b, 0xedb183, 0xf4c3a0], [0x703a17, 0xab673d, 0xc37f4e, 0xd89667],
    [0x4a2409, 0x7d3e0e, 0x965529, 0xa96337], [0x200f0a, 0x412924, 0x593d37, 0x63453f],
];

/// Telegram keeps one drawing for all skin tones, and its colours are changed in every app.
fn recolour(v: &mut serde_json::Value, to: &[u32; 4]) {
    use serde_json::Value;
    let part = |c: u32, i: usize| f64::from(c >> (16 - 8 * i) & 0xff) / 255.;
    match v {
        Value::Array(a) if (3..=4).contains(&a.len()) && a.iter().all(|n| n.as_f64().is_some_and(|n| (0. ..=1.).contains(&n))) => {
            let same = |c: &u32| (0..3).all(|i| (a[i].as_f64().unwrap_or(-1.) - part(*c, i)).abs() < 0.006);
            if let Some(found) = YELLOW.iter().position(same) {
                (0..3).for_each(|i| a[i] = part(to[found], i).into());
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|v| recolour(v, to)),
        Value::Object(o) => o.values_mut().for_each(|v| recolour(v, to)),
        _ => {}
    }
}

fn tgs(file: std::fs::File, edge: u32, rate: f32, tone: u8) -> Option<Film> {
    let mut json = String::new();
    flate2::read::GzDecoder::new(file).take(MOST_JSON).read_to_string(&mut json).ok()?;
    // Telegram counts the tones from 2, as the lightest one stands for the first two.
    if let Some(to) = TONES.get(usize::from(tone.saturating_sub(2))).filter(|_| tone > 0) {
        let mut v = serde_json::from_str(&json).ok()?;
        recolour(&mut v, to);
        json = v.to_string();
    }
    let animation = rasterlottie::Animation::from_json_str(&json).ok()?;
    let (own_rate, length, side) = (animation.frame_rate, animation.duration_frames(), animation.width.max(animation.height) as f32);
    if !(1. ..=240.).contains(&own_rate) || !(1. ..=2000.).contains(&length) || !(1. ..=4096.).contains(&side) {
        return None;
    }
    let step = (own_rate / rate).max(1.);
    let count = ((length / step) as usize).clamp(1, MOST_FRAMES);
    let mut how = rasterlottie::RenderConfig::default();
    how.scale = edge as f32 / side;
    (how.background.r, how.background.g, how.background.b, how.background.a) = (0, 0, 0, 0);
    let helpers = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4).min(count);
    let started = Instant::now();
    let first = animation.in_point;
    let parts: Vec<Option<Vec<rasterlottie::RasterFrame>>> = std::thread::scope(|s| {
        let all: Vec<_> = (0..helpers)
            .map(|h| {
                let (animation, how) = (&animation, &how);
                s.spawn(move || {
                    let ready = rasterlottie::Renderer::default().prepare(animation).ok()?;
                    (h..count)
                        .step_by(helpers)
                        .map(|i| if started.elapsed() > PATIENCE { None } else { ready.render_frame(first + i as f32 * step, how.clone()).ok() })
                        .collect()
                })
            })
            .collect();
        all.into_iter().map(|t| t.join().ok().flatten()).collect()
    });
    let mut parts: Vec<_> = parts.into_iter().map(|p| p.map(Vec::into_iter)).collect::<Option<_>>()?;
    let mut film = Film { delay: (1000. * step / own_rate) as u32, ..Default::default() };
    for i in 0..count {
        let f = parts[i % helpers].next()?;
        (film.width, film.height) = (f.width, f.height);
        if film.frames.len() * f.pixels.len() > MOST_BYTES {
            break;
        }
        film.frames.push(f.pixels);
    }
    Some(film)
}

/// One picture of a video: when it is shown, its colours, and what of it can be seen through.
struct Packet<'a> {
    at: i64,
    colours: &'a [u8],
    alpha: Option<&'a [u8]>,
}

/// One element of a Matroska file: its name, what is in it, and the rest behind it.
fn element(data: &[u8]) -> Option<(u32, &[u8], &[u8])> {
    let wide = data.first()?.leading_zeros() as usize + 1;
    let name = data.get(..wide).filter(|_| wide <= 4)?.iter().fold(0, |n, b| n << 8 | u32::from(*b));
    let data = &data[wide..];
    let wide = data.first()?.leading_zeros() as usize + 1;
    let bytes = data.get(..wide).filter(|_| wide <= 8)?;
    let size = bytes[1..].iter().fold(u64::from(bytes[0]) & (0xff >> wide), |n, b| n << 8 | u64::from(*b));
    let data = &data[wide..];
    // "Unknown" goes to the end.
    let size = if size == (1 << (7 * wide)) - 1 { data.len() } else { (size as usize).min(data.len()) };
    Some((name, &data[..size], &data[size..]))
}

fn number(data: &[u8]) -> i64 {
    data.iter().take(8).fold(0, |n, b| n << 8 | i64::from(*b))
}

fn packets<'a>(mut data: &'a [u8], cluster: &mut i64, out: &mut Vec<Packet<'a>>) {
    // A block starts with its track in one byte, its time in two and its flags in one.
    let block = |b: &'a [u8], cluster: i64| Some((cluster + i64::from(i16::from_be_bytes([*b.get(1)?, *b.get(2)?])), b.get(4..)?));
    while let Some((name, inside, rest)) = element(data) {
        data = rest;
        match name {
            0x1853_8067 | 0x1F43_B675 => packets(inside, cluster, out),
            0xE7 => *cluster = number(inside),
            0xA3 => out.extend(block(inside, *cluster).map(|(at, colours)| Packet { at, colours, alpha: None })),
            0xA0 => {
                let find = |mut from: &'a [u8], path: &[u32]| {
                    for want in path {
                        loop {
                            let (name, inside, rest) = element(from)?;
                            if name == *want {
                                from = inside;
                                break;
                            }
                            from = rest;
                        }
                    }
                    Some(from)
                };
                let alpha = find(inside, &[0x75A1, 0xA6, 0xA5]);
                out.extend(find(inside, &[0xA1]).and_then(|b| block(b, *cluster)).map(|(at, colours)| Packet { at, colours, alpha }));
            }
            _ => {}
        }
        if out.len() > 400 {
            return;
        }
    }
}

fn webm(mut file: std::fs::File, edge: u32, rate: f32) -> Option<Film> {
    let mut data = Vec::new();
    file.read_to_end(&mut data).ok()?;
    let mut all = Vec::new();
    packets(&data, &mut 0, &mut all);
    let (first, last) = (all.first()?.at, all.last()?.at);
    let own = if all.len() > 1 { ((last - first) as f32 / (all.len() - 1) as f32).clamp(8., 500.) } else { 100. };
    let skip = ((1000. / rate / own).round() as usize).max(1);
    let mut film = Film { delay: (own * skip as f32) as u32, ..Default::default() };
    let (mut picture, mut cover) = (Vp9Decoder::new(), Vp9Decoder::new());
    let started = Instant::now();
    for (i, p) in all.iter().take(MOST_FRAMES * skip).enumerate() {
        picture.push(p.colours, None).ok()?;
        let f = picture.next_frame().ok()?;
        let alpha = match p.alpha {
            Some(a) => {
                cover.push(a, None).ok()?;
                Some(cover.next_frame().ok()?)
            }
            None => None,
        };
        if f.bit_depth != 8 || f.width == 0 || f.height == 0 || f.width.max(f.height) > 1024 || started.elapsed() > PATIENCE {
            return None;
        }
        if i % skip != 0 {
            continue;
        }
        let scale = (edge as f32 / f.width.max(f.height) as f32).min(1.);
        let (w, h) = (((f.width as f32 * scale) as u32).max(1), ((f.height as f32 * scale) as u32).max(1));
        (film.width, film.height) = (w, h);
        if film.frames.len() * (w * h * 4) as usize > MOST_BYTES {
            break;
        }
        let (sx, sy) = (f.subsampling_x, f.subsampling_y);
        // Every new pixel is the middle of the old ones it covers.
        let middle = |plane: &[u8], stride: usize, x: u32, y: u32, sx: u32, sy: u32| -> f32 {
            let span = |i: u32, new: u32, old: u32| {
                let a = i * old / new;
                (a, ((i + 1) * old).div_ceil(new).clamp(a + 1, old.max(a + 1)))
            };
            let ((x0, x1), (y0, y1)) = (span(x, w, f.width), span(y, h, f.height));
            let (x0, x1, y0, y1) = (x0 >> sx, (x1 - 1 >> sx) + 1, y0 >> sy, (y1 - 1 >> sy) + 1);
            let mut sum = 0u32;
            for row in y0..y1 {
                let at = row as usize * stride;
                sum += plane.get(at + x0 as usize..at + x1 as usize).map_or(0, |r| r.iter().map(|v| u32::from(*v)).sum());
            }
            sum as f32 / ((x1 - x0) * (y1 - y0)) as f32
        };
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let a = alpha.as_ref().filter(|a| a.width == f.width && a.height == f.height).map_or(255., |a| middle(&a.planes[0], a.strides[0], x, y, 0, 0));
                let l = 1.164 * (middle(&f.planes[0], f.strides[0], x, y, 0, 0) - 16.);
                let (u, v) = (middle(&f.planes[1], f.strides[1], x, y, sx, sy) - 128., middle(&f.planes[2], f.strides[2], x, y, sx, sy) - 128.);
                out.extend([l + 1.596 * v, l - 0.392 * u - 0.813 * v, l + 2.017 * u, a].map(|c| c.round().clamp(0., 255.) as u8));
            }
        }
        film.frames.push(out);
    }
    Some(film)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(name: &str, data: &[u8]) -> String {
        let to = std::env::temp_dir().join(format!("telelink-film-{}-{name}", std::process::id()));
        std::fs::write(&to, data).unwrap();
        to.to_string_lossy().into_owned()
    }

    fn packed(json: &str) -> Vec<u8> {
        let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut out, json.as_bytes()).unwrap();
        out.finish().unwrap()
    }

    const BOX: &str = r#"{"v":"5.5","fr":60,"ip":0,"op":60,"w":512,"h":512,"assets":[],"layers":[{"ty":4,"ind":1,"ip":0,"op":60,"st":0,"ks":{"o":{"a":0,"k":50},"r":{"a":0,"k":0},"p":{"a":0,"k":[256,256,0]},"a":{"a":0,"k":[0,0,0]},"s":{"a":0,"k":[100,100,100]}},"shapes":[{"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[256,256]},"r":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100}},{"ty":"tr","p":{"a":0,"k":[0,0]},"a":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}}]}]}]}"#;

    #[test]
    fn draws_a_moving_sticker() {
        let path = kept("box.tgs", &packed(BOX));
        let f = film(path.clone(), 64, 30, false, 0).unwrap();
        assert_eq!((f.width, f.height, f.delay, f.frames.len()), (64, 64, 33, 30));
        let middle = |f: &Film| f.frames[3][(32 * 64 + 32) * 4..][..4].to_vec();
        let pure = middle(&f);
        assert!(pure[0] > 250 && pure[1] == 0 && (126..=129).contains(&pure[3]), "{pure:?}");
        assert_eq!(f.frames[3][3], 0, "The corner is see-through");
        let mixed = middle(&film(path.clone(), 64, 30, true, 0).unwrap());
        assert!((126..=129).contains(&mixed[0]), "{mixed:?}");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn plays_a_video_sticker_with_its_see_through_parts() {
        let path = kept("ring.webm", include_bytes!("samples/ring.webm"));
        let f = film(path.clone(), 64, 30, false, 0).unwrap();
        assert_eq!((f.width, f.height), (64, 64));
        assert!(f.frames.len() >= 10, "{}", f.frames.len());
        let at = |x: usize, y: usize| f.frames[0][(y * 64 + x) * 4..][..4].to_vec();
        assert!(at(2, 2)[3] < 20, "{:?}", at(2, 2));
        let inside = at(32, 32);
        assert!(inside[3] > 235 && inside[0] > 200 && inside[1] < 60, "{inside:?}");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn strange_files_are_only_refused() {
        let ring = include_bytes!("samples/ring.webm");
        let mut broken = ring.to_vec();
        broken.iter_mut().skip(60).step_by(37).for_each(|b| *b ^= 0x5a);
        for (name, data) in [("a.tgs", b"no".to_vec()), ("b.tgs", packed("{}")), ("c.webm", vec![0; 300]), ("d.webm", ring[..200].to_vec()), ("e.webm", broken), ("f.tgs", packed(&BOX.replace("\"op\":60", "\"op\":1e30")))] {
            let path = kept(name, &data);
            let _ = film(path.clone(), 64, 30, false, 0);
            std::fs::remove_file(path).unwrap();
        }
        assert_eq!(film("nowhere.tgs".into(), 64, 30, false, 0), None);
    }
}
