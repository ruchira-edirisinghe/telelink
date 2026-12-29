//! Colours, glass and small movements, the same as on the phone.

use gpui_kit::prelude::*;
use gpui_kit::*;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;
use telelink_core::{Colors, plain_theme};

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
    pub card: Rgba,
    pub solid: Rgba,
    /// The user's own bubbles run from this colour at the top to `mine_to`.
    pub mine: Rgba,
    pub mine_to: Rgba,
    pub on_mine: Rgba,
    pub mine_muted: Rgba,
    pub aura: [Rgba; 5],
    pub read: Rgba,
    pub theirs: Rgba,
    pub danger: Rgba,
    /// The open chat in the list, and its text. Most themes only tint it.
    pub chosen: Option<(Rgba, Rgba)>,
    pub unread: Rgba,
    pub on_unread: Rgba,
    /// The same in a muted chat, if the theme has a colour for it.
    pub quiet: Option<Rgba>,
}

/// Amber means unread and nothing else. The themes that look just like Telegram have its own colour for that.
pub const UNREAD: u32 = 0xFFB534;
pub const ON_UNREAD: u32 = 0x2B1A00;
/// Green next to a picture means online.
pub const ONLINE: u32 = 0x31B057;

impl Palette {
    /// The core decides the colours, so every theme looks the same on the phone.
    pub fn of(c: &Colors, glass: bool) -> Self {
        let more = c.official;
        let (white, base, solid) = (rgb(0xFFFFFF), rgb(c.base), rgb(c.solid));
        Self {
            dark: c.dark,
            base,
            sea: rgb(c.sea),
            sand: rgb(c.sand),
            text: rgb(c.text),
            muted: rgb(c.muted),
            accent: rgb(c.accent),
            on_accent: rgb(c.on_accent),
            panel: if let Some(o) = more { if glass { alpha(rgb(o.panel), 0.96) } else { rgb(o.panel) } } else if !glass { mix(solid, base, if c.dark { 0.35 } else { 0.5 }) } else if c.dark { alpha(mix(base, white, 0.075), 0.9) } else { alpha(mix(base, white, 0.45), 0.88) },
            card: if let Some(o) = more { rgb(o.card) } else if c.dark { mix(base, white, 0.15) } else { white },
            solid,
            mine: rgb(c.mine),
            mine_to: rgb(c.mine_to),
            on_mine: rgb(c.on_mine),
            mine_muted: rgb(c.mine_muted),
            aura: std::array::from_fn(|i| rgb(c.aura.get(i).copied().unwrap_or(c.accent))),
            read: rgb(c.read),
            theirs: rgb(c.theirs),
            danger: rgb(c.danger),
            chosen: more.map(|o| (rgb(o.chosen), rgb(o.on_chosen))),
            unread: rgb(more.map_or(UNREAD, |o| o.badge)),
            on_unread: rgb(more.map_or(ON_UNREAD, |o| o.on_badge)),
            quiet: more.map(|o| rgb(o.quiet)),
        }
    }

    /// For what is written on the open chat in the list.
    pub fn on_chosen(self) -> Self {
        let Some((fill, ink)) = self.chosen else { return self };
        let soft = mix(ink, fill, 0.18);
        Self { text: ink, muted: soft, accent: ink, danger: ink, unread: ink, on_unread: fill, quiet: Some(mix(fill, ink, 0.3)), ..self }
    }

    /// What the user's own bubbles are filled with.
    pub fn own(&self) -> Background {
        if self.mine == self.mine_to { self.mine.into() } else { linear_gradient(180., linear_color_stop(self.mine, 0.), linear_color_stop(self.mine_to, 1.)) }
    }
}

/// A theme that needs no account.
pub fn palette(theme: &str, dark: bool, glass: bool) -> Palette {
    Palette::of(&plain_theme(theme.into(), dark).colors, glass)
}

pub fn alpha(mut c: Rgba, a: f32) -> Rgba {
    c.a = a;
    c
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: 1. }
}

fn shade(color: Hsla, y: f32, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow { color, offset: point(px(0.), px(y)), blur_radius: px(blur), spread_radius: px(spread), inset: false }
}

