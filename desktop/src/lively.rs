//! What moves in a chat: stickers and emoji, what a reaction sets off, and the dust over hidden words.

use crate::part::{PLACES, Place};
use crate::style::*;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use telelink_core::{Sticker, StickerShelf};

/// Pictures a second. More would only cost power.
const RATE: u32 = 30;
/// So much memory the films may take; those not seen for the longest time go first.
const MOST: usize = 170 << 20;
/// How many films are drawn at the same time.
const LANES: usize = 3;
/// How long hidden words take to appear.
pub const UNCOVER: f32 = 0.75;

/// One film in one size and colour.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    path: String,
    edge: u32,
    tone: u8,
    still: bool,
    /// Only a soft shadow of the picture, for what is hidden.
    soft: bool,
    /// The other way round, for messages on the left.
    flip: bool,
    ink: Option<u32>,
}

pub struct Reel {
    image: Arc<RenderImage>,
    count: usize,
    delay: u32,
    bytes: usize,
    /// Width and height, the longer one is 1.
    shape: (f32, f32),
    used: Cell<Instant>,
}

enum Slot {
    Coming,
    Nothing,
    Here(Rc<Reel>),
}

/// An effect that plays once.
struct Show {
    message: i64,
    key: String,
    art: Sticker,
    full: bool,
    since: Instant,
    began: Cell<Option<Instant>>,
    over: Cell<bool>,
}

pub struct Lively {
    films: RefCell<HashMap<Key, Slot>>,
    wanted: RefCell<Vec<Key>>,
    busy: usize,
    /// The part of the window that is being drawn.
    pub place: Cell<Place>,
    /// How many pictures a second each part needs, because something in it moves.
    moves: [Cell<u32>; PLACES],
    ticking: [bool; PLACES],
    start: Instant,
    shows: Vec<Show>,
    /// Hidden words and pictures that are being uncovered: since when, and where they were clicked.
    pub bare: HashMap<(i64, i64), (Instant, Point<Pixels>)>,
    /// When a die was first seen, by message. It rolls once.
    rolled: RefCell<HashMap<i64, Instant>>,
    /// Messages whose reactions were asked for.
    pub asked: RefCell<HashSet<(i64, i64)>>,
    /// The stickers of this account, kept until something about them changes: there may be thousands.
    pub shelf: Option<Rc<StickerShelf>>,
    pub all: Option<Rc<Vec<Sticker>>>,
}

impl Default for Lively {
    fn default() -> Self {
        Self {
            films: Default::default(), wanted: Default::default(), busy: 0, place: Cell::new(Place::Whole), moves: Default::default(), ticking: Default::default(), start: Instant::now(),
            shows: vec![], bare: HashMap::new(), rolled: Default::default(), asked: Default::default(), shelf: None, all: None,
        }
    }
}

/// Draws a film, away from the window's thread.
fn make(key: &Key) -> Option<(Vec<image::Frame>, u32)> {
    let (frames, wide, high, delay) = if key.path.ends_with(".tgs") || key.path.ends_with(".webm") {
        let f = telelink_core::film(key.path.clone(), key.edge, if key.still { 1 } else { RATE }, false, key.tone)?;
        let (w, h) = (f.width, f.height);
        (if key.still { f.frames.into_iter().take(1).collect() } else { f.frames }, w, h, f.delay)
    } else {
        let i = image::open(&key.path).ok()?;
        // A few points, drawn large again.
        let i = if key.soft { i.thumbnail(12, 12).resize(key.edge, key.edge, image::imageops::FilterType::CatmullRom) } else { i.thumbnail(key.edge, key.edge) }.into_rgba8();
        let (w, h) = i.dimensions();
        (vec![i.into_raw()], w, h, 0)
    };
    let frames = frames.into_iter().filter_map(|mut f| {
        for p in f.as_chunks_mut::<4>().0 {
            match key.ink {
                // Without colours of its own it takes the one of the text.
                Some(c) => (p[0], p[1], p[2]) = (c as u8, (c >> 8) as u8, (c >> 16) as u8),
                None => p.swap(0, 2),
            }
        }
        let mut i = image::RgbaImage::from_raw(wide, high, f)?;
        if key.flip {
            image::imageops::flip_horizontal_in_place(&mut i);
        }
        Some(image::Frame::new(i))
    });
    Some((frames.collect::<Vec<_>>(), delay.max(1))).filter(|f| !f.0.is_empty())
}

