//! Wallpapers as one finished picture each: the drawn ones, Telegram's and the user's own photos.

use crate::style::Palette;
use gpui_kit::{RenderImage, Rgba};
use image::{Frame, Rgba as Px, RgbaImage, imageops};
use std::path::Path;
use std::sync::Arc;
use telelink_core::{WALLPAPER_HEIGHT, WALLPAPER_WIDTH, Wallpaper, wallpaper_pixels};

pub const DRAWN: [(&str, &str); 5] = [("water", "Water"), ("plain", "Plain"), ("glow", "Glow"), ("dots", "Dots"), ("waves", "Waves")];

/// A ring that shows what takes how much, each part with its colour.
pub fn ring(parts: &[(i64, u32)], side: u32) -> RgbaImage {
    let all = parts.iter().map(|p| p.0).sum::<i64>().max(1) as f32;
    let (mid, thick) = (side as f32 / 2., side as f32 * 0.115);
    let far = mid - thick / 2. - 1.;
    // Between two parts the ring is open, so they never touch.
    let gap = if parts.len() > 1 { side as f32 * 0.012 } else { 0. };
    let ends: Vec<f32> = parts.iter().scan(0., |at, p| { *at += p.0 as f32 / all; Some(*at) }).collect();
    RgbaImage::from_fn(side, side, |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - mid, y as f32 + 0.5 - mid);
        let from = dx.hypot(dy);
        let turn = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.);
        let i = ends.iter().position(|e| turn < *e).unwrap_or(parts.len().saturating_sub(1));
        let Some(part) = parts.get(i) else { return Px([0; 4]) };
        let start = if i == 0 { 0. } else { ends[i - 1] };
        let edge = (turn - start).min(ends[i] - turn) * std::f32::consts::TAU * from;
        let inside = (thick / 2. - (from - far).abs() + 0.5).clamp(0., 1.) * if gap > 0. { (edge - gap + 0.5).clamp(0., 1.) } else { 1. };
        Px([(part.1 >> 16) as u8, (part.1 >> 8) as u8, part.1 as u8, (inside * 255.) as u8])
    })
}

pub fn picture(mut p: RgbaImage) -> Arc<RenderImage> {
    // The window wants blue first.
    p.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Arc::new(RenderImage::new(vec![Frame::new(p)]))
}

/// `calm` puts the theme's own colour over it, for the first screen, where titles stand straight on it.
pub fn paint(w: &Wallpaper, p: &Palette, size: (u32, u32), small: bool, calm: bool) -> RgbaImage {
    let drawn = w.id.is_empty() || DRAWN.iter().any(|(id, _)| *id == w.id);
    let mut out = if drawn { water(&w.id, p, size) } else { telegram(w, p, size, small) };
    // A bright wallpaper at night is dimmed, as Telegram does.
    if !drawn && p.dark && !w.dark && !small {
        cover(&mut out, [0, 0, 0], 0.5);
    }
    if !drawn && calm {
        cover(&mut out, bytes(p.base), 0.55);
    }
    out
}

fn bytes(c: Rgba) -> [u8; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.).round() as u8)
}

fn blend(on: &mut Px<u8>, c: [u8; 3], a: f32) {
    for i in 0..3 {
        on.0[i] = (on.0[i] as f32 + (c[i] as f32 - on.0[i] as f32) * a).round() as u8;
    }
}

fn cover(on: &mut RgbaImage, c: [u8; 3], a: f32) {
    on.pixels_mut().for_each(|p| blend(p, c, a));
}

/// Sea from the top left and sand from the bottom right, and what the dots and waves add.
fn water(id: &str, p: &Palette, (w, h): (u32, u32)) -> RgbaImage {
    let [base, sea, sand, ink] = [p.base, p.sea, p.sand, p.accent].map(bytes);
    let mut out = RgbaImage::from_pixel(w, h, Px([base[0], base[1], base[2], 255]));
    if id == "plain" {
        return out;
    }
    let strong = if id == "glow" { 1.35 } else { 1. };
    let (fw, fh) = (w as f32, h as f32);
    let reach = fw.max(fh);
    let faint = if p.dark { 0.10 } else { 0.13 };
    // Sizes are for a 1000 pixel high picture, so previews look like the real thing.
    let unit = fh / 1000.;
    for (x, y, px) in out.enumerate_pixels_mut() {
        let (x, y) = (x as f32, y as f32);
        blend(px, sea, (1. - x.hypot(y) / (reach * 0.62 * strong)).max(0.));
        blend(px, sand, (1. - (fw - x).hypot(fh - y) / (reach * 0.55 * strong)).max(0.));
        let mark = match id {
            "dots" => {
                let (step, row) = (30. * unit, (y / (26. * unit)).floor());
                let cx = ((x - if row as i32 % 2 == 0 { 0. } else { step / 2. }) / step).fract() - 0.5;
                let cy = (y / (26. * unit)).fract() - 0.5;
                (2.9 * unit - (cx * step).hypot(cy * 26. * unit) + 0.5).clamp(0., 1.)
            }
            "waves" => {
                let step = 40. * unit;
                let v = y + (x / (105. * unit) * std::f32::consts::TAU).sin() * step * 0.3;
                (1.1 * unit.max(0.6) - ((v / step).fract() - 0.5).abs() * step * 0.93 + 0.5).clamp(0., 1.)
            }
            _ => 0.,
        };
        if mark > 0. {
            blend(px, ink, mark * faint * 1.4);
        }
    }
    out
}

