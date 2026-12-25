//! Chat wallpapers: the drawn ones, the account's Telegram wallpapers and the user's own pictures.
//! Which one is used where stays on this device, so nobody else in a chat is told or sees it change.

use crate::parse::{int, kind};
use crate::settings::Prefs;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Wallpaper {
    /// "water", "plain", "glow", "dots" or "waves"; "tg:" and Telegram's number; or "file:" and a path.
    pub id: String,
    pub file: i64,
    /// The picture, or the pattern as an SVG, once it is on this device.
    pub path: Option<String>,
    pub thumb_file: i64,
    pub thumb: Option<String>,
    pub pattern: bool,
    /// One to four colours, behind the pattern if there is one.
    pub colors: Vec<u32>,
    pub angle: i32,
    /// How strong the pattern is, in percent.
    pub intensity: i32,
    /// The colours show through the pattern and the rest is black.
    pub inverted: bool,
    pub dark: bool,
    pub blurred: bool,
}

pub const WIDTH: u32 = 60;
pub const HEIGHT: u32 = 100;

pub fn fill(v: &Value) -> (Vec<u32>, i32) {
    let color = |v: &Value| int(v) as u32 & 0xFF_FFFF;
    match kind(v) {
        "backgroundFillSolid" => (vec![color(&v["color"])], 0),
        "backgroundFillGradient" => (vec![color(&v["top_color"]), color(&v["bottom_color"])], int(&v["rotation_angle"]) as i32),
        "backgroundFillFreeformGradient" => (v["colors"].as_array().into_iter().flatten().take(4).map(color).collect(), 0),
        _ => (Vec::new(), 0),
    }
}

/// None for kinds that only make sense with one of Telegram's own chat themes.
pub fn parse(v: &Value) -> Option<Wallpaper> {
    let t = &v["type"];
    let (doc, thumb) = (&v["document"]["document"], &v["document"]["thumbnail"]["file"]);
    let mut w = Wallpaper { id: format!("tg:{}", int(&v["id"])), dark: v["is_dark"] == true, ..Default::default() };
    match kind(t) {
        "backgroundTypeWallpaper" => w.blurred = t["is_blurred"] == true,
        "backgroundTypePattern" => {
            w.pattern = true;
            w.intensity = (int(&t["intensity"]) as i32).clamp(0, 100);
            w.inverted = t["is_inverted"] == true;
            (w.colors, w.angle) = fill(&t["fill"]);
        }
        "backgroundTypeFill" => (w.colors, w.angle) = fill(&t["fill"]),
        _ => return None,
    }
    if kind(t) != "backgroundTypeFill" {
        (w.file, w.thumb_file) = (int(&doc["id"]), int(&thumb["id"]));
        if w.file == 0 {
            return None;
        }
    } else if w.colors.is_empty() {
        return None;
    }
    Some(w)
}

fn folder(data: &str) -> PathBuf {
    Path::new(data).join("wallpapers")
}

/// Telegram's file numbers change with every start, so a wallpaper in use is kept under its own name.
/// Patterns arrive as zipped SVG.
pub fn keep(data: &str, w: &Wallpaper, from: Option<&str>) -> Option<String> {
    let number = w.id.strip_prefix("tg:").filter(|n| n.parse::<i64>().is_ok() && !data.is_empty())?;
    let to = folder(data).join(format!("{number}.{}", if w.pattern { "svg" } else { "jpg" }));
    if !to.is_file() {
        let raw = std::fs::read(from?).ok()?;
        let bytes = if w.pattern && raw.starts_with(&[0x1F, 0x8B]) {
            let mut out = Vec::new();
            // Real patterns are far smaller; a broken file must not fill the memory.
            flate2::read::GzDecoder::new(&raw[..]).take(8 << 20).read_to_end(&mut out).ok()?;
            out
        } else {
            raw
        };
        std::fs::create_dir_all(folder(data)).ok()?;
        std::fs::write(&to, bytes).ok()?;
    }
    Some(to.to_string_lossy().into_owned())
}

/// `place` is "" for all chats, "home" for the first screen, or a chat's number.
pub fn slot(place: &str) -> String {
    if place.is_empty() { "wallpaper".into() } else { format!("wallpaper/{place}") }
}

/// What the user picked for this place, if anything.
pub fn picked(prefs: &Prefs, place: &str) -> Option<String> {
    prefs.get(&slot(place)).filter(|v| !v.is_empty()).cloned()
}

