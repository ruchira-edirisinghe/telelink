//! Colours, glass and small movements, the same as on the phone.

use gpui_kit::prelude::*;
use gpui_kit::*;
use std::f32::consts::PI;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub base: Rgba,
    pub sea: Rgba,
    pub sand: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    /// See-through, or solid when liquid glass is off.
    pub panel: Rgba,
    pub edge: Rgba,
    pub card: Rgba,
    pub solid: Rgba,
    pub mine: Rgba,
    pub mine_muted: Rgba,
    pub theirs: Rgba,
    pub danger: Rgba,
}

/// Amber means unread and nothing else.
pub const UNREAD: u32 = 0xFFB534;
pub const ON_UNREAD: u32 = 0x2B1A00;
pub const READ: u32 = 0x7FDDD1;

pub const THEMES: [(&str, &str); 8] = [
    ("lagoon", "Lagoon"),
    ("neon", "Neon"),
    ("classic", "Classic"),
    ("orchid", "Orchid"),
    ("sunset", "Sunset"),
    ("forest", "Forest"),
    ("rose", "Rose"),
    ("graphite", "Graphite"),
];

fn lagoon(dark: bool) -> Palette {
    if dark {
        Palette {
            dark,
            base: rgb(0x11191B),
            sea: rgb(0x14524E),
            sand: rgb(0x453723),
            text: rgb(0xECF4F3),
            muted: rgb(0xA3B8B7),
            accent: rgb(0x7FDDD1),
            on_accent: rgb(0x05302C),
            panel: rgba(0x2A3A3D90),
            edge: rgba(0xFFFFFF1F),
            card: rgba(0x35484C90),
            solid: rgb(0x253335),
            mine: rgb(0x1B6660),
            mine_muted: rgb(0xBCE5E0),
            theirs: rgb(0x263538),
            danger: rgb(0xFF9385),
        }
    } else {
        Palette {
            dark,
            base: rgb(0xDDE4E5),
            sea: rgb(0x8FD3CB),
            sand: rgb(0xEFD9B2),
            text: rgb(0x0E2725),
            muted: rgb(0x4A605F),
            accent: rgb(0x00685F),
            on_accent: rgb(0xFFFFFF),
            panel: rgba(0xFFFFFF80),
            edge: rgba(0xFFFFFFB0),
            card: rgba(0xFFFFFFA0),
            solid: rgb(0xF4F7F7),
            mine: rgb(0x14534F),
            mine_muted: rgb(0xB9DDD8),
            theirs: rgb(0xFFFFFF),
            danger: rgb(0xBC2F20),
        }
    }
}

/// Accent, own bubbles, base and the two colours behind everything; first light, then dark.
fn seeds(theme: &str) -> Option<[[u32; 5]; 2]> {
    Some(match theme {
        "neon" => [[0x0B5FD0, 0x123A8C, 0xDDE5F2, 0x8FC4FF, 0xD3B8FF], [0x5CC8FF, 0x1B4FA8, 0x0A1226, 0x123C7A, 0x4A2470]],
        "classic" => [[0x1D6FB8, 0x1F5F99, 0xE1E9EF, 0xA9D2F5, 0xDCEBF7], [0x7CC0F5, 0x2B6AA3, 0x121A22, 0x1E4568, 0x243444]],
        "orchid" => [[0x7A3EB1, 0x5B2E8C, 0xE9E2EE, 0xD9B8F5, 0xF7C6DF], [0xD2A8FF, 0x6B3EA3, 0x17111D, 0x44256B, 0x5A2345]],
        "sunset" => [[0xB0401F, 0x8A3219, 0xF1E6DF, 0xFFC9A3, 0xF6B3C0], [0xFFAB8A, 0xA04A2C, 0x1C1310, 0x6B3018, 0x5A2040]],
        "forest" => [[0x2C6B35, 0x22542A, 0xE1E9DE, 0xB5DDA8, 0xE4DFA6], [0x9AD99B, 0x2F6B3A, 0x111811, 0x24502B, 0x454420]],
        "rose" => [[0xB02A5C, 0x8A2148, 0xF3E4E9, 0xFFC2D4, 0xFFDDC2], [0xFFA6C4, 0xA53A62, 0x1D1116, 0x6A2140, 0x5A3526]],
        "graphite" => [[0x3B4350, 0x343B47, 0xE4E6E9, 0xC6CCD6, 0xDAD7D2], [0xC6CEDA, 0x4A5362, 0x131416, 0x343B46, 0x3A3633]],
        _ => return None,
    })
}