/// Fills the size and cuts off what is too much.
fn fit(from: &RgbaImage, (w, h): (u32, u32)) -> RgbaImage {
    let s = (w as f32 / from.width() as f32).max(h as f32 / from.height() as f32);
    let (fw, fh) = (((from.width() as f32 * s).ceil() as u32).max(w), ((from.height() as f32 * s).ceil() as u32).max(h));
    let big = imageops::resize(from, fw, fh, imageops::FilterType::Triangle);
    imageops::crop_imm(&big, (fw - w) / 2, (fh - h) / 2, w, h).to_image()
}

fn pattern(path: &Path, size: (u32, u32)) -> Option<Vec<u8>> {
    if std::fs::metadata(path).ok()?.len() > 8 << 20 {
        return None;
    }
    // Phone patterns would be huge on a wide window, so they are tiled.
    tiled(&std::fs::read(path).ok()?, (size.1 as f32 * 0.62).min(size.0 as f32).max(1.), size)
}

/// The pattern's strength at every point, repeated to both sides and downwards.
fn tiled(svg: &[u8], wide: f32, (w, h): (u32, u32)) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let mut rules = usvg::Options::default();
    // A pattern has no business opening other files, least of all on another computer.
    rules.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_data(svg, &rules).ok()?;
    let s = wide / tree.size().width();
    let tall = (tree.size().height() * s).clamp(1., 8000.);
    let mut one = tiny_skia::Pixmap::new(wide as u32, tall as u32)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(s, s), &mut one.as_mut());
    let (tw, th, data) = (one.width(), one.height(), one.data());
    Some((0..w * h).map(|i| data[((i / w % th * tw + i % w % tw) * 4 + 3) as usize]).collect())
}

fn telegram(w: &Wallpaper, p: &Palette, size: (u32, u32), small: bool) -> RgbaImage {
    let base = bytes(p.base);
    let mut out = if w.colors.is_empty() {
        RgbaImage::from_pixel(size.0, size.1, Px([base[0], base[1], base[2], 255]))
    } else {
        let raw = wallpaper_pixels(w.colors.clone(), w.angle);
        RgbaImage::from_raw(WALLPAPER_WIDTH, WALLPAPER_HEIGHT, raw).map_or_else(
            || RgbaImage::new(size.0, size.1),
            |i| imageops::resize(&i, size.0, size.1, imageops::FilterType::Triangle),
        )
    };
    let strength = w.intensity as f32 / 100.;
    // Telegram's dark themes show the colours only in the lines of the pattern.
    let ground = if w.id == "theme" { base } else { [0; 3] };
    let file = |p: &Option<String>| p.as_ref().map(std::path::PathBuf::from);
    if w.pattern {
        let own = || tiled(&crate::doodles(), if small { 210. } else { 500. }, size);
        let mask = if w.path.is_none() && w.thumb.is_none() { own() } else { None };
        let mask = mask.or_else(|| file(&w.path).filter(|f| f.extension().is_some_and(|e| e == "svg")).and_then(|f| pattern(&f, size)));
        // The small preview of a pattern is a black picture with the pattern in its transparency.
        let mask = mask.or_else(|| {
            let i = image::open(file(&w.thumb)?).ok()?.to_rgba8();
            Some(fit(&i, size).pixels().map(|p| p.0[3]).collect())
        });
        if let Some(mask) = mask {
            for (px, m) in out.pixels_mut().zip(mask) {
                let a = m as f32 / 255. * strength;
                if w.inverted { blend(px, ground, 1. - a) } else { blend(px, [0; 3], a * 0.5) }
            }
        } else if w.inverted {
            cover(&mut out, ground, 0.85);
        }
        return out;
    }
    let from = if small { file(&w.thumb).or(file(&w.path)) } else { file(&w.path).or(file(&w.thumb)) };
    let Some(photo) = from.and_then(|f| image::open(f).ok()).map(|i| i.to_rgba8()) else { return out };
    if w.blurred && !small {
        // A tiny copy stretched over the window is a blur that costs nothing.
        let s = 48. / photo.width().max(photo.height()) as f32;
        let tiny = imageops::resize(&photo, ((photo.width() as f32 * s) as u32).max(1), ((photo.height() as f32 * s) as u32).max(1), imageops::FilterType::Triangle);
        return fit(&tiny, size);
    }
    fit(&photo, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use crate::style::palette;

    #[test]
    fn draws_every_kind() {
        let p = palette("lagoon", false, true);
        let of = |id: &str| paint(&Wallpaper { id: id.into(), ..Default::default() }, &p, (160, 100), false, false);
        let plain = of("plain");
        assert!(plain.pixels().all(|x| x == plain.get_pixel(0, 0)));
        for id in ["water", "glow", "dots", "waves"] {
            assert_ne!(of(id), plain, "{id}");
        }
        assert_ne!(of("dots"), of("water"));
        assert_ne!(of("waves"), of("water"));
    }

    #[test]
    fn pattern_shows_and_survives_a_broken_file() {
        let f = std::env::temp_dir().join(format!("telelink-pattern-{}.svg", std::process::id()));
        std::fs::write(&f, r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="20"><rect width="5" height="20"/></svg>"#).unwrap();
        let mut w = Wallpaper { id: "tg:1".into(), pattern: true, colors: vec![0xFFFFFF], intensity: 100, ..Default::default() };
        w.path = Some(f.to_string_lossy().into());
        let p = palette("lagoon", false, true);
        let i = paint(&w, &p, (62, 100), false, false);
        assert!(i.get_pixel(5, 50).0[0] < 140 && i.get_pixel(50, 50).0[0] > 250);
        std::fs::write(&f, "nothing").unwrap();
        assert!(paint(&w, &p, (62, 100), false, false).get_pixel(5, 50).0[0] > 250);
        std::fs::remove_file(f).unwrap();
    }
}