/// The colours as a small picture, 60 by 100 in RGBA; stretched over the screen it looks smooth.
/// Three and four colours flow around each other the way Telegram draws them.
#[uniffi::export]
pub fn wallpaper_pixels(colors: Vec<u32>, angle: i32) -> Vec<u8> {
    let rgb = |c: u32| [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32];
    let all: Vec<_> = colors.iter().take(4).map(|c| rgb(*c)).collect();
    if all.is_empty() {
        return Vec::new();
    }
    const SPOTS: [(f32, f32); 4] = [(0.80, 0.10), (0.35, 0.25), (0.20, 0.90), (0.65, 0.75)];
    let mut out = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    let turn = (angle as f32).to_radians();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (dx, dy) = ((x as f32 + 0.5) / WIDTH as f32 - 0.5, (y as f32 + 0.5) / HEIGHT as f32 - 0.5);
            let c = match all.len() {
                1 => all[0],
                2 => {
                    // 0 degrees runs from top to bottom.
                    let reach = turn.sin().abs() + turn.cos().abs();
                    let t = ((dy * turn.cos() - dx * turn.sin()) / reach + 0.5).clamp(0., 1.);
                    std::array::from_fn(|i| all[0][i] + (all[1][i] - all[0][i]) * t)
                }
                _ => {
                    let swirl = 0.35 * dx.hypot(dy);
                    let (sin, cos) = (swirl * swirl * 6.4).sin_cos();
                    let (px, py) = ((0.5 + dx * cos - dy * sin).clamp(0., 1.), (0.5 + dx * sin + dy * cos).clamp(0., 1.));
                    let (mut sum, mut mixed) = (0., [0.; 3]);
                    for (c, spot) in all.iter().zip(SPOTS) {
                        let near = (0.9 - (px - spot.0).hypot(py - spot.1)).max(0.).powi(4);
                        sum += near;
                        (0..3).for_each(|i| mixed[i] += c[i] * near);
                    }
                    mixed.map(|v| v / sum.max(1e-6))
                }
            };
            out.extend(c.map(|v| v.round() as u8));
            out.push(255);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn colours_run_the_right_way() {
        let at = |p: &[u8], x: u32, y: u32| p[((y * WIDTH + x) * 4) as usize];
        let down = wallpaper_pixels(vec![0x000000, 0xFFFFFF], 0);
        assert!(at(&down, 30, 0) < 5 && at(&down, 30, HEIGHT - 1) > 250);
        let one = wallpaper_pixels(vec![0x102030], 0);
        assert_eq!((one.len(), &one[..4]), ((WIDTH * HEIGHT * 4) as usize, &[0x10, 0x20, 0x30, 255][..]));
        // The first colour sits at the top right.
        let four = wallpaper_pixels(vec![0xFF0000, 0, 0, 0], 0);
        assert!(at(&four, 50, 10) > 150 && at(&four, 5, 95) < 60);
        assert!(wallpaper_pixels(vec![], 0).is_empty());
    }

    #[test]
    fn keeps_a_pattern_unzipped() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("telelink-wall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("p.tgv");
        let mut zip = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        zip.write_all(b"<svg/>").unwrap();
        std::fs::write(&from, zip.finish().unwrap()).unwrap();
        let w = Wallpaper { id: "tg:12".into(), pattern: true, ..Default::default() };
        let data = dir.to_string_lossy();
        assert_eq!(keep(&data, &w, None), None);
        let kept = keep(&data, &w, from.to_str()).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), b"<svg/>");
        // The next start has no Telegram file yet.
        assert_eq!(keep(&data, &w, None), Some(kept));
        // A name that is not a number never becomes a path.
        assert_eq!(keep(&data, &Wallpaper { id: "tg:../x".into(), ..Default::default() }, from.to_str()), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn skips_what_it_cannot_draw() {
        assert_eq!(parse(&json!({"id": "1", "type": {"@type": "backgroundTypeChatTheme", "theme_name": "x"}})), None);
        let w = parse(&json!({"id": "-5", "is_dark": true, "type": {"@type": "backgroundTypeFill", "fill": {"@type": "backgroundFillGradient", "top_color": 1, "bottom_color": 2, "rotation_angle": 45}}})).unwrap();
        assert_eq!((w.id.as_str(), w.colors, w.angle, w.dark), ("tg:-5", vec![1, 2], 45, true));
    }
}