/// Always the same for the same number, and spread evenly.
fn noise(n: u32) -> f32 {
    let n = (n ^ 0x5bd1_e995).wrapping_mul(0x9E37_79B1);
    let n = (n ^ n >> 15).wrapping_mul(0x85EB_CA77);
    ((n ^ n >> 13) & 0xffff) as f32 / 65_536.
}

/// Telegram's dust: fine grains that drift, glow and fade. While it is uncovered they fly away from the click.
#[derive(Clone, Copy)]
pub struct Dust {
    pub ink: Rgba,
    /// Seconds since anything.
    pub time: f32,
    pub away: Option<(Point<Pixels>, f32)>,
    /// Square pixels for each grain.
    pub thin: f32,
}

impl Dust {
    pub fn paint(&self, areas: &[Bounds<Pixels>], window: &mut Window) {
        for (n, area) in areas.iter().enumerate() {
            let (w, h) = (f32::from(area.size.width), f32::from(area.size.height));
            let far = self.away.map_or(1., |(from, _)| {
                let side = |a: f32, b: f32, at: f32| (at - a).abs().max((at - b).abs());
                let (x, y) = (f32::from(area.origin.x), f32::from(area.origin.y));
                side(x, x + w, from.x.into()).hypot(side(y, y + h, from.y.into())).max(1.)
            });
            for i in 0..((w * h / self.thin) as u32).min(1500) {
                let of = |k: u32| noise(i * 7 + k + n as u32 * 7919);
                let life = 0.9 + 1.1 * of(0);
                let u = (self.time / life + of(1)).fract();
                let (turn, reach) = (of(2) * std::f32::consts::TAU, 3. + 5. * of(3));
                let mut x = f32::from(area.origin.x) + of(4) * w + turn.cos() * reach * (u - 0.5);
                let mut y = f32::from(area.origin.y) + of(5) * h + turn.sin() * reach * (u - 0.5) * 0.7;
                let mut glow = (u * std::f32::consts::PI).sin();
                if let Some((from, t)) = self.away {
                    let (dx, dy) = (x - f32::from(from.x), y - f32::from(from.y));
                    let d = dx.hypot(dy).max(1.);
                    // The wave starts at the click and takes the grains with it.
                    let gone = ((t * 1.5 - d / far * 0.9) / 0.6).clamp(0., 1.);
                    x += dx / d * gone * (14. + 26. * of(6));
                    y += dy / d * gone * (8. + 18. * of(6)) - gone * 5.;
                    glow *= 1. - gone;
                }
                if glow > 0.06 {
                    let side = if of(6) > 0.72 { 1.7 } else { 1.1 };
                    window.paint_quad(fill(Bounds::new(point(px(x), px(y)), size(px(side), px(side))), alpha(self.ink, glow * 0.95)).corner_radii(px(side / 2.)));
                }
            }
        }
    }
}

/// Where a part of a laid out text stands, one area for each line.
pub fn areas(layout: &TextLayout, text: &str, part: Range<usize>) -> Vec<Bounds<Pixels>> {
    let high = layout.line_height();
    let mut out: Vec<Bounds<Pixels>> = Vec::new();
    let mut before: Option<Point<Pixels>> = None;
    for (i, c) in text[part.clone()].char_indices() {
        let (Some(a), b) = (layout.position_for_index(part.start + i), layout.position_for_index(part.start + i + c.len_utf8())) else { break };
        // The last letter of a line ends where the next line begins, so its width is a guess.
        let wide = b.filter(|b| b.y == a.y && b.x > a.x).map_or(if c.is_whitespace() { px(0.) } else { high * 0.4 }, |b| b.x - a.x);
        match out.last_mut().filter(|_| before.is_some_and(|b| b.y == a.y)) {
            Some(line) => line.size.width = a.x + wide - line.origin.x,
            None => out.push(Bounds::new(point(a.x, a.y + high * 0.14), size(wide, high * 0.72))),
        }
        before = Some(a);
    }
    out
}

/// The next size that is large enough, so few sizes are drawn.
fn edge(wide: f32) -> u32 {
    [40, 64, 100, 180, 270, 400].into_iter().find(|e| *e as f32 >= wide * 1.4).unwrap_or(400)
}