/// Lagoon is drawn by hand; the others keep its contrast and take their colours from a few seeds.
pub fn palette(theme: &str, dark: bool, glass: bool) -> Palette {
    let mut p = lagoon(dark);
    if let Some(all) = seeds(theme) {
        let [accent, mine, base, sea, sand] = all[dark as usize].map(rgb);
        let (white, black) = (rgb(0xFFFFFF), rgb(0x000000));
        p = Palette {
            base,
            sea,
            sand,
            accent,
            mine,
            on_accent: if dark { mix(accent, black, 0.82) } else { white },
            text: if dark { mix(white, accent, 0.06) } else { mix(black, accent, 0.18) },
            muted: if dark { mix(rgb(0xB4B8BC), accent, 0.15) } else { mix(rgb(0x53585E), accent, 0.15) },
            card: if dark { alpha(mix(base, white, 0.18), 0.6) } else { p.card },
            panel: if dark { alpha(mix(base, white, 0.14), 0.6) } else { p.panel },
            solid: if dark { mix(base, white, 0.11) } else { mix(white, base, 0.3) },
            mine_muted: mix(white, rgb(all[1][0]), 0.35),
            theirs: if dark { mix(base, white, 0.12) } else { white },
            ..p
        };
    }
    if !glass {
        p.panel = p.solid;
        p.edge = alpha(p.edge, 0.);
    }
    p
}

pub fn alpha(mut c: Rgba, a: f32) -> Rgba {
    c.a = a;
    c
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: 1. }
}

/// A see-through panel with a bright rim. It is not used on single rows.
pub fn glass(p: &Palette) -> Div {
    div().bg(p.panel).border_1().border_color(p.edge)
}

pub fn icon(name: &str, color: impl Into<Hsla>, size: f32) -> Svg {
    svg().path(format!("icons/{name}.svg")).size(px(size)).flex_none().text_color(color)
}

pub fn art(name: &str, size: f32) -> Img {
    img(SharedString::from(format!("art/{name}.webp"))).size(px(size)).flex_none().object_fit(ObjectFit::Contain)
}

/// Picture colours are dark enough for a white letter in both looks.
pub fn face_color(id: i64) -> Rgba {
    rgb([0xB04E3B, 0x27707E, 0x6A5799, 0x37714C, 0x8E5B1F, 0x3A5B9C][id.rem_euclid(6) as usize])
}

pub fn face(p: &Palette, id: i64, name: &str, avatar: Option<&str>, size: f32, online: bool) -> Div {
    let picture = match avatar {
        Some(path) => img(std::path::PathBuf::from(path)).size(px(size)).rounded_full().object_fit(ObjectFit::Cover).into_any_element(),
        None => div()
            .size(px(size))
            .rounded_full()
            .bg(face_color(id))
            .flex()
            .items_center()
            .justify_center()
            .text_color(white())
            .text_size(px(size * 0.38))
            .font_weight(FontWeight::SEMIBOLD)
            .map(|d| match name.trim().chars().next().filter(|c| c.is_alphanumeric()) {
                Some(c) => d.child(c.to_uppercase().to_string()),
                // A bare phone number has no letter to show.
                None => d.child(icon("user", rgb(0xFFFFFF), size * 0.46)),
            })
            .into_any_element(),
    };
    div().relative().flex_none().size(px(size)).child(picture).when(online, |d| {
        d.child(
            div()
                .absolute()
                .bottom_0()
                .right_0()
                .size(px(13.))
                .rounded_full()
                .border_2()
                .border_color(p.solid)
                .bg(if p.dark { rgb(0x62D6A0) } else { rgb(0x158A57) }),
        )
    })
}

