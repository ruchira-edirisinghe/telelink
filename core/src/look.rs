//! Every colour theme, worked out in one place so the phone and the computer look the same: TeleLink's own,
//! the ones Telegram's apps have, and the themes Telegram sends to every account. Each has its own background.

use crate::parse::{int, kind, text};
use crate::wallpaper::{self, Wallpaper};
use serde_json::Value;

/// Finished colours as 0xRRGGBB. Text on every surface here can be read, whatever a theme asks for.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Colors {
    pub dark: bool,
    pub base: u32,
    /// The two glows behind the first screen.
    pub sea: u32,
    pub sand: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub solid: u32,
    pub theirs: u32,
    /// The user's own bubbles run from `mine` at the top to `mine_to`; often they are the same.
    pub mine: u32,
    pub mine_to: u32,
    pub on_mine: u32,
    pub mine_muted: u32,
    /// The ticks of a read message.
    pub read: u32,
    pub danger: u32,
    /// What flows around the message field while an assistant writes. It begins with the theme's own colours.
    pub aura: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Theme {
    pub id: String,
    pub name: String,
    /// One of Telegram's own.
    pub telegram: bool,
    pub colors: Colors,
    pub wallpaper: Wallpaper,
}

/// What a theme decides; everything else follows from it.
#[derive(Clone, Default)]
struct Seed {
    dark: bool,
    accent: u32,
    mine: u32,
    mine_to: u32,
    base: u32,
    sea: u32,
    sand: u32,
    /// 0 for the usual one.
    theirs: u32,
    /// The background's colours. Without any, the glows are used.
    wall: Vec<u32>,
}

/// Name, then accent, own bubbles, base and the two glows, first light, then dark.
type Own = (&'static str, &'static str, [[u32; 5]; 2]);
const OWN: [Own; 8] = [
    ("lagoon", "Lagoon", [[0x00685F, 0x14534F, 0xDDE4E5, 0x8FD3CB, 0xEFD9B2], [0x7FDDD1, 0x1B6660, 0x11191B, 0x14524E, 0x453723]]),
    ("neon", "Neon", [[0x0B5FD0, 0x123A8C, 0xDDE5F2, 0x8FC4FF, 0xD3B8FF], [0x5CC8FF, 0x1B4FA8, 0x0A1226, 0x123C7A, 0x4A2470]]),
    ("classic", "Ocean", [[0x1D6FB8, 0x1F5F99, 0xE1E9EF, 0xA9D2F5, 0xDCEBF7], [0x7CC0F5, 0x2B6AA3, 0x121A22, 0x1E4568, 0x243444]]),
    ("orchid", "Orchid", [[0x7A3EB1, 0x5B2E8C, 0xE9E2EE, 0xD9B8F5, 0xF7C6DF], [0xD2A8FF, 0x6B3EA3, 0x17111D, 0x44256B, 0x5A2345]]),
    ("sunset", "Sunset", [[0xB0401F, 0x8A3219, 0xF1E6DF, 0xFFC9A3, 0xF6B3C0], [0xFFAB8A, 0xA04A2C, 0x1C1310, 0x6B3018, 0x5A2040]]),
    ("forest", "Forest", [[0x2C6B35, 0x22542A, 0xE1E9DE, 0xB5DDA8, 0xE4DFA6], [0x9AD99B, 0x2F6B3A, 0x111811, 0x24502B, 0x454420]]),
    ("rose", "Rose", [[0xB02A5C, 0x8A2148, 0xF3E4E9, 0xFFC2D4, 0xFFDDC2], [0xFFA6C4, 0xA53A62, 0x1D1116, 0x6A2140, 0x5A3526]]),
    ("graphite", "Graphite", [[0x3B4350, 0x343B47, 0xE4E6E9, 0xC6CCD6, 0xDAD7D2], [0xC6CEDA, 0x4A5362, 0x131416, 0x343B46, 0x3A3633]]),
];

/// At night the glows are only a hint of their colour.
fn calm(dark: bool, c: u32, base: u32) -> u32 {
    if dark { mix(c, base, 0.72) } else { c }
}