impl TeleLink {
    pub fn seconds(&self) -> f32 {
        self.live.start.elapsed().as_secs_f32()
    }

    /// Says that the window has to be drawn again soon.
    pub fn stir(&self) {
        self.live.moves[self.live.place.get() as usize].set(RATE);
    }

    /// A finished film, or nothing while it is being drawn.
    pub fn reel(&self, art: &Sticker, wide: f32, moving: bool, ink: Rgba) -> Option<Rc<Reel>> {
        self.reel_to(art, wide, moving, ink, false)
    }

    fn reel_to(&self, art: &Sticker, wide: f32, moving: bool, ink: Rgba, flip: bool) -> Option<Rc<Reel>> {
        let c = |v: f32| (v * 255.) as u32;
        let ink = art.plain.then(|| c(ink.r) << 16 | c(ink.g) << 8 | c(ink.b));
        self.film_of(Key { path: art.path.clone()?, edge: edge(wide), tone: art.tone, still: !moving || !self.motion, soft: false, flip, ink })
    }

    fn film_of(&self, key: Key) -> Option<Rc<Reel>> {
        let mut films = self.live.films.borrow_mut();
        match films.get(&key) {
            Some(Slot::Here(r)) => {
                r.used.set(Instant::now());
                Some(r.clone())
            }
            Some(_) => None,
            None => {
                self.live.wanted.borrow_mut().push(key.clone());
                films.insert(key, Slot::Coming);
                None
            }
        }
    }

    /// Which picture of a film it is time for. One that plays once stays at its end.
    fn frame_now(&self, reel: &Reel, once: Option<Instant>) -> usize {
        if reel.count < 2 {
            return 0;
        }
        let gone = once.unwrap_or(self.live.start).elapsed().as_millis() as usize / reel.delay as usize;
        if once.is_none() {
            self.stir();
            return gone % reel.count;
        }
        if gone < reel.count {
            self.stir();
        }
        gone.min(reel.count - 1)
    }

    pub fn film_view(&self, reel: &Rc<Reel>, wide: f32, once: Option<Instant>) -> AnyElement {
        let at = self.frame_now(reel, once);
        let (image, (w, h)) = (reel.image.clone(), reel.shape);
        canvas(|_, _, _| (), move |b, _, window, _| {
            let _ = window.paint_image(b, b, Corners::default(), image, at, false);
        })
        .w(px(wide * w))
        .h(px(wide * h))
        .flex_none()
        .into_any_element()
    }

    /// A picture that is hidden: its colours without anything to recognise, and dust over them.
    pub fn veiled(&self, picture: Option<&str>, round: Pixels, bared: f32, from: Option<Point<Pixels>>) -> AnyElement {
        let soft = picture.and_then(|f| self.film_of(Key { path: f.into(), edge: 96, tone: 0, still: true, soft: true, flip: false, ink: None }));
        if self.motion {
            self.stir();
        }
        let dust = Dust { ink: rgb(0xFFFFFF), time: if self.motion { self.seconds() } else { 0.4 }, away: from.map(|f| (f, bared)), thin: 26. };
        div()
            .absolute()
            .inset_0()
            .child(div().absolute().inset_0().opacity(1. - bared).rounded(round).bg(rgb(0x5B6470)).children(soft.map(|r| {
                let image = r.image.clone();
                canvas(|_, _, _| (), move |b, _, window, _| drop(window.paint_image(b, b, Corners::all(round), image, 0, false))).size_full()
            })))
            .child(canvas(|_, _, _| (), move |b, _, window, _| dust.paint(&[b], window)).absolute().inset_0().size_full())
            .into_any_element()
    }

    /// When the film of a message began that plays only once. In older messages it is over.
    pub fn since(&self, message: i64) -> Instant {
        let now = Instant::now();
        *self.live.rolled.borrow_mut().entry(message).or_insert_with(|| if message > self.known { now } else { now.checked_sub(Duration::from_secs(60)).unwrap_or(now) })
    }

    /// When a large emoji began to move. It does so once when it is first seen, and again with every click.
    pub fn moved(&self, message: i64) -> Instant {
        *self.live.rolled.borrow_mut().entry(message).or_insert_with(Instant::now)
    }

    pub fn move_again(&self, message: i64) {
        self.live.rolled.borrow_mut().insert(message, Instant::now());
        self.stir();
    }

