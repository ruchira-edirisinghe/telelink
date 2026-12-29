//! Cuts, turns, draws on and brightens a picture before it is sent. The original stays as it is.

use crate::sheet::Sheet;
use crate::style::{alpha, icon};
use crate::window::TeleLink;
use crate::{store, wall};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage, imageops};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Telegram sends pictures no larger than this.
const LARGE: u32 = 2560;
/// Enough for the screen, and quick to work on.
const SMALL: u32 = 1400;
const BAR: f32 = 230.;
const LEAST: f32 = 0.08;
const INKS: [u32; 9] = [0xFFFFFF, 0x111111, 0xFF4D4D, 0xFF9F2E, 0xFFD93B, 0x3DDC84, 0x35A7FF, 0xB46BFF, 0xFF6FB5];
const SHAPES: [(&str, f32); 6] = [("Free", 0.), ("Square", 1.), ("4:3", 4. / 3.), ("3:4", 0.75), ("16:9", 16. / 9.), ("9:16", 9. / 16.)];

// Places are parts of the turned picture's width and height, sizes are parts of its longer side.
type Spot = (f32, f32);

#[derive(Clone, PartialEq, Debug)]
struct Ink {
    color: u32,
    width: f32,
    points: Vec<Spot>,
}

#[derive(Clone, PartialEq, Debug)]
struct Word {
    text: String,
    color: u32,
    size: f32,
    at: Spot,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Cut {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

const WHOLE: Cut = Cut { left: 0., top: 0., right: 1., bottom: 1. };

#[derive(Clone, PartialEq, Debug)]
struct Work {
    turns: u8,
    flip: bool,
    cut: Cut,
    inks: Vec<Ink>,
    words: Vec<Word>,
    /// Brightness, contrast, colour and warmth, each from -1 to 1.
    tone: [f32; 4],
}

impl Default for Work {
    fn default() -> Self {
        Self { turns: 0, flip: false, cut: WHOLE, inks: vec![], words: vec![], tone: [0.; 4] }
    }
}

impl Work {
    fn moved(mut self, cut: Cut, to: impl Fn(Spot) -> Spot) -> Self {
        self.cut = cut;
        self.inks.iter_mut().for_each(|i| i.points.iter_mut().for_each(|p| *p = to(*p)));
        self.words.iter_mut().for_each(|w| w.at = to(w.at));
        self
    }

    /// A quarter to the right, with everything that was drawn.
    fn turned(self) -> Self {
        let c = self.cut;
        let mut new = self.moved(Cut { left: 1. - c.bottom, top: c.left, right: 1. - c.top, bottom: c.right }, |p| (1. - p.1, p.0));
        new.turns = (new.turns + 1) % 4;
        new
    }

    /// The picture is flipped before it is turned, so a flip afterwards turns it the other way.
    fn flipped(self) -> Self {
        let c = self.cut;
        let mut new = self.moved(Cut { left: 1. - c.right, right: 1. - c.left, ..c }, |p| (1. - p.0, p.1));
        (new.turns, new.flip) = ((4 - new.turns) % 4, !new.flip);
        new
    }
}

fn straight(from: &RgbaImage, work: &Work) -> RgbaImage {
    let flat = if work.flip { imageops::flip_horizontal(from) } else { from.clone() };
    match work.turns {
        1 => imageops::rotate90(&flat),
        2 => imageops::rotate180(&flat),
        3 => imageops::rotate270(&flat),
        _ => flat,
    }
}

/// The same sums as on the phone.
fn tone(p: &mut RgbaImage, [light, contrast, colour, warmth]: [f32; 4]) {
    if [light, contrast, colour, warmth] == [0.; 4] {
        return;
    }
    let c = 1. + contrast * 0.6;
    let plus = (1. - c) * 127.5 + light * 80.;
    let plus = [plus + warmth * 30., plus, plus - warmth * 30.];
    for p in p.pixels_mut() {
        let [r, g, b] = [p.0[0], p.0[1], p.0[2]].map(f32::from);
        let grey = r * 0.213 + g * 0.715 + b * 0.072;
        for (i, v) in [r, g, b].into_iter().enumerate() {
            p.0[i] = ((grey + (v - grey) * (1. + colour)) * c + plus[i]).clamp(0., 255.) as u8;
        }
    }
}

/// What was drawn and written, as an SVG of the picture's size.
fn drawing(work: &Work, w: f32, h: f32) -> String {
    use std::fmt::Write;
    let long = w.max(h);
    let mut out = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}">"#);
    for ink in &work.inks {
        let mut d = String::new();
        let at = |p: Spot| (p.0 * w, p.1 * h);
        for (i, p) in ink.points.iter().enumerate() {
            let (x, y) = at(*p);
            if i == 0 {
                let _ = write!(d, "M{x} {y}L{} {y}", x + 0.1);
            } else {
                let (bx, by) = at(ink.points[i - 1]);
                let _ = write!(d, "Q{bx} {by} {} {}", (bx + x) / 2., (by + y) / 2.);
            }
        }
        let _ = write!(out, r##"<path d="{d}" fill="none" stroke="#{:06x}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"/>"##, ink.color, ink.width * long);
    }
    for word in &work.words {
        let size = word.size * long;
        let lines: Vec<&str> = word.text.split('\n').collect();
        for (i, line) in lines.iter().enumerate() {
            let line = line.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            let (x, y) = (word.at.0 * w, word.at.1 * h + (i as f32 - (lines.len() - 1) as f32 / 2.) * size * 1.2 + size * 0.35);
            let mut one = |by: f32, look: String| {
                let _ = write!(out, r#"<text x="{x}" y="{}" font-family="Onest" font-weight="700" font-size="{size}" text-anchor="middle" {look}>{line}</text>"#, y + by);
            };
            one(size * 0.05, r##"fill="#000000" fill-opacity="0.4""##.into());
            one(0., format!(r##"fill="#{:06x}""##, word.color));
        }
    }
    out + "</svg>"
}

/// The finished picture. A JPEG knows no see-through parts, so white is behind it.
fn finished(from: &RgbaImage, work: &Work) -> Option<image::RgbImage> {
    use resvg::{tiny_skia, usvg};
    let mut p = straight(from, work);
    tone(&mut p, work.tone);
    let (w, h) = p.dimensions();
    let mut over = tiny_skia::Pixmap::new(w, h)?;
    if !work.inks.is_empty() || !work.words.is_empty() {
        let mut o = usvg::Options::default();
        if !work.words.is_empty() {
            let fonts = o.fontdb_mut();
            fonts.load_system_fonts();
            fonts.load_font_data(crate::font("Onest").into_owned());
        }
        let tree = usvg::Tree::from_str(&drawing(work, w as f32, h as f32), &o).ok()?;
        resvg::render(&tree, tiny_skia::Transform::identity(), &mut over.as_mut());
    }
    let mut out = image::RgbImage::new(w, h);
    for ((to, p), over) in out.pixels_mut().zip(p.pixels()).zip(over.pixels()) {
        let (a, ink) = (p.0[3] as u32, [over.red(), over.green(), over.blue()]);
        for i in 0..3 {
            let below = (p.0[i] as u32 * a + 255 * (255 - a)) / 255;
            to.0[i] = (ink[i] as u32 + below * (255 - over.alpha() as u32) / 255).min(255) as u8;
        }
    }
    let c = work.cut;
    let (x, y) = ((c.left * w as f32) as u32, (c.top * h as f32) as u32);
    let (cw, ch) = ((((c.right - c.left) * w as f32) as u32).max(1), (((c.bottom - c.top) * h as f32) as u32).max(1));
    Some(imageops::crop_imm(&out, x, y, cw.min(w - x), ch.min(h - y)).to_image())
}

fn read(path: &Path) -> Option<RgbaImage> {
    let mut from = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let way = from.orientation().ok();
    let mut p = DynamicImage::from_decoder(from).ok()?;
    if let Some(way) = way {
        p.apply_orientation(way);
    }
    Some(shrunk(p.into_rgba8(), LARGE))
}

fn shrunk(p: RgbaImage, most: u32) -> RgbaImage {
    let (w, h) = p.dimensions();
    let long = w.max(h);
    if long <= most {
        return p;
    }
    let to = |v: u32| (v as u64 * most as u64 / long as u64).max(1) as u32;
    imageops::resize(&p, to(w), to(h), imageops::FilterType::Triangle)
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Cut,
    Draw,
    Text,
    Tone,
}

/// What the pointer holds: a line that is being drawn, a word, the frame or one of its edges, or a slider.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    Pen,
    Word(usize, Spot),
    Frame { from: Spot, cut: Cut, edges: [bool; 4] },
    Bar(usize),
}

pub struct Editor {
    index: usize,
    file: PathBuf,
    full: Arc<RgbaImage>,
    small: RgbaImage,
    shown: Arc<RenderImage>,
    /// Width and height of the turned picture on the screen's copy.
    size: (f32, f32),
    work: Work,
    before: Vec<Work>,
    tool: Tool,
    shape: &'static str,
    ink: u32,
    thick: f32,
    word: usize,
    field: Entity<InputState>,
    held: Option<Held>,
    /// Where the board and the sliders are in the window.
    board: Spot,
    bars: [f32; 6],
    saving: bool,
}

impl Editor {
    fn keep(&mut self) {
        self.before.push(self.work.clone());
        if self.before.len() > 60 {
            self.before.remove(0);
        }
    }

    /// The shown part and where the whole picture lies on a board of this size: left, top, width, height.
    fn place(&self, room: Spot) -> (Cut, [f32; 4]) {
        // While cutting, the whole picture is there, otherwise only what stays of it.
        let part = if self.tool == Tool::Cut { WHOLE } else { self.work.cut };
        let (w, h) = (self.size.0 * (part.right - part.left), self.size.1 * (part.bottom - part.top));
        let by = (room.0 / w).min(room.1 / h);
        let (w, h) = (w * by, h * by);
        (part, [(room.0 - w) / 2. - part.left * self.size.0 * by, (room.1 - h) / 2. - part.top * self.size.1 * by, self.size.0 * by, self.size.1 * by])
    }

    fn spot(&self, at: Point<Pixels>, room: Spot) -> Spot {
        let [x, y, w, h] = self.place(room).1;
        ((f32::from(at.x) - self.board.0 - x) / w, (f32::from(at.y) - self.board.1 - y) / h)
    }

    fn bar(&self, i: usize) -> (f32, f32) {
        match i {
            0..4 => (self.work.tone[i], -1.),
            4 => (self.thick, 0.),
            _ => (self.work.words.get(self.word).map_or(0., |w| ((w.size - 0.02) / 0.28).clamp(0., 1.)), 0.),
        }
    }
}

impl TeleLink {
    pub fn edit_picture(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sheet::Files(all)) = &self.sheet else { return };
        let Some(file) = all.get(index).cloned() else { return };
        cx.spawn_in(window, async move |this, cx| {
            let from = file.clone();
            let made = cx
                .background_executor()
                .spawn(async move {
                    let full = read(&from)?;
                    let small = shrunk(full.clone(), SMALL);
                    Some((Arc::new(full), small.clone(), wall::picture(small)))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some((full, small, shown)) = made else { return this.tell("This picture could not be opened.", cx) };
                // The sheet may be gone by now.
                if !matches!(&this.sheet, Some(Sheet::Files(all)) if all.get(index) == Some(&file)) {
                    return;
                }
                let field = cx.new(|cx| InputState::new(window, cx).placeholder("Write something"));
                cx.subscribe_in(&field, window, |this, _, e: &InputEvent, window, cx| {
                    if matches!(e, InputEvent::PressEnter { .. }) {
                        this.add_word(window, cx);
                    }
                })
                .detach();
                let size = (small.width() as f32, small.height() as f32);
                this.x.editor = Some(Editor {
                    index, file, full, small, shown, size, field,
                    work: Work::default(),
                    before: vec![],
                    tool: Tool::Cut,
                    shape: "Free",
                    ink: INKS[2],
                    thick: 0.3,
                    word: 0,
                    held: None,
                    board: (0., 0.),
                    bars: [0.; 6],
                    saving: false,
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub fn close_editor(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.x.editor.take() {
            cx.drop_image(e.shown, None);
        }
        cx.notify();
    }

    /// Something new for the picture itself, not only for what lies on it.
    fn redraw(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = &mut self.x.editor {
            let mut p = straight(&e.small, &e.work);
            tone(&mut p, e.work.tone);
            e.size = (p.width() as f32, p.height() as f32);
            let old = std::mem::replace(&mut e.shown, wall::picture(p));
            cx.drop_image(old, None);
        }
        cx.notify();
    }

    fn work(&mut self, cx: &mut Context<Self>, change: impl FnOnce(Work) -> Work) {
        let Some(e) = &mut self.x.editor else { return };
        e.keep();
        e.work = change(e.work.clone());
        self.redraw(cx);
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = &mut self.x.editor
            && let Some(old) = e.before.pop()
        {
            e.work = old;
            self.redraw(cx);
        }
    }

    fn add_word(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = &mut self.x.editor else { return };
        let text = e.field.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        e.keep();
        let c = e.work.cut;
        e.work.words.push(Word { text, color: e.ink, size: 0.07, at: ((c.left + c.right) / 2., (c.top + c.bottom) / 2.) });
        e.word = e.work.words.len() - 1;
        e.field.update(cx, |f, cx| f.set_value("", window, cx));
        cx.notify();
    }

    fn finish_picture(&mut self, cx: &mut Context<Self>) {
        let Some(e) = &mut self.x.editor else { return };
        if e.work == Work::default() {
            return self.close_editor(cx);
        }
        if std::mem::replace(&mut e.saving, true) {
            return;
        }
        let (full, work, index, file) = (e.full.clone(), e.work.clone(), e.index, e.file.clone());
        cx.spawn(async move |this, cx| {
            let name = file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "picture".into());
            let made = cx
                .background_executor()
                .spawn(async move {
                    let p = finished(&full, &work)?;
                    let folder = store::outbox().join(format!("edited-{}", chrono::Local::now().timestamp_millis()));
                    std::fs::create_dir_all(&folder).ok()?;
                    let to = folder.join(format!("{name}.jpg"));
                    let mut out = std::io::BufWriter::new(std::fs::File::create(&to).ok()?);
                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 93).encode_image(&p).ok()?;
                    Some(to)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match (made, &mut this.sheet) {
                    (Some(to), Some(Sheet::Files(all))) if all.get(index) == Some(&file) => all[index] = to,
                    (None, _) => this.tell("The changed picture could not be saved.", cx),
                    _ => {}
                }
                this.close_editor(cx);
            });
        })
        .detach();
    }

    fn editor_room(window: &Window) -> Spot {
        let s = window.viewport_size();
        ((f32::from(s.width) - 80.).max(80.), (f32::from(s.height) - 300.).max(80.))
    }

    fn editor_down(&mut self, at: Point<Pixels>, room: Spot, cx: &mut Context<Self>) {
        let Some(e) = &mut self.x.editor else { return };
        let from = e.spot(at, room);
        let (part, [_, _, w, h]) = e.place(room);
        let held = match e.tool {
            Tool::Tone => None,
            Tool::Draw => {
                e.keep();
                // As thick on the screen, however much of the picture is shown.
                let width = (0.004 + e.thick * 0.036) * (part.right - part.left).max(part.bottom - part.top);
                e.work.inks.push(Ink { color: e.ink, width, points: vec![from] });
                Some(Held::Pen)
            }
            Tool::Text => {
                let far = |w: &Word| (w.at.0 - from.0).powi(2) + (w.at.1 - from.1).powi(2);
                let near = (0..e.work.words.len()).min_by(|a, b| far(&e.work.words[*a]).total_cmp(&far(&e.work.words[*b])));
                near.map(|i| {
                    e.keep();
                    e.word = i;
                    let at = e.work.words[i].at;
                    Held::Word(i, (at.0 - from.0, at.1 - from.1))
                })
            }
            Tool::Cut => {
                let c = e.work.cut;
                let (nx, ny) = (18. / w, 18. / h);
                let close = |a: f32, b: f32, by: f32| (a - b).abs() < by;
                let (l, t) = (close(from.0, c.left, nx), close(from.1, c.top, ny));
                let edges = [l, t, !l && close(from.0, c.right, nx), !t && close(from.1, c.bottom, ny)];
                let inside = from.0 > c.left - nx && from.0 < c.right + nx && from.1 > c.top - ny && from.1 < c.bottom + ny;
                inside.then(|| {
                    e.keep();
                    Held::Frame { from, cut: c, edges }
                })
            }
        };
        e.held = held;
        cx.notify();
    }

    fn editor_move(&mut self, m: &MouseMoveEvent, room: Spot, cx: &mut Context<Self>) {
        let Some(e) = &mut self.x.editor else { return };
        let Some(held) = e.held else { return };
        if m.pressed_button != Some(MouseButton::Left) {
            e.held = None;
            return;
        }
        let at = e.spot(m.position, room);
        match held {
            Held::Pen => {
                if let Some(ink) = e.work.inks.last_mut() {
                    ink.points.push(at);
                }
            }
            Held::Word(i, by) => {
                if let Some(w) = e.work.words.get_mut(i) {
                    w.at = ((at.0 + by.0).clamp(0., 1.), (at.1 + by.1).clamp(0., 1.));
                }
            }
            Held::Frame { from, cut: c, edges } => {
                let (x, y) = (at.0 - from.0, at.1 - from.1);
                e.work.cut = if edges.contains(&true) {
                    e.shape = "Free";
                    Cut {
                        left: if edges[0] { (c.left + x).clamp(0., c.right - LEAST) } else { c.left },
                        top: if edges[1] { (c.top + y).clamp(0., c.bottom - LEAST) } else { c.top },
                        right: if edges[2] { (c.right + x).clamp(c.left + LEAST, 1.) } else { c.right },
                        bottom: if edges[3] { (c.bottom + y).clamp(c.top + LEAST, 1.) } else { c.bottom },
                    }
                } else {
                    let (x, y) = (x.max(-c.left).min(1. - c.right), y.max(-c.top).min(1. - c.bottom));
                    Cut { left: c.left + x, top: c.top + y, right: c.right + x, bottom: c.bottom + y }
                };
            }
            Held::Bar(i) => return self.slide_to(i, m.position.x, cx),
        }
        cx.notify();
    }

    fn slide_to(&mut self, i: usize, x: Pixels, cx: &mut Context<Self>) {
        let Some(e) = &mut self.x.editor else { return };
        let t = ((f32::from(x) - e.bars[i]) / BAR).clamp(0., 1.);
        match i {
            0..4 => {
                let v = t * 2. - 1.;
                // The middle holds on a little, so nothing is easy to find again.
                e.work.tone[i] = if v.abs() < 0.05 { 0. } else { v };
                return self.redraw(cx);
            }
            4 => e.thick = t,
            _ => {
                let i = e.word;
                if let Some(w) = e.work.words.get_mut(i) {
                    w.size = 0.02 + t * 0.28;
                }
            }
        }
        cx.notify();
    }

    fn slider(&self, e: &Editor, i: usize, name: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let (v, least) = e.bar(i);
        let t = (v - least) / (1. - least);
        let from = if least < 0. { 0.5 } else { 0. };
        let me = cx.entity().downgrade();
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().w(px(82.)).text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(name))
            .child(
                div()
                    .id(("slider", i))
                    .role(Role::Slider)
                    .aria_label(name)
                    .relative()
                    .w(px(BAR))
                    .h(px(28.))
                    .cursor_pointer()
                    .child(canvas(move |b, _, cx| {
                        let _ = me.update(cx, |this, _| if let Some(e) = &mut this.x.editor { e.bars[i] = b.left().into() });
                    }, |_, _, _, _| {}).absolute().size_full())
                    .child(div().absolute().top(px(12.)).left_0().right_0().h(px(4.)).rounded_full().bg(rgba(0xFFFFFF40)))
                    .child(div().absolute().top(px(12.)).left(px(BAR * t.min(from))).w(px(BAR * (t - from).abs())).h(px(4.)).rounded_full().bg(self.p.accent))
                    .child(div().absolute().top(px(5.)).left(px((BAR * t - 9.).clamp(0., BAR - 18.))).size(px(18.)).rounded_full().bg(white()))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, m: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if let Some(e) = &mut this.x.editor {
                            if i != 4 {
                                e.keep();
                            }
                            e.held = Some(Held::Bar(i));
                        }
                        this.slide_to(i, m.position.x, cx);
                    })),
            )
            .into_any_element()
    }

    fn colours(&self, e: &Editor, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .gap(px(5.))
            .children(INKS.into_iter().enumerate().map(|(i, c)| {
                let on = c == e.ink;
                self.tap(("ink", i), format!("Colour {}", i + 1)).size(px(34.)).flex().items_center().justify_center().child(div().size(px(if on { 30. } else { 22. })).rounded_full().bg(rgb(c)).border_color(white()).map(|d| if on { d.border_3() } else { d.border_1() })).on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(e) = &mut this.x.editor {
                        e.ink = c;
                        let i = e.word;
                        if e.tool == Tool::Text && i < e.work.words.len() {
                            e.keep();
                            e.work.words[i].color = c;
                        }
                    }
                    cx.notify();
                }))
            }))
            .into_any_element()
    }

    /// The picture with everything on it, `left`, `top`, `w` and `h` being where all of it lies.
    fn board(&self, e: &Editor, room: Spot, cx: &mut Context<Self>) -> AnyElement {
        let (part, [left, top, w, h]) = e.place(room);
        let long = w.max(h);
        let (x, y, pw, ph) = (left + part.left * w, top + part.top * h, (part.right - part.left) * w, (part.bottom - part.top) * h);
        let inks = e.work.inks.clone();
        let words = e.work.words.iter().flat_map(|word| {
            let size = word.size * long;
            let high = word.text.split('\n').count() as f32 * size * 1.2;
            [(size * 0.05, rgba(0x00000066)), (0., rgb(word.color))].map(|(by, color)| {
                div()
                    .absolute()
                    .left(px(left - x + word.at.0 * w - 3000.))
                    .top(px(top - y + word.at.1 * h - high / 2. + by))
                    .w(px(6000.))
                    .text_center()
                    .whitespace_nowrap()
                    .font_family("Onest")
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(size))
                    .line_height(px(size * 1.2))
                    .text_color(color)
                    .child(word.text.clone())
            })
        });
        let shown = div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(pw))
            .h(px(ph))
            .overflow_hidden()
            .child(img(e.shown.clone()).absolute().left(px(left - x)).top(px(top - y)).w(px(w)).h(px(h)).object_fit(ObjectFit::Fill))
            .child(
                canvas(|_, _, _| {}, move |b, _, window, _| {
                    let at = |p: Spot| point(b.left() + px(left - x + p.0 * w), b.top() + px(top - y + p.1 * h));
                    for ink in &inks {
                        let wide = ink.width * long;
                        for end in [ink.points.first(), ink.points.last()].into_iter().flatten() {
                            let c = at(*end);
                            let half = px(wide / 2.);
                            window.paint_quad(fill(Bounds::new(point(c.x - half, c.y - half), size(px(wide), px(wide))), rgb(ink.color)).corner_radii(half));
                        }
                        let mut path = PathBuilder::stroke(px(wide));
                        for (i, p) in ink.points.iter().enumerate() {
                            if i == 0 {
                                path.move_to(at(*p));
                            } else {
                                let b = ink.points[i - 1];
                                path.curve_to(at(((b.0 + p.0) / 2., (b.1 + p.1) / 2.)), at(b));
                            }
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(path, rgb(ink.color));
                        }
                    }
                })
                .absolute()
                .size_full(),
            )
            .children(words);
        let me = cx.entity().downgrade();
        div()
            .id("board")
            .relative()
            .w(px(room.0))
            .h(px(room.1))
            .cursor(match e.tool { Tool::Draw => CursorStyle::Crosshair, Tool::Tone => CursorStyle::default(), _ => CursorStyle::OpenHand })
            .child(canvas(move |b, _, cx| {
                let _ = me.update(cx, |this, _| if let Some(e) = &mut this.x.editor { e.board = (b.left().into(), b.top().into()) });
            }, |_, _, _, _| {}).absolute().size_full())
            .child(shown)
            .when(e.tool == Tool::Cut, |d| d.children(frame(e.work.cut, [left, top, w, h])))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, m: &MouseDownEvent, _, cx| this.editor_down(m.position, room, cx)))
            .into_any_element()
    }

    pub fn editor_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let e = self.x.editor.as_ref()?;
        let p = self.p;
        let room = Self::editor_room(window);
        let knob = |id: &'static str, picture: &str, label: &'static str| {
            self.tap(id, label).size(px(44.)).flex_none().rounded_full().bg(rgba(0xFFFFFF26)).hover(|s| s.bg(rgba(0xFFFFFF45))).flex().items_center().justify_center().child(icon(picture, white(), 21.))
        };
        let foot = match e.tool {
            Tool::Cut => div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(knob("turn", "arrow-clockwise", "Turn").on_click(cx.listener(|this, _, _, cx| this.work(cx, Work::turned))))
                .child(knob("mirror", "flip-horizontal", "Mirror").on_click(cx.listener(|this, _, _, cx| this.work(cx, Work::flipped))))
                .children(SHAPES.map(|(name, ratio)| {
                    let on = e.shape == name;
                    self.tap(name, name).px(px(14.)).py(px(9.)).rounded_full().bg(if on { p.accent } else { rgba(0xFFFFFF1F) }).when(!on, |d| d.hover(|s| s.bg(rgba(0xFFFFFF38)))).text_color(if on { p.on_accent } else { white().into() }).text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(name).on_click(cx.listener(move |this, _, _, cx| {
                        let Some(e) = &mut this.x.editor else { return };
                        e.shape = name;
                        let own = e.size.0 / e.size.1;
                        let (w, h) = if ratio == 0. { (1., 1.) } else if own > ratio { (ratio / own, 1.) } else { (1., own / ratio) };
                        this.work(cx, |w0| Work { cut: Cut { left: (1. - w) / 2., top: (1. - h) / 2., right: (1. + w) / 2., bottom: (1. + h) / 2. }, ..w0 });
                    }))
                }))
                .into_any_element(),
            Tool::Draw => div().flex().flex_col().items_center().gap(px(8.)).child(self.colours(e, cx)).child(self.slider(e, 4, "Pen", cx)).into_any_element(),
            Tool::Text => div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(self.colours(e, cx))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().w(px(250.)).px(px(12.)).py(px(4.)).rounded_full().bg(p.solid).text_color(p.text).child(Input::new(&e.field).appearance(false)))
                        .child(self.pill("add-word", "Add").on_click(cx.listener(|this, _, window, cx| this.add_word(window, cx))))
                        .when(!e.work.words.is_empty(), |d| d.child(self.slider(e, 5, "Size", cx))),
                )
                .into_any_element(),
            Tool::Tone => div()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap_x(px(34.))
                .max_w(px(760.))
                .children([(0, "Brightness"), (1, "Contrast"), (2, "Colour"), (3, "Warmth")].map(|(i, name)| self.slider(e, i, name, cx)))
                .into_any_element(),
        };
        let tab = |id: &'static str, picture: &str, tool: Tool, cx: &mut Context<Self>| {
            let on = e.tool == tool;
            let ink: Rgba = if on { p.on_accent } else { white().into() };
            self.tap(id, id)
                .px(px(18.))
                .py(px(6.))
                .rounded_full()
                .when(on, |d| d.bg(p.accent))
                .when(!on, |d| d.hover(|s| s.bg(rgba(0xFFFFFF1F))))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink)
                .child(icon(picture, ink, 20.))
                .child(id)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(e) = &mut this.x.editor {
                        e.tool = tool;
                    }
                    cx.notify();
                }))
        };
        Some(
            div()
                .id("editor")
                .absolute()
                .inset_0()
                .occlude()
                .bg(rgb(0x0B0B0C))
                .text_color(white())
                .flex()
                .flex_col()
                .items_center()
                .on_mouse_move(cx.listener(move |this, m: &MouseMoveEvent, _, cx| this.editor_move(m, room, cx)))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| if let Some(e) = &mut this.x.editor { e.held = None }))
                .child(
                    div()
                        .w_full()
                        .pt(px(40.))
                        .px(px(20.))
                        .pb(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(knob("editor-close", "x", "Close without changes").on_click(cx.listener(|this, _, _, cx| this.close_editor(cx))))
                        .child(div().flex_1())
                        .when(!e.before.is_empty(), |d| d.child(knob("undo", "arrow-counter-clockwise", "Undo").on_click(cx.listener(|this, _, _, cx| this.undo(cx)))))
                        .child(self.pill("editor-done", if e.saving { "One moment" } else { "Done" }).on_click(cx.listener(|this, _, _, cx| this.finish_picture(cx)))),
                )
                .child(self.board(e, room, cx))
                .child(div().flex_1().min_h_0().flex().items_center().justify_center().child(foot))
                .child(
                    div().mb(px(14.)).p(px(5.)).rounded_full().bg(rgba(0xFFFFFF1F)).flex().child(tab("Crop", "crop", Tool::Cut, cx)).child(tab("Draw", "paint-brush", Tool::Draw, cx)).child(tab("Text", "text-t", Tool::Text, cx)).child(tab("Adjust", "sliders-horizontal", Tool::Tone, cx)),
                )
                .into_any_element(),
        )
    }
}