/// For light and dark looks. No amber here: that one means unread.
const INKS: [(u32, u32, &str); 8] = [
    (0x0B5FD0, 0x8CC2FF, "Blue"),
    (0xA32A66, 0xFFA3CB, "Pink"),
    (0x2C6B35, 0x97DB9C, "Green"),
    (0x6B3EB0, 0xCDB0FF, "Violet"),
    (0x00685F, 0x7FDDD1, "Teal"),
    (0xA8401C, 0xFFAD8C, "Red"),
    (0x7A4F2A, 0xDDBB9A, "Brown"),
    (0x47525F, 0xC1CBD8, "Grey"),
];
pub const INK_NAMES: [&str; 8] = [INKS[0].2, INKS[1].2, INKS[2].2, INKS[3].2, INKS[4].2, INKS[5].2, INKS[6].2, INKS[7].2];

pub fn tag_ink(p: &Palette, color: u8) -> Rgba {
    let (light, dark, _) = INKS[color as usize % INKS.len()];
    rgb(if p.dark { dark } else { light })
}

/// Goes a little past its goal and settles.
pub fn over(t: f32) -> f32 {
    let t = t - 1.;
    1. + 2.2 * t * t * t + 1.2 * t * t
}

pub fn out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// Slides up into its place while it appears. Runs once for every new element with this id.
pub fn arrive<E: IntoElement + Styled + 'static>(on: bool, id: impl Into<ElementId>, wait: f32, el: E) -> AnyElement {
    if !on {
        return el.into_any_element();
    }
    let wait = wait.min(0.3);
    let long = 0.26 + wait;
    el.with_animation(id, Animation::new(Duration::from_secs_f32(long)), move |e, t| {
        let t = out(((t * long - wait) / 0.26).clamp(0., 1.));
        e.opacity(t).top(px((1. - t) * 14.))
    })
    .into_any_element()
}

/// Three dots that jump one after the other.
pub fn dots(on: bool, id: impl Into<ElementId>, color: Rgba) -> AnyElement {
    let dot = move |lift: f32| div().relative().top(px(-lift)).size(px(4.)).rounded_full().bg(color);
    let row = div().flex().items_center().gap(px(3.)).flex_none();
    if !on {
        return row.children([dot(0.), dot(0.), dot(0.)]).into_any_element();
    }
    row.with_animation(id, Animation::new(Duration::from_millis(1000)).repeat(), move |d, t| {
        d.children([0., 0.15, 0.3].map(|late| dot(((t - late).rem_euclid(1.) * 2. * PI).sin().max(0.) * 4.)))
    })
    .into_any_element()
}

/// Anything that can be clicked. In driver builds it can also be found by its name.
#[cfg(not(feature = "driver"))]
pub type Tap = Stateful<Div>;
#[cfg(feature = "driver")]
pub type Tap = gpui_kit::base::test_support::Observed<Stateful<Div>>;

pub fn tappable(d: Stateful<Div>) -> Tap {
    #[cfg(feature = "driver")]
    let d = {
        use gpui_kit::base::TestSupportExt;
        d.test_support()
    };
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn light(c: Rgba) -> f32 {
        let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_theme_can_be_read() {
        for (theme, _) in THEMES {
            for dark in [false, true] {
                let p = palette(theme, dark, false);
                for (what, a, b) in [
                    ("text", p.text, p.solid),
                    ("muted", p.muted, p.solid),
                    ("accent", p.accent, p.solid),
                    ("button", p.on_accent, p.accent),
                    ("mine", rgb(0xFFFFFF), p.mine),
                    ("mine muted", p.mine_muted, p.mine),
                    ("theirs", p.muted, p.theirs),
                ] {
                    assert!(contrast(a, b) >= 4.4, "{theme} dark={dark} {what}: {:.2}", contrast(a, b));
                }
            }
        }
    }

    #[test]
    fn overshoot_lands_on_its_goal() {
        assert!((over(1.) - 1.).abs() < 1e-6 && over(0.).abs() < 1e-6);
        assert!(over(0.7) > 1.);
    }
}
