//! Emoji, stickers and GIFs to put into a chat. Only the rows in sight are drawn.

use crate::style::*;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use crate::sheet::Sheet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use telelink_core::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    Emoji,
    Stickers,
    Gifs,
}

const WIDE: f32 = 412.;
const INNER: f32 = WIDE - 20.;
const EMOJI_COLUMNS: usize = 9;
const STICKER_COLUMNS: usize = 5;
const GIF_HIGH: f32 = 104.;

/// One picture for every group of emoji, in the order the core has them.
const GROUP_MARKS: [&str; 9] = ["😀", "👋", "🐻", "🍔", "✈️", "⚽", "💡", "❤️", "🏁"];

enum EmojiRow {
    Title(String),
    Some(Vec<Emoji>),
    /// Custom ones, for accounts with Premium.
    Custom(Vec<Sticker>),
}

/// What stands in one row of the stickers. All rows are equally high.
enum StickerRow {
    Pack(StickerSet),
    Some(Vec<Sticker>),
}

fn sticker_rows(all: &[Sticker]) -> impl Iterator<Item = StickerRow> {
    all.chunks(STICKER_COLUMNS).map(|c| StickerRow::Some(c.to_vec()))
}

/// The tabs in front of the packs.
const RECENT: i64 = 0;
const FAVOURITES: i64 = i64::MIN;
const EVERY: i64 = i64::MIN + 1;

fn groups() -> &'static [EmojiGroup] {
    static ALL: OnceLock<Vec<EmojiGroup>> = OnceLock::new();
    ALL.get_or_init(emoji_groups)
}