/// Darkness around what stays, its lines and its corners.
fn frame(c: Cut, [left, top, w, h]: [f32; 4]) -> Vec<Div> {
    let one = |x: f32, y: f32, w: f32, h: f32, color: Rgba| div().absolute().left(px(x)).top(px(y)).w(px(w.max(0.))).h(px(h.max(0.))).bg(color);
    let (l, t, r, b) = (left + c.left * w, top + c.top * h, left + c.right * w, top + c.bottom * h);
    let (dark, line, corner) = (rgba(0x00000099), rgba(0xFFFFFF66), rgb(0xFFFFFF));
    let mut out = vec![one(left, top, w, t - top, dark), one(left, b, w, top + h - b, dark), one(left, t, l - left, b - t, dark), one(r, t, left + w - r, b - t, dark)];
    out.push(div().absolute().left(px(l)).top(px(t)).w(px(r - l)).h(px(b - t)).border_1().border_color(alpha(corner, 0.8)));
    for i in 1..3 {
        out.push(one(l + (r - l) * i as f32 / 3., t, 1., b - t, line));
        out.push(one(l, t + (b - t) * i as f32 / 3., r - l, 1., line));
    }
    for (x, right) in [(l - 2., false), (r - 2., true)] {
        for (y, low) in [(t - 2., false), (b - 2., true)] {
            out.push(one(if right { x - 18. } else { x }, y, 22., 4., corner).rounded_full());
            out.push(one(x, if low { y - 18. } else { y }, 4., 22., corner).rounded_full());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Cut, Ink, RgbaImage, Spot, Word, Work, finished, tone};

    fn picture() -> RgbaImage {
        // Red on the left, blue on the right.
        RgbaImage::from_fn(200, 100, |x, _| image::Rgba(if x < 100 { [200, 0, 0, 255] } else { [0, 0, 200, 255] }))
    }

    #[test]
    fn turning_and_mirroring_take_everything_along() {
        let mark = Work { words: vec![Word { text: "x".into(), color: 0, size: 0.1, at: (0.1, 0.2) }], cut: Cut { left: 0., top: 0., right: 0.5, bottom: 1. }, ..Default::default() };
        // The cut keeps the red half, whatever is done with it.
        for work in [mark.clone(), mark.clone().turned(), mark.clone().flipped(), mark.clone().turned().flipped(), mark.clone().flipped().turned().turned()] {
            let p = finished(&picture(), &Work { words: vec![], ..work.clone() }).unwrap();
            assert_eq!(p.width() * p.height(), 100 * 100, "{work:?}");
            assert!(p.pixels().all(|p| p.0 == [200, 0, 0]), "{work:?}");
        }
        let near = |a: Spot, b: Spot| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 0.001;
        assert!(near(mark.clone().turned().words[0].at, (0.8, 0.1)));
        let round = mark.clone().turned().turned().turned().turned();
        assert!(near(round.words[0].at, (0.1, 0.2)) && round.turns == 0);
        let back = mark.clone().flipped().flipped();
        assert!(near(back.words[0].at, (0.1, 0.2)) && !back.flip);
    }

    #[test]
    fn what_was_drawn_and_written_is_in_the_picture() {
        let work = Work {
            inks: vec![Ink { color: 0x00FF00, width: 0.1, points: vec![(0.1, 0.5), (0.4, 0.5), (0.45, 0.5)] }],
            words: vec![Word { text: "A < B & \nC".into(), color: 0xFFFF00, size: 0.2, at: (0.75, 0.5) }],
            ..Default::default()
        };
        let p = finished(&picture(), &work).unwrap();
        assert_eq!(p.get_pixel(50, 50).0, [0, 255, 0]);
        assert_eq!(p.get_pixel(50, 5).0, [200, 0, 0]);
        assert!(p.pixels().filter(|p| p.0 == [255, 255, 0]).count() > 100, "the words");
    }

    #[test]
    fn tones() {
        let mut p = picture();
        tone(&mut p, [0., 0., -1., 0.]);
        assert_eq!(p.get_pixel(0, 0).0, [42, 42, 42, 255]);
        let mut p = picture();
        tone(&mut p, [1., 0., 0., 0.]);
        assert_eq!(p.get_pixel(0, 0).0, [255, 80, 80, 255]);
    }
}