/// What lies on something else shows it with a soft shadow, not with a line around it.
pub fn resting(p: &Palette) -> Vec<BoxShadow> {
    if p.dark { vec![shade(hsla(0., 0., 0., 0.22), 1., 3., 0.)] } else { vec![shade(hsla(0.6, 0.3, 0.2, 0.07), 1., 2., 0.), shade(hsla(0.6, 0.3, 0.2, 0.06), 3., 10., -2.)] }
}

/// The same for what floats higher: bars, panels and popups.
pub fn lifted(p: &Palette) -> Vec<BoxShadow> {
    let deep = if p.dark { 0.42 } else { 0.16 };
    vec![shade(hsla(0.6, 0.3, 0.1, deep), 8., 28., -6.), shade(hsla(0.6, 0.3, 0.1, deep * 0.45), 2., 6., -1.)]
}

/// A see-through panel. It is not used on single rows.
pub fn glass(p: &Palette) -> Div {
    div().bg(p.panel)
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

/// The user's own number. Their chat with themselves has a bookmark instead of their picture.
pub static ME: AtomicI64 = AtomicI64::new(0);

pub fn face(p: &Palette, id: i64, name: &str, avatar: Option<&str>, size: f32, online: bool) -> Div {
    let picture = match avatar {
        _ if name == "Saved messages" && id == ME.load(Ordering::Relaxed) => div()
            .size(px(size))
            .rounded_full()
            .bg(linear_gradient(180., linear_color_stop(rgb(0x5AB2F2), 0.), linear_color_stop(rgb(0x2E86D3), 1.)))
            .flex()
            .items_center()
            .justify_center()
            .child(icon("bookmark-simple-fill", rgb(0xFFFFFF), size * 0.5))
            .into_any_element(),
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
                .size(px((size * 0.31).clamp(12., 24.)))
                .rounded_full()
                // The gap between the dot and the picture.
                .border(px(if size > 60. { 3.5 } else { 2.5 }))
                .border_color(p.solid)
                .bg(rgb(ONLINE)),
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

/// Everybody in a group writes their name in the colour they have on Telegram. Channels have none, so theirs comes from their number.
pub fn name_ink(p: &Palette, id: i64, accent: i32) -> Rgba {
    let at = if id > 0 { i64::from(accent) } else { id };
    // Red, orange, violet, green, teal, blue and pink there.
    tag_ink(p, [5, 6, 3, 2, 4, 0, 1][at.rem_euclid(7) as usize])
}

/// The coloured tiles behind the icons of the settings. White stands out on each of them, and none is amber.
pub fn tile(tint: u8) -> Rgba {
    rgb([0x5F6B7A, 0x2F7DE1, 0x1F8F4E, 0xD0572A, 0x7C5CD6, 0xC93F7B, 0x13868D, 0xC93C3C, 0x5F6B7A][tint.min(8) as usize])
}

/// The parts of a ring, in this order. Told apart by people who see fewer colours too.
pub fn slice(dark: bool, i: usize) -> u32 {
    let (light, night) = ([0x257DE0, 0xF47230, 0x00B894, 0x6A4CE2, 0xEE7FAC, 0x008A17], [0x338CED, 0xE76624, 0x00A888, 0x9887EF, 0xE24D8B, 0x0AAC23]);
    if dark { night[i % 6] } else { light[i % 6] }
}

/// The fonts that come with TeleLink, or the computer's own.
pub fn family(font: &str) -> &'static str {
    match font {
        "inter" => "Inter",
        "nunito" => "Nunito",
        "lora" => "Lora",
        "atkinson" => "Atkinson Hyperlegible Next",
        "system" if cfg!(windows) => "Segoe UI",
        "system" => ".SystemUIFont",
        _ => "Onest",
    }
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

    #[test]
    fn overshoot_lands_on_its_goal() {
        assert!((over(1.) - 1.).abs() < 1e-6 && over(0.).abs() < 1e-6);
        assert!(over(0.7) > 1.);
    }
}