/// How many GIFs stand in each row, and how wide each one is, so that every row is full.
fn pack(sizes: &[(u32, u32)], wide: f32, high: f32, gap: f32) -> Vec<Vec<(usize, f32)>> {
    let mut rows = Vec::new();
    let mut row: Vec<(usize, f32)> = Vec::new();
    let mut used = 0.;
    for (i, (w, h)) in sizes.iter().enumerate() {
        let w = (*w as f32 / (*h).max(1) as f32).clamp(0.6, 2.4) * high;
        row.push((i, w));
        used += w;
        let room = wide - gap * (row.len() - 1) as f32;
        if used >= room * 0.92 {
            row.iter_mut().for_each(|r| r.1 *= room / used);
            rows.push(std::mem::take(&mut row));
            used = 0.;
        }
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

fn as_message(s: &Sticker) -> Outgoing {
    Outgoing::Sticker { file: s.file, width: s.width, height: s.height, emoji: s.emoji.clone() }
}

fn stickers_in(n: u32) -> String {
    if n == 1 { "1 sticker".into() } else { format!("{n} stickers") }
}

impl TeleLink {
    pub fn open_picker(&mut self, what: Shelf, window: &mut Window, cx: &mut Context<Self>) {
        self.shelf = Some(what);
        self.last_shelf = what;
        self.pick_scroll = UniformListScrollHandle::new();
        self.pick_find.update(cx, |f, cx| {
            f.set_value("", window, cx);
            f.set_placeholder(match what { Shelf::Gifs => "Search GIFs", Shelf::Stickers => "Search stickers and packs", Shelf::Emoji => "Search emoji" }, window, cx);
        });
        if what == Shelf::Stickers {
            self.looks_for_sticker();
        }
        if let Some(e) = &self.engine {
            match what {
                Shelf::Stickers => {
                    e.find_stickers(String::new());
                    e.load_stickers();
                    e.load_all_stickers();
                }
                Shelf::Gifs => e.load_gifs(),
                Shelf::Emoji if e.is_premium() => e.load_emoji_shelf(),
                Shelf::Emoji => {}
            }
        }
        cx.notify();
    }

    /// GIFs and stickers are looked for a moment after the last letter, because every search asks Telegram.
    pub fn pick_typed(&mut self, cx: &mut Context<Self>) {
        self.pick_scroll = UniformListScrollHandle::new();
        if let Some(what @ (Shelf::Gifs | Shelf::Stickers)) = self.shelf {
            if what == Shelf::Stickers {
                self.looks_for_sticker();
            }
            self.pick_count += 1;
            let mine = self.pick_count;
            self.later(400, cx, move |this, cx| {
                if this.pick_count == mine && let Some(e) = &this.engine {
                    let words = this.pick_find.read(cx).value().trim().to_owned();
                    if what == Shelf::Gifs { e.find_gifs(words) } else { e.find_stickers(words) }
                }
            });
        }
        cx.notify();
    }

    pub fn picker(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let what = self.shelf?;
        let p = self.p;
        let inside = match what {
            Shelf::Emoji => self.emoji_shelf(cx),
            Shelf::Stickers => self.sticker_shelf(cx),
            Shelf::Gifs => self.gif_shelf(cx),
        };
        let tab = |to: Shelf, id: &'static str, picture: &str, name: &'static str, cx: &mut Context<Self>| {
            let on = what == to;
            self.tap(id, name)
                .flex_1()
                .h(px(34.))
                .rounded(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(7.))
                .text_size(self.t(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if on { p.on_accent } else { p.muted })
                .when(on, |d| d.bg(p.accent))
                .hover(|s| if on { s } else { s.bg(alpha(p.muted, 0.14)) })
                .when(!picture.is_empty(), |d| d.child(icon(picture, if on { p.on_accent } else { p.muted }, 18.)))
                .child(name)
                .on_click(cx.listener(move |this, _, window, cx| this.open_picker(to, window, cx)))
        };
        let tabs = div()
            .m(px(10.))
            .mb(px(4.))
            .p(px(3.))
            .rounded(px(15.))
            .bg(alpha(p.muted, 0.14))
            .flex()
            .child(tab(Shelf::Emoji, "tab-emoji", "smiley", "Emoji", cx))
            .child(tab(Shelf::Stickers, "tab-stickers", "sticker", "Stickers", cx))
            .child(tab(Shelf::Gifs, "tab-gifs", "", "GIFs", cx));
        Some(arrive(
            self.motion,
            "picker",
            0.,
            div().relative().w(px(WIDE)).h(px(400.)).rounded(px(26.)).bg(p.solid).shadow(lifted(&p)).overflow_hidden().occlude().flex().flex_col().child(tabs).child(inside)
                .on_mouse_down_out(cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    // What is done with a sticker of it stands beside it, and it stays for the next one.
                    if this.sheet.is_none() {
                        (this.shelf, this.x.shut_at) = (None, Some(e.position));
                        cx.notify();
                    }
                })),
        ))
    }

    fn pick_field(&self, cx: &mut Context<Self>) -> Div {
        div().px(px(10.)).py(px(4.)).child(self.field(&self.pick_find, Some("magnifying-glass"), cx).h(px(38.)).shadow_none().bg(alpha(self.p.muted, 0.14)))
    }

    fn pick_note(&self, text: impl Into<SharedString>) -> AnyElement {
        div().flex_1().flex().items_center().justify_center().px(px(30.)).text_center().text_color(self.p.muted).child(text.into()).into_any_element()
    }

    fn emoji_shelf(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let words = self.pick_find.read(cx).value().trim().to_owned();
        let mut rows: Vec<EmojiRow> = Vec::new();
        let mut starts: Vec<usize> = Vec::new();
        let mut own = usize::MAX;
        let add = |rows: &mut Vec<EmojiRow>, title: &str, all: &[Emoji]| {
            rows.push(EmojiRow::Title(title.into()));
            rows.extend(all.chunks(EMOJI_COLUMNS).map(|c| EmojiRow::Some(c.to_vec())));
        };
        if words.is_empty() {
            let recent: Vec<Emoji> = self.recent.iter().map(|e| Emoji { text: e.clone(), name: e.clone() }).collect();
            if !recent.is_empty() {
                add(&mut rows, "Recent", &recent);
            }
            for g in groups() {
                starts.push(rows.len());
                add(&mut rows, &g.name, &g.all);
            }
            own = rows.len();
            for s in self.engine.as_ref().filter(|e| e.is_premium()).map(|e| e.emoji_shelf()).unwrap_or_default() {
                rows.push(EmojiRow::Title(s.title));
                rows.extend(s.stickers.chunks(EMOJI_COLUMNS).map(|c| EmojiRow::Custom(c.to_vec())));
            }
        } else {
            add(&mut rows, "Found", &find_emoji(words));
        }
        let none = rows.len() < 2;
        let rows = Arc::new(rows);
        let marks = div().px(px(10.)).pb(px(4.)).flex().justify_between().children(GROUP_MARKS.iter().zip(starts).enumerate().map(|(i, (mark, at))| {
            self.tap(("emoji-group", i), groups()[i].name.clone())
                .size(px(34.))
                .rounded(px(11.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(17.))
                .hover(|s| s.bg(alpha(p.accent, 0.16)))
                .child(*mark)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.pick_scroll.scroll_to_item(at, ScrollStrategy::Top);
                    cx.notify();
                }))
        }))
        .when(own < rows.len(), |d| {
            d.child(self.round("emoji-own", "star-fill", "Custom emoji", 34.).on_click(cx.listener(move |this, _, _, cx| {
                this.pick_scroll.scroll_to_item(own, ScrollStrategy::Top);
                cx.notify();
            })))
        });
        let list = uniform_list(
            "emoji",
            rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|i| match &rows[i] {
                        EmojiRow::Title(t) => div().h(px(42.)).px(px(6.)).flex().items_end().pb(px(5.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t.clone()).into_any_element(),
                        EmojiRow::Some(all) => div()
                            .h(px(42.))
                            .flex()
                            .children(all.iter().enumerate().map(|(n, e)| {
                                let text = e.text.clone();
                                this.tap(("emoji", i * EMOJI_COLUMNS + n), e.name.clone())
                                    .size(px(INNER / EMOJI_COLUMNS as f32))
                                    .rounded(px(12.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.bg(alpha(p.accent, 0.16)))
                                    .child(this.emoji(&e.text, &e.text, 31., false, p.text))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.put_in(text.clone(), window, cx);
                                        if let Some(e) = &this.engine {
                                            e.used_emoji(text.clone());
                                        }
                                        cx.notify();
                                    }))
                            }))
                            .into_any_element(),
                        EmojiRow::Custom(all) => div()
                            .h(px(42.))
                            .flex()
                            .children(all.iter().enumerate().map(|(n, s)| {
                                let one = CustomEmoji { emoji: s.emoji.clone(), id: s.custom };
                                this.tap(("custom-emoji", i * EMOJI_COLUMNS + n), format!("{} Custom emoji", s.emoji))
                                    .size(px(INNER / EMOJI_COLUMNS as f32))
                                    .rounded(px(12.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.bg(alpha(p.accent, 0.16)))
                                    .child(this.emoji(&s.custom.to_string(), &s.emoji, 31., false, p.text))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.put_in(one.emoji.clone(), window, cx);
                                        this.x.custom.push(one.clone());
                                        cx.notify();
                                    }))
                            }))
                            .into_any_element(),
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.pick_scroll)
        .flex_1()
        .min_h_0()
        .px(px(10.));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.pick_field(cx))
            .when(!none && self.pick_find.read(cx).value().trim().is_empty(), |d| d.child(marks))
            .child(if none { self.pick_note("No emoji with that name.") } else { list.into_any_element() })
            .into_any_element()
    }

    /// Writes something where the cursor is.
    fn put_in(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.update(cx, |d, cx| {
            d.replace(text, window, cx);
            d.focus(window, cx);
        });
    }

    /// The stickers this account has. Built again only after something about them changed.
    fn own_stickers(&mut self) -> Rc<StickerShelf> {
        if self.live.shelf.is_none() {
            self.live.shelf = self.engine.as_ref().map(|e| Rc::new(e.stickers()));
        }
        self.live.shelf.clone().unwrap_or_default()
    }

    /// Those of all packs in one long list.
    fn every_sticker(&mut self) -> Rc<Vec<Sticker>> {
        if self.live.all.is_none() {
            self.live.all = self.engine.as_ref().map(|e| Rc::new(e.all_stickers()));
        }
        self.live.all.clone().unwrap_or_default()
    }

    /// The text that is written, or the sticker that waits for the answer to "when".
    pub fn send_so(&mut self, how: SendOptions, window: &mut Window, cx: &mut Context<Self>) {
        match self.x.later.take() {
            Some(what) => self.give(what, how),
            None => self.send(how, window, cx),
        }
        cx.notify();
    }

    fn send_sticker(&mut self, s: &Sticker, how: SendOptions, cx: &mut Context<Self>) {
        if s.premium && !self.engine.as_ref().is_some_and(|e| e.is_premium()) {
            return self.tell("Telegram lets only accounts with Premium send this sticker.", cx);
        }
        self.give(as_message(s), how);
        cx.notify();
    }

    /// One sticker to choose. The right button shows what else can be done with it.
    fn sticker_tile(&self, key: &'static str, s: &Sticker, wide: f32, cx: &mut Context<Self>) -> Tap {
        let p = self.p;
        let reel = if s.format == "webp" { None } else { self.reel(s, 68., self.style.play, p.text) };
        let still = if s.format == "webp" { s.path.clone().or(s.thumb.clone()) } else { s.thumb.clone() };
        let locked = s.premium && !self.engine.as_ref().is_some_and(|e| e.is_premium());
        let menu = Sheet::Sticker(Box::new(s.clone()));
        self.tap((key, s.file as u64), format!("{} Sticker", s.emoji))
            .relative()
            .w(px(wide))
            .h(px(78.))
            .p(px(6.))
            .rounded(px(16.))
            .hover(|s| s.bg(alpha(p.accent, 0.14)))
            .flex()
            .items_center()
            .justify_center()
            .map(|d| match still {
                _ if reel.is_some() => d.children(reel.map(|r| self.film_view(&r, 66., None))),
                Some(f) => d.child(img(PathBuf::from(f)).size_full().object_fit(ObjectFit::Contain)),
                None => d.text_size(px(30.)).child(s.emoji.clone()),
            })
            .when(locked, |d| d.child(div().absolute().right(px(6.)).bottom(px(4.)).size(px(20.)).rounded_full().bg(p.solid).flex().items_center().justify_center().child(icon("lock-fill", p.accent, 12.))))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.open_sheet(menu.clone(), window, cx);
                    this.at = Some(e.position);
                }),
            )
    }

    /// Rows of stickers and packs, of which only those in sight are made.
    fn sticker_list(&self, id: impl Into<ElementId>, rows: Vec<StickerRow>, cx: &mut Context<Self>) -> UniformList {
        let rows = Rc::new(rows);
        uniform_list(
            id,
            rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                if let Some(e) = &this.engine {
                    let shown = rows[range.clone()].iter().flat_map(|r| match r {
                        StickerRow::Pack(s) => s.stickers.iter().take(3),
                        StickerRow::Some(all) => all.iter().take(STICKER_COLUMNS),
                    });
                    e.want_files(shown.flat_map(|s| [s.thumb_file, s.file]).filter(|f| *f != 0).collect());
                }
                range
                    .map(|i| match &rows[i] {
                        StickerRow::Pack(s) => this.pack_row(s, cx),
                        StickerRow::Some(all) => div()
                            .h(px(80.))
                            .flex()
                            .children(all.iter().map(|s| {
                                let one = s.clone();
                                this.sticker_tile("pick", s, INNER / STICKER_COLUMNS as f32, cx).on_click(cx.listener(move |this, _, _, cx| {
                                    if matches!(this.sheet, Some(Sheet::Pack(_))) {
                                        this.close_sheet(cx);
                                    }
                                    this.send_sticker(&one, SendOptions::default(), cx);
                                }))
                            }))
                            .into_any_element(),
                    })
                    .collect::<Vec<_>>()
            }),
        )
    }

    /// A pack that a search found.
    fn pack_row(&self, s: &StickerSet, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let (id, installed) = (s.id, s.installed);
        let look = cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| this.look_at_pack(id, window, cx));
        div()
            .h(px(80.))
            .child(
                self.tap(("pack", id as u64), s.title.clone())
                    .h(px(74.))
                    .px(px(12.))
                    .rounded(px(18.))
                    .bg(alpha(p.muted, 0.1))
                    .hover(|s| s.bg(alpha(p.accent, 0.14)))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(s.title.clone()))
                            .child(div().text_size(self.t(13.)).text_color(p.muted).child(stickers_in(s.count))),
                    )
                    .children(s.stickers.iter().take(3).map(|s| {
                        let reel = if s.format == "webp" { None } else { self.reel(s, 42., false, p.text) };
                        let still = if s.format == "webp" { s.path.clone().or(s.thumb.clone()) } else { s.thumb.clone() };
                        div().size(px(42.)).flex_none().flex().items_center().justify_center().map(|d| match (reel, still) {
                            (Some(r), _) => d.child(self.film_view(&r, 42., None)),
                            (None, Some(f)) => d.child(img(PathBuf::from(f)).size_full().object_fit(ObjectFit::Contain)),
                            _ => d.text_size(px(22.)).child(s.emoji.clone()),
                        })
                    }))
                    .child(if installed {
                        icon("check-bold", p.accent, 18.).into_any_element()
                    } else {
                        self.chip(("pack-add", id as u64), "Add", true)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(e) = &this.engine {
                                    e.add_sticker_set(id, true);
                                }
                            }))
                            .into_any_element()
                    })
                    .on_click(look),
            )
            .into_any_element()
    }

    pub fn look_at_pack(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = &self.engine {
            e.load_sticker_set(id);
        }
        self.open_sheet(Sheet::Pack(id), window, cx);
    }

    /// The whole pack, with a button to add it.
    pub fn pack_rows(&self, id: i64, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(s) = self.engine.as_ref().and_then(|e| e.sticker_set(id)) else {
            return vec![self.title("Stickers"), div().py(px(40.)).flex().justify_center().child(self.dots(self.p.accent)).into_any_element(), self.cancel(cx)];
        };
        let rows: Vec<StickerRow> = sticker_rows(&s.stickers).collect();
        let high = 80. * rows.len().clamp(1, 5) as f32;
        let installed = s.installed;
        vec![
            self.title(s.title),
            self.small(if installed { format!("{}, with yours", stickers_in(s.count)) } else { stickers_in(s.count) }),
            div().h(px(high)).px(px(10.)).flex().flex_col().child(self.sticker_list(("pack-list", id as u64), rows, cx).flex_1().min_h_0()).into_any_element(),
            if installed {
                self.deed("pack-gone", "trash", "Remove this pack from my stickers", true, cx, move |this, _, _| if let Some(e) = &this.engine { e.add_sticker_set(id, false) })
            } else {
                self.pill("pack-get", "Add sticker pack")
                    .mx(px(6.))
                    .mt(px(8.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_sheet(cx);
                        if let Some(e) = &this.engine {
                            e.add_sticker_set(id, true);
                        }
                    }))
                    .into_any_element()
            },
            self.cancel(cx),
        ]
    }

    /// The menu of a sticker in the picker, or in the preview of a pack.
    pub fn sticker_menu(&self, s: &Sticker, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(e) = &self.engine else { return vec![] };
        let mut rows = Vec::new();
        if self.chat().is_some_and(|c| c.can_send) {
            let one = s.clone();
            rows.push(self.deed("sticker-silent", "bell-slash", "Send without a sound", false, cx, move |this, _, cx| this.send_sticker(&one, SendOptions { silent: true, ..Default::default() }, cx)));
            if self.chat().is_some_and(|c| c.secret.is_none()) {
                let one = s.clone();
                rows.push(
                    self.line("sticker-later", "clock-bold", "Send later", false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.x.later = Some(as_message(&one));
                            this.open_sheet(Sheet::When, window, cx);
                        }))
                        .into_any_element(),
                );
            }
        }
        rows.push(self.favourite_line(s.file, cx));
        let shelf = self.live.shelf.clone().unwrap_or_default();
        if shelf.recent.iter().any(|r| r.file == s.file) {
            let file = s.file;
            rows.push(self.deed("sticker-forget", "clock-clockwise", "Remove from recent", false, cx, move |this, _, _| if let Some(e) = &this.engine { e.forget_sticker(file) }));
        }
        if s.set != 0 {
            rows.extend(self.pack_deeds(s.set, shelf.sets.iter().any(|p| p.id == s.set) || e.sticker_set(s.set).is_some_and(|p| p.installed), cx));
        }
        rows
    }

    /// The same for a sticker somebody sent.
    pub fn sticker_deeds(&self, media: &Media, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(e) = &self.engine else { return vec![] };
        let mut rows = Vec::new();
        if media.set != 0 {
            rows.extend(self.pack_deeds(media.set, e.has_sticker_set(media.set), cx));
        }
        rows.push(self.favourite_line(media.file, cx));
        rows
    }

    fn pack_deeds(&self, set: i64, own: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| this.look_at_pack(set, window, cx));
        if !own {
            return vec![self.line("pack-show", "plus", "Add sticker pack", false).on_click(look).into_any_element()];
        }
        vec![
            self.line("pack-show", "sticker", "Show the whole pack", false).on_click(look).into_any_element(),
            self.deed("pack-remove", "trash", "Remove pack from library", true, cx, move |this, _, _| if let Some(e) = &this.engine { e.add_sticker_set(set, false) }),
        ]
    }

    fn favourite_line(&self, file: i64, cx: &mut Context<Self>) -> AnyElement {
        let on = self.engine.as_ref().is_some_and(|e| e.is_favourite(file));
        self.deed("sticker-keep", if on { "star-fill" } else { "star" }, if on { "Remove from favourites" } else { "Add to favourites" }, false, cx, move |this, _, cx| {
            if let Some(e) = &this.engine {
                e.favourite_sticker(file, !on);
            }
            this.tell(if on { "No longer a favourite" } else { "With your favourites now" }, cx);
        })
    }

    fn sticker_shelf(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let Some(e) = self.engine.clone() else { return div().into_any_element() };
        let words = self.pick_find.read(cx).value().trim().to_owned();
        if !words.is_empty() {
            return self.sticker_finds(&e, &words, cx);
        }
        let shelf = self.own_stickers();
        // A pack may be gone, and somebody new has nothing recent.
        let own = |id: i64| shelf.sets.iter().any(|s| s.id == id);
        if (self.set == RECENT && shelf.recent.is_empty()) || (self.set == FAVOURITES && shelf.favourites.is_empty()) || (![RECENT, FAVOURITES, EVERY].contains(&self.set) && !shelf.sets.is_empty() && !own(self.set)) {
            self.set = EVERY;
        }
        let every = if self.set == EVERY { self.every_sticker() } else { Default::default() };
        let shown: &[Sticker] = match self.set {
            RECENT => &shelf.recent,
            FAVOURITES => &shelf.favourites,
            EVERY => &every,
            id => shelf.sets.iter().find(|s| s.id == id).map_or(&[], |s| &s.stickers),
        };
        let mut tabs = vec![(EVERY, "All".to_owned())];
        if !shelf.recent.is_empty() {
            tabs.push((RECENT, "Recent".into()));
        }
        if !shelf.favourites.is_empty() {
            tabs.push((FAVOURITES, "Favourites".into()));
        }
        tabs.extend(shelf.sets.iter().map(|s| (s.id, s.title.clone())));
        let sets = div().id("sets").flex_none().overflow_x_scroll().px(px(10.)).py(px(6.)).flex().gap(px(5.)).children(tabs.into_iter().map(|(id, name)| {
            let on = self.set == id;
            self.tap(("set", id as u64), name.clone())
                .flex_none()
                .px(px(12.))
                .py(px(5.))
                .rounded_full()
                .bg(alpha(if on { p.accent } else { p.muted }, if on { 0.22 } else { 0.12 }))
                .text_color(if on { p.accent } else { p.text })
                .text_size(self.t(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set = id;
                    this.pick_scroll = UniformListScrollHandle::new();
                    if let (Some(e), true) = (&this.engine, ![RECENT, FAVOURITES, EVERY].contains(&id)) {
                        e.load_sticker_set(id);
                    }
                    cx.notify();
                }))
        }));
        let list = if shown.is_empty() {
            self.pick_note(if shelf.sets.is_empty() { "No stickers on this account yet. Search for a pack above." } else { "Getting the stickers" })
        } else {
            let rows = sticker_rows(shown).collect();
            self.sticker_list(("shelf", self.set as u64), rows, cx).track_scroll(&self.pick_scroll).flex_1().min_h_0().px(px(10.)).into_any_element()
        };
        div().flex_1().min_h_0().flex().flex_col().child(self.pick_field(cx)).child(sets).child(list).into_any_element()
    }

    /// Packs first, then single stickers.
    fn sticker_finds(&mut self, e: &Engine, words: &str, cx: &mut Context<Self>) -> AnyElement {
        let f = e.sticker_search();
        let waiting = f.words != words || f.looking;
        let rows: Vec<StickerRow> = if f.words == words { f.sets.into_iter().map(StickerRow::Pack).chain(sticker_rows(&f.stickers)).collect() } else { vec![] };
        let list = if !rows.is_empty() {
            self.sticker_list("sticker-finds", rows, cx).track_scroll(&self.pick_scroll).flex_1().min_h_0().px(px(10.)).into_any_element()
        } else if waiting {
            div().flex_1().flex().items_center().justify_center().child(self.dots(self.p.accent)).into_any_element()
        } else {
            self.pick_note("Nothing found. Try another word, an emoji, or the link of a pack.")
        };
        div().flex_1().min_h_0().flex().flex_col().gap(px(4.)).child(self.pick_field(cx)).child(list).into_any_element()
    }

    fn gif_shelf(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let Some(e) = self.engine.clone() else { return div().into_any_element() };
        let shelf = e.gifs();
        let words = self.pick_find.read(cx).value().trim().to_owned();
        let (all, searching) = if words.is_empty() { (shelf.saved, false) } else if shelf.words == words { (shelf.found, shelf.looking) } else { (vec![], true) };
        let list = if all.is_empty() {
            if searching {
                div().flex_1().flex().items_center().justify_center().child(self.dots(p.accent)).into_any_element()
            } else {
                self.pick_note(if self.choices.demo {
                    "GIFs show up here after you log in."
                } else if words.is_empty() {
                    "Search for a GIF above. Right-click one to keep it here."
                } else {
                    "Nothing found. Try another word."
                })
            }
        } else {
            let kept = words.is_empty();
            let rows = pack(&all.iter().map(|g| (g.width, g.height)).collect::<Vec<_>>(), INNER, GIF_HIGH, 6.);
            let (all, rows) = (Arc::new(all), Arc::new(rows));
            uniform_list(
                "gif-list",
                rows.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    if let Some(e) = &this.engine {
                        e.want_files(rows[range.clone()].iter().flatten().map(|(i, _)| all[*i].thumb_file).filter(|f| *f != 0).collect());
                    }
                    range
                        .map(|r| {
                            div().h(px(GIF_HIGH + 6.)).flex().gap(px(6.)).children(rows[r].iter().map(|&(i, wide)| {
                                let g = &all[i];
                                let (file, width, height, seconds) = (g.file, g.width, g.height, g.seconds);
                                let still: Option<Img> = match &g.thumb {
                                    Some(f) => Some(img(PathBuf::from(f))),
                                    None if !g.mini.is_empty() => Some(img(Arc::new(Image::from_bytes(ImageFormat::Jpeg, g.mini.clone())))),
                                    None => None,
                                };
                                this.tap(("gif", file as u64), "GIF")
                                    .relative()
                                    .w(px(wide))
                                    .h(px(GIF_HIGH))
                                    .flex_none()
                                    .rounded(px(14.))
                                    .overflow_hidden()
                                    .bg(alpha(p.muted, 0.18))
                                    .hover(|s| s.opacity(0.85))
                                    .children(still.map(|i| i.absolute().inset_0().size_full().rounded(px(14.)).object_fit(ObjectFit::Cover)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.give(Outgoing::Gif { file, width, height, seconds }, SendOptions::default());
                                        this.shelf = None;
                                        cx.notify();
                                    }))
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |this, _, _, cx| {
                                            if let Some(e) = &this.engine {
                                                e.keep_gif(file, !kept);
                                            }
                                            this.tell(if kept { "Taken out of your GIFs" } else { "Kept with your GIFs" }, cx);
                                        }),
                                    )
                            }))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.pick_scroll)
            .flex_1()
            .min_h_0()
            .px(px(10.))
            .into_any_element()
        };
        div().flex_1().min_h_0().flex().flex_col().gap(px(4.)).child(self.pick_field(cx)).child(list).into_any_element()
    }

    /// Reads the emoji used lately again. Not while the picker is open, or they would jump under the pointer.
    pub fn recent_again(&mut self) {
        self.recent = self.engine.as_ref().map(|e| e.recent_emoji()).unwrap_or_default();
    }

    /// Looks at the time once a minute: for the evening look, and for "last seen".
    pub fn tick(window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(60)).await;
                let more = this.update_in(cx, |this, window, cx| {
                    if this.pref("mode") == "hours" && this.looks_dark(window) != this.p.dark {
                        this.paint(window, cx);
                    }
                    cx.notify();
                });
                if more.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{GROUP_MARKS, groups, pack};
    use core::prelude::v1::test;

    #[test]
    fn every_group_has_a_mark() {
        assert_eq!(groups().len(), GROUP_MARKS.len());
    }

    #[test]
    fn rows_of_gifs_are_full() {
        let rows = pack(&[(480, 270), (200, 200), (0, 0), (300, 500), (1000, 10), (320, 240), (90, 90)], 400., 100., 6.);
        assert_eq!(rows.iter().map(Vec::len).sum::<usize>(), 7);
        for r in &rows[..rows.len() - 1] {
            let wide = r.iter().map(|g| g.1).sum::<f32>() + 6. * (r.len() - 1) as f32;
            assert!((wide - 400.).abs() < 0.1, "{wide}");
        }
        assert!(pack(&[], 400., 100., 6.).is_empty());
    }
}