/// The looks people know from Telegram's apps. Each is light or dark by itself, as it is there, and has a partner for
/// the other half of the day.
fn telegram() -> [(&'static str, &'static str, Seed); 5] {
    let seed = |dark, accent, mine: [u32; 2], base, theirs, wall: [u32; 4]| Seed {
        dark, accent, mine: mine[0], mine_to: mine[1], base, sea: calm(dark, wall[0], base), sand: calm(dark, wall[2], base), theirs, wall: wall.to_vec(),
    };
    [
        ("tg-classic", "Classic", seed(false, 0x2481CC, [0xEFFDDE; 2], 0xE7ECEF, 0xFFFFFF, [0xDBDDBB, 0x6BA587, 0xD5D88D, 0x88B884])),
        ("tg-day", "Day", seed(false, 0x3390EC, [0x3390EC, 0x2B7FD6], 0xEDF1F5, 0xFFFFFF, [0x8DC0EB, 0xB9D1EA, 0xC6B1EF, 0xEBD7EF])),
        ("tg-arctic", "Arctic", seed(false, 0x1E96C8, [0xD3EFFF; 2], 0xE9F1F6, 0xFFFFFF, [0x97BEEB, 0xB1E9EA, 0xC6B1EF, 0xEFB7DC])),
        ("tg-tinted", "Dark blue", seed(true, 0x6AB3F3, [0x2B5278; 2], 0x17212B, 0x1F2C3A, [0x4A86BE, 0x2F9BC0, 0x5A6FC8, 0x358C94])),
        ("tg-night", "Night", seed(true, 0x9384EA, [0x766AC8, 0x6A5CC4], 0x0F0F0F, 0x212121, [0xFEC496, 0xDD6CB9, 0x962FBF, 0x4F5BD5])),
    ]
}

fn parts(c: u32) -> [f32; 3] {
    [c >> 16 & 255, c >> 8 & 255, c & 255].map(|v| v as f32)
}

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (parts(a), parts(b));
    (0..3).fold(0, |c, i| c << 8 | (a[i] + (b[i] - a[i]) * t).round().clamp(0., 255.) as u32)
}