    /// Paints one picture into a text, after the text is laid out.
    pub fn inline(&self, reel: &Rc<Reel>) -> impl Fn(Bounds<Pixels>, &mut Window) + 'static {
        let (at, image) = (self.frame_now(reel, None), reel.image.clone());
        move |b, window| drop(window.paint_image(b, b, Corners::default(), image.clone(), at, false))
    }

    /// Telegram's picture of an emoji, or of the custom one with this number.
    pub fn art_of(&self, key: &str) -> Option<Sticker> {
        if !self.style.art && key.parse::<i64>().is_err() {
            return None;
        }
        self.engine.as_ref()?.art(key.to_owned())
    }

    /// An emoji in a box of this size. Until Telegram's picture is here, the computer's own stands in.
    pub fn emoji(&self, key: &str, plain: &str, wide: f32, moving: bool, ink: Rgba) -> AnyElement {
        let reel = self.art_of(key).and_then(|a| self.reel(&a, wide, moving && self.style.play, ink));
        let shell = div().size(px(wide)).flex_none().flex().items_center().justify_center();
        match reel {
            Some(r) => shell.child(self.film_view(&r, wide, None)).into_any_element(),
            None => shell.text_size(px(wide * 0.8)).line_height(px(wide)).child(plain.to_owned()).into_any_element(),
        }
    }

    /// What stands behind a name: checked by Telegram, a custom emoji, or the star of Premium.
    pub fn badges(&self, verified: bool, premium: bool, status: i64, wide: f32) -> Option<Div> {
        self.badges_on(&self.p, verified, premium, status, wide)
    }

    pub fn badges_on(&self, p: &Palette, verified: bool, premium: bool, status: i64, wide: f32) -> Option<Div> {
        let bright = p.chosen.filter(|c| c.1 == p.accent).map(|c| c.1);
        let own = (status != 0).then(|| self.art_of(&status.to_string())).flatten().and_then(|a| self.reel(&a, wide + 3., self.style.play, p.accent));
        (verified || premium || own.is_some()).then(|| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(3.))
                .when(verified, |d| d.child(icon("seal-check-fill", bright.unwrap_or(if p.dark { rgb(0x9B8CFF) } else { rgb(0x6A55E0) }), wide)))
                .map(|d| match own {
                    Some(r) => d.child(self.film_view(&r, wide + 3., None)),
                    None if premium => d.child(icon("star-fill", if p.dark { rgb(0xC79BFF) } else { rgb(0x8A4FD8) }, wide)),
                    None => d,
                })
        })
    }

    pub fn badges_of(&self, id: i64, wide: f32) -> Option<Div> {
        let who = self.engine.as_ref()?.person(id);
        self.badges(who.verified, who.premium, who.status, wide)
    }

    /// One line with hidden words, which the core marks with "▒".
    pub fn hushed(&self, text: &str, ink: Rgba) -> AnyElement {
        if !text.contains('▒') {
            return SharedString::from(text.to_owned()).into_any_element();
        }
        let shown: SharedString = text.replace('▒', "0").into();
        let mut parts: Vec<Range<usize>> = Vec::new();
        let mut at = 0;
        for c in text.chars() {
            // "0" is one byte long, whatever stood there before.
            let long = if c == '▒' { 1 } else { c.len_utf8() };
            if c == '▒' {
                match parts.last_mut().filter(|p| p.end == at) {
                    Some(p) => p.end += 1,
                    None => parts.push(at..at + 1),
                }
            }
            at += long;
        }
        let gone = HighlightStyle { fade_out: Some(1.), ..Default::default() };
        let words = StyledText::new(shown.clone()).with_highlights(parts.iter().map(|p| (p.clone(), gone)));
        let layout = words.layout().clone();
        div().relative().min_w_0().truncate().child(words).child(self.dust_over(layout, shown, parts, ink, None)).into_any_element()
    }

    /// Dust over parts of a text. It has to come after the text in the same box.
    pub fn dust_over(&self, layout: TextLayout, text: SharedString, parts: Vec<Range<usize>>, ink: Rgba, away: Option<(Point<Pixels>, f32)>) -> AnyElement {
        if self.motion {
            self.stir();
        }
        let dust = Dust { ink, time: if self.motion { self.seconds() } else { 0.4 }, away, thin: 5.5 };
        canvas(|_, _, _| (), move |_, _, window, _| parts.iter().for_each(|p| dust.paint(&areas(&layout, &text, p.clone()), window))).absolute().inset_0().size_full().into_any_element()
    }

    /// How far hidden words or a picture are uncovered: 0 when hidden, 1 when nothing covers them any more.
    pub fn uncovered(&self, chat: i64, message: i64) -> (f32, Option<Point<Pixels>>) {
        if !self.x.bared.contains(&(chat, message)) {
            return (0., None);
        }
        match self.live.bare.get(&(chat, message)) {
            Some((since, from)) if self.motion && since.elapsed().as_secs_f32() < UNCOVER => {
                self.stir();
                (since.elapsed().as_secs_f32() / UNCOVER, Some(*from))
            }
            _ => (1., None),
        }
    }

    pub fn uncover(&mut self, chat: i64, message: i64, window: &Window) {
        self.x.bared.insert((chat, message));
        self.live.bare.insert((chat, message), (Instant::now(), window.mouse_position()));
    }

    // Effects

    pub fn show_effect(&mut self, message: i64, key: String, art: Sticker, full: bool) {
        // What bursts out of an emoji can come again before the last one is over.
        let burst = !full && key.is_empty();
        if !self.motion || (full && !self.on("effects")) || !burst && self.live.shows.iter().any(|s| s.message == message && s.key == key && s.full == full) {
            return;
        }
        // Telegram's own effect takes the place of the small one made here.
        self.bursts.retain(|b| b.1 != message);
        if self.live.shows.len() < 6 {
            self.live.shows.push(Show { message, key, art, full, since: Instant::now(), began: Cell::new(None), over: Cell::new(false) });
        }
    }

    fn show_view(&self, s: &Show, wide: f32, flip: bool) -> Option<(AnyElement, f32)> {
        self.stir();
        let Some(reel) = self.reel_to(&s.art, wide, true, self.p.accent, flip) else {
            s.over.set(s.since.elapsed() > Duration::from_secs(6));
            return None;
        };
        let began = s.began.get().unwrap_or_else(|| {
            s.began.set(Some(Instant::now()));
            Instant::now()
        });
        let part = began.elapsed().as_millis() as f32 / (reel.delay as usize * reel.count) as f32;
        s.over.set(part >= 1.);
        (part < 1.).then(|| (self.film_view(&reel, wide, Some(began)), part))
    }

    /// What plays around the reaction with this key, laid over its middle.
    pub fn at_reaction(&self, message: i64, key: &str) -> Vec<AnyElement> {
        const WIDE: f32 = 150.;
        let all = self.live.shows.iter().filter(|s| !s.full && s.message == message && s.key == key);
        all.filter_map(|s| self.show_view(s, WIDE, false)).map(|(v, _)| deferred(div().absolute().left(px(19. - WIDE / 2.)).top(px(13. - WIDE / 2.)).child(v)).into_any_element()).collect()
    }

    /// What bursts out of a large emoji or a sticker, which is as wide as `box_` says and stands at the right for own messages.
    pub fn at_message(&self, message: i64, own: bool, wide: f32, high: f32) -> Vec<AnyElement> {
        let all = self.live.shows.iter().filter(|s| !s.full && s.message == message && s.key.is_empty());
        all.filter_map(|s| {
            // The sizes and places Telegram draws them for.
            let (big, past) = if s.art.premium { (wide * 1.49, wide * 0.12) } else { (wide * 3., wide * 0.075) };
            let (view, _) = self.show_view(s, big, !own)?;
            let at = div().absolute().top(px((high - big) / 2.));
            Some(deferred(if own { at.right(px(-past)) } else { at.left(px(-past)) }.child(view)).into_any_element())
        }).collect()
    }

    /// Effects over the whole window. Nothing here takes a click.
    pub fn over_all(&self, window: &Window) -> Vec<AnyElement> {
        let room = window.viewport_size();
        let wide = f32::from(room.width.min(room.height)) * 0.96;
        self.live.shows.iter().filter(|s| s.full).filter_map(|s| {
            let (view, t) = self.show_view(s, wide, false)?;
            // The emoji itself comes up in the middle and goes again.
            let middle = (!s.key.is_empty()).then(|| {
                let grown = over((t * 5.).min(1.)) * (1. - ((t - 0.8) * 5.).clamp(0., 1.));
                div().absolute().inset_0().flex().items_center().justify_center().child(self.emoji(&s.key, &s.key, 150. * grown.max(0.01), true, self.p.accent))
            });
            Some(div().absolute().inset_0().flex().items_center().justify_center().child(view).children(middle.filter(|_| t < 0.99)).into_any_element())
        }).collect()
    }

    /// Where something that repeats itself is now, from 0 to 1, and a promise to draw it again in time.
    pub fn phase(&self, seconds: f32, rate: u32) -> f32 {
        let moves = &self.live.moves[self.live.place.get() as usize];
        moves.set(moves.get().max(rate));
        (self.live.start.elapsed().as_secs_f32() / seconds).fract()
    }

    /// Runs after every drawing: starts films that were missing, forgets old ones, and plans the next drawing.
    pub fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.live.shows.retain(|s| !s.over.get());
        self.live.bare.retain(|_, (since, _)| since.elapsed().as_secs_f32() < UNCOVER);
        while self.live.busy < LANES {
            // The ones asked for last are most likely still on the screen.
            let Some(key) = self.live.wanted.borrow_mut().pop() else { break };
            self.live.busy += 1;
            let drawn = cx.background_executor().spawn({
                let key = key.clone();
                async move { make(&key) }
            });
            cx.spawn(async move |this, cx| {
                let film = drawn.await;
                let _ = this.update(cx, |this, cx| {
                    this.live.busy -= 1;
                    let slot = film.map_or(Slot::Nothing, |(frames, delay)| {
                        let (w, h) = frames[0].buffer().dimensions();
                        let (count, long) = (frames.len(), w.max(h) as f32);
                        let bytes = count * (w * h * 4) as usize;
                        Slot::Here(Rc::new(Reel { image: Arc::new(RenderImage::new(frames)), count, delay, bytes, shape: (w as f32 / long, h as f32 / long), used: Cell::new(Instant::now()) }))
                    });
                    this.live.films.borrow_mut().insert(key, slot);
                    this.thin_out(cx);
                    cx.notify();
                });
            })
            .detach();
        }
        let awake = window.is_window_active() || !self.live.shows.is_empty();
        for place in [Place::Whole, Place::Side, Place::Chat, Place::Over] {
            let at = place as usize;
            let rate = self.live.moves[at].replace(0);
            if rate == 0 || self.live.ticking[at] || !awake {
                continue;
            }
            self.live.ticking[at] = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(1000 / u64::from(rate))).await;
                let _ = this.update(cx, |this, cx| {
                    this.live.ticking[at] = false;
                    this.parts.again(place, cx);
                });
            })
            .detach();
        }
    }

    fn thin_out(&mut self, cx: &mut Context<Self>) {
        let mut films = self.live.films.borrow_mut();
        let mut all: Vec<(Key, Instant, usize)> = films.iter().filter_map(|(k, s)| if let Slot::Here(r) = s { Some((k.clone(), r.used.get(), r.bytes)) } else { None }).collect();
        let mut sum: usize = all.iter().map(|a| a.2).sum();
        all.sort_by_key(|a| a.1);
        for (key, used, bytes) in all {
            if sum <= MOST || used.elapsed() < Duration::from_millis(500) {
                break;
            }
            sum -= bytes;
            if let Some(Slot::Here(r)) = films.remove(&key) {
                cx.drop_image(r.image.clone(), None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn grains_are_spread_evenly() {
        let all: Vec<f32> = (0..4000).map(noise).collect();
        for part in 0..10 {
            let n = all.iter().filter(|v| (**v * 10.) as usize == part).count();
            assert!((300..500).contains(&n), "{part}: {n}");
        }
        assert_eq!(noise(12), noise(12));
    }

    #[test]
    fn pictures_take_the_colour_of_the_text() {
        let path = std::env::temp_dir().join("telelink-lively.png");
        image::RgbaImage::from_pixel(10, 5, image::Rgba([10, 20, 30, 200])).save(&path).unwrap();
        let of = |ink| make(&Key { path: path.to_string_lossy().into_owned(), edge: 40, tone: 0, still: true, soft: false, flip: false, ink }).unwrap().0[0].buffer().get_pixel(1, 1).0;
        assert_eq!((of(None), of(Some(0xFF8000))), ([30, 20, 10, 200], [0, 0x80, 0xFF, 200]));
        let _ = std::fs::remove_file(path);
    }
}