fn light(c: u32) -> f32 {
    let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let [r, g, b] = parts(c).map(|v| f(v / 255.));
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

const WHITE: u32 = 0xFFFFFF;
const BLACK: u32 = 0;
/// What small text needs, with a little to spare.
const ENOUGH: f32 = 4.6;

/// Moves a colour away from what it stands on, only as far as reading needs.
fn readable(c: u32, on: &[u32]) -> u32 {
    let worst = |c: u32| on.iter().map(|b| contrast(c, *b)).fold(f32::MAX, f32::min);
    let to = if worst(WHITE) > worst(BLACK) { WHITE } else { BLACK };
    (0..=20).map(|i| mix(c, to, i as f32 / 20.)).find(|c| worst(*c) >= ENOUGH).unwrap_or(to)
}

/// The same colour with another hue, strong enough to glow.
fn turned(c: u32, by: f32, dark: bool) -> u32 {
    let [r, g, b] = parts(c).map(|v| v / 255.);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let hue = if d < 0.02 {
        // Grey has none. Blue goes with everything.
        215.
    } else if max == r {
        60. * ((g - b) / d)
    } else if max == g {
        60. * ((b - r) / d + 2.)
    } else {
        60. * ((r - g) / d + 4.)
    };
    let l = if dark { 0.64 } else { 0.56 };
    let a = 0.82 * f32::min(l, 1. - l);
    [0., 8., 4.].into_iter().fold(0, |out, n: f32| {
        let k = (n + (hue + by).rem_euclid(360.) / 30.) % 12.;
        out << 8 | ((l - a * (k - 3.).min(9. - k).clamp(-1., 1.)) * 255.).round() as u32
    })
}

fn finish(s: &Seed) -> Colors {
    let (dark, base) = (s.dark, s.base);
    let solid = if dark { mix(base, WHITE, 0.11) } else { mix(WHITE, base, 0.3) };
    let theirs = if s.theirs != 0 { s.theirs } else if dark { mix(base, WHITE, 0.12) } else { WHITE };
    let accent = readable(s.accent, &[solid, theirs]);
    let (mut mine, mut mine_to) = (s.mine, s.mine_to);
    // Pale bubbles take dark letters. Strong ones keep white letters and get a little darker if they must.
    let white = contrast(WHITE, mine).min(contrast(WHITE, mine_to)) >= 2.6;
    let on_mine = if white {
        while contrast(WHITE, mine).min(contrast(WHITE, mine_to)) < ENOUGH {
            (mine, mine_to) = (mix(mine, BLACK, 0.06), mix(mine_to, BLACK, 0.06));
        }
        WHITE
    } else {
        let ink = mix(BLACK, mine, 0.12);
        while contrast(ink, mine).min(contrast(ink, mine_to)) < ENOUGH {
            (mine, mine_to) = (mix(mine, WHITE, 0.06), mix(mine_to, WHITE, 0.06));
        }
        ink
    };
    let both = [mine, mine_to];
    let text = if dark { mix(WHITE, accent, 0.06) } else { mix(BLACK, accent, 0.18) };
    let muted = if dark { mix(0xB4B8BC, accent, 0.15) } else { mix(0x53585E, accent, 0.15) };
    Colors {
        dark,
        base,
        sea: s.sea,
        sand: s.sand,
        text,
        muted: readable(muted, &[solid, theirs]),
        accent,
        on_accent: readable(if dark { mix(accent, BLACK, 0.82) } else { WHITE }, &[accent]),
        solid,
        theirs,
        mine,
        mine_to,
        on_mine,
        mine_muted: readable(if white { mix(WHITE, mine, 0.25) } else { mix(on_mine, mine, 0.35) }, &both),
        read: readable(if white { 0x7FDDD1 } else { 0x2E9E4B }, &both),
        danger: readable(if dark { 0xFF9385 } else { 0xBC2F20 }, &[solid, theirs]),
        aura: [(s.accent, 0.), (s.mine_to, 42.), (s.accent, 96.), (s.accent, -84.), (s.accent, -38.)].map(|(c, by)| turned(c, by, dark)).into(),
    }
}

/// The background of a theme that has no picture of its own. The apps draw their pattern over it.
fn wall(s: &Seed) -> Wallpaper {
    let colors = if !s.wall.is_empty() {
        s.wall.clone()
    } else if s.dark {
        let up = |c: u32| mix(c, s.accent, 0.45);
        vec![up(s.sea), s.accent, up(s.sand), up(s.mine)]
    } else {
        vec![s.sea, mix(s.sea, s.base, 0.6), s.sand, mix(s.sand, s.base, 0.6)]
    };
    Wallpaper { id: "theme".into(), pattern: true, colors, intensity: if s.dark { 27 } else { 30 }, inverted: s.dark, dark: s.dark, ..Default::default() }
}

fn own(all: &Own, dark: bool) -> Seed {
    let [accent, mine, base, sea, sand] = all.2[dark as usize];
    Seed { dark, accent, mine, mine_to: mine, base, sea, sand, ..Default::default() }
}

/// One of the themes Telegram sends, for example the one with the snowman.
fn sent(v: &Value, dark: bool) -> (Seed, Option<Wallpaper>) {
    let s = &v[if dark { "dark_settings" } else { "light_settings" }];
    let color = |v: &Value| int(v) as u32 & 0xFF_FFFF;
    let accent = color(&s["accent_color"]);
    let (fill, _) = wallpaper::fill(&s["outgoing_message_fill"]);
    let (mine, mine_to) = (fill.first().copied().unwrap_or(accent), fill.last().copied().unwrap_or(accent));
    let paper = wallpaper::parse(&s["background"]);
    let colors = paper.as_ref().map(|w| w.colors.clone()).unwrap_or_default();
    let glow = |i: usize| colors.get(i).copied().unwrap_or(accent);
    let base = if dark { mix(0x101316, accent, 0.05) } else { mix(0xEEF1F4, accent, 0.06) };
    let seed = Seed { dark, accent, mine, mine_to, base, sea: calm(dark, glow(0), base), sand: calm(dark, glow(2), base), theirs: 0, wall: colors };
    (seed, paper)
}

fn theme_of(id: &str, name: &str, telegram: bool, s: &Seed, paper: Option<Wallpaper>) -> Theme {
    Theme { id: id.into(), name: name.into(), telegram, colors: finish(s), wallpaper: paper.unwrap_or_else(|| wall(s)) }
}

/// `themes` is what Telegram sent. An id nobody knows gets the first theme.
pub fn theme(id: &str, dark: bool, themes: &[Value]) -> Theme {
    if let Some(name) = id.strip_prefix("sent:")
        && let Some(v) = themes.iter().find(|v| text(&v["name"]) == name)
    {
        let (s, paper) = sent(v, dark);
        return theme_of(id, name, true, &s, paper);
    }
    let all = telegram();
    if let Some(mut found) = all.iter().find(|t| t.0 == id) {
        if found.2.dark != dark {
            let partner = if dark { "tg-tinted" } else { "tg-day" };
            found = all.iter().find(|t| t.0 == partner).unwrap_or(found);
        }
        return theme_of(found.0, found.1, true, &found.2, None);
    }
    let all = OWN.iter().find(|t| t.0 == id).unwrap_or(&OWN[0]);
    theme_of(all.0, all.1, false, &own(all, dark), None)
}

/// Whether a theme is only light or only dark.
pub fn fixed(id: &str) -> Option<bool> {
    telegram().iter().find(|t| t.0 == id).map(|t| t.2.dark)
}

pub fn themes(dark: bool, from: &[Value]) -> Vec<Theme> {
    let mut all: Vec<Theme> = telegram().iter().map(|(id, name, s)| theme_of(id, name, true, s, None)).collect();
    all.extend(from.iter().filter(|v| kind(v) == "emojiChatTheme" || !v["name"].is_null()).map(|v| theme(&format!("sent:{}", text(&v["name"])), dark, from)));
    all.extend(OWN.iter().map(|t| theme(t.0, dark, from)));
    all
}

/// Before anybody is logged in.
#[uniffi::export]
pub fn plain_theme(id: String, dark: bool) -> Theme {
    theme(&id, dark, &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_theme_can_be_read() {
        let hard: Vec<Value> = [0xFFF200u32, 0x00FF66, 0x808080, 0xFFFFFF, 0, 0xFF0000]
            .iter()
            .map(|c| {
                let s = json!({"accent_color": c, "outgoing_message_fill": {"@type": "backgroundFillGradient", "top_color": c, "bottom_color": 0x777777}});
                json!({"name": c.to_string(), "light_settings": s, "dark_settings": s})
            })
            .collect();
        for dark in [false, true] {
            for t in themes(dark, &hard) {
                let c = &t.colors;
                for (what, a, b) in [
                    ("text", c.text, c.solid), ("text in bubbles", c.text, c.theirs), ("muted", c.muted, c.solid), ("muted in bubbles", c.muted, c.theirs),
                    ("accent", c.accent, c.solid), ("accent in bubbles", c.accent, c.theirs), ("button", c.on_accent, c.accent),
                    ("mine", c.on_mine, c.mine), ("mine below", c.on_mine, c.mine_to), ("mine muted", c.mine_muted, c.mine),
                    ("read", c.read, c.mine), ("danger", c.danger, c.solid),
                ] {
                    assert!(contrast(a, b) >= 4.4, "{} dark={dark} {what}: {:.2}", t.id, contrast(a, b));
                }
                assert!(!t.wallpaper.colors.is_empty(), "{} has no background", t.id);
            }
        }
    }

    #[test]
    fn telegram_looks_have_a_partner() {
        assert_eq!(theme("tg-night", true, &[]).id, "tg-night");
        assert_eq!(theme("tg-night", false, &[]).id, "tg-day");
        assert_eq!(theme("tg-arctic", true, &[]).id, "tg-tinted");
        for dark in [false, true] {
            assert!(telegram().iter().all(|t| theme(t.0, dark, &[]).colors.dark == dark));
        }
        assert_eq!((fixed("tg-day"), fixed("tg-night"), fixed("lagoon")), (Some(false), Some(true), None));
        assert_eq!(theme("gone", true, &[]).id, "lagoon");
        let ids: Vec<_> = themes(false, &[]).into_iter().map(|t| t.id).collect();
        assert_eq!(ids.len(), ids.iter().collect::<std::collections::HashSet<_>>().len());
    }
}
