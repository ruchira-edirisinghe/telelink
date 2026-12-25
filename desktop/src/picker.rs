//! Emoji, stickers and GIFs to put into a chat. Only the rows in sight are drawn.

use crate::style::*;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::path::PathBuf;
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
}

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

impl TeleLink {
    pub fn open_picker(&mut self, what: Shelf, window: &mut Window, cx: &mut Context<Self>) {
        self.shelf = Some(what);
        self.last_shelf = what;
        self.pick_scroll = UniformListScrollHandle::new();
        self.pick_find.update(cx, |f, cx| {
            f.set_value("", window, cx);
            f.set_placeholder(if what == Shelf::Gifs { "Search GIFs" } else { "Search emoji" }, window, cx);
        });
        if let Some(e) = &self.engine {
            match what {
                Shelf::Stickers => e.load_stickers(),
                Shelf::Gifs => e.load_gifs(),
                Shelf::Emoji => {}
            }
        }
        cx.notify();
    }

    /// GIFs are looked for a moment after the last letter, because every search asks a bot.
    pub fn pick_typed(&mut self, cx: &mut Context<Self>) {
        self.pick_scroll = UniformListScrollHandle::new();
        if self.shelf == Some(Shelf::Gifs) {
            self.pick_count += 1;
            let mine = self.pick_count;
            self.later(400, cx, move |this, cx| {
                if this.pick_count == mine && let Some(e) = &this.engine {
                    e.find_gifs(this.pick_find.read(cx).value().trim().to_owned());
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
                .text_size(px(13.))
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
            div().relative().w(px(WIDE)).h(px(400.)).rounded(px(26.)).bg(p.solid).shadow(lifted(&p)).overflow_hidden().occlude().flex().flex_col().child(tabs).child(inside),
        ))
    }

    fn pick_field(&self) -> Div {
        div().px(px(10.)).py(px(4.)).child(self.field(&self.pick_find, Some("magnifying-glass")).h(px(38.)).shadow_none().bg(alpha(self.p.muted, 0.14)))
    }

    fn pick_note(&self, text: impl Into<SharedString>) -> AnyElement {
        div().flex_1().flex().items_center().justify_center().px(px(30.)).text_center().text_color(self.p.muted).child(text.into()).into_any_element()
    }

    fn emoji_shelf(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let words = self.pick_find.read(cx).value().trim().to_owned();
        let mut rows: Vec<EmojiRow> = Vec::new();
        let mut starts: Vec<usize> = Vec::new();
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
        }));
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
                                    .text_size(px(25.))
                                    .hover(|s| s.bg(alpha(p.accent, 0.16)))
                                    .child(e.text.clone())
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.draft.update(cx, |d, cx| {
                                            d.replace(text.clone(), window, cx);
                                            d.focus(window, cx);
                                        });
                                        if let Some(e) = &this.engine {
                                            e.used_emoji(text.clone());
                                        }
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
            .child(self.pick_field())
            .when(!none && self.pick_find.read(cx).value().trim().is_empty(), |d| d.child(marks))
            .child(if none { self.pick_note("No emoji with that name.") } else { list.into_any_element() })
            .into_any_element()
    }

    fn sticker_shelf(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let Some(e) = self.engine.clone() else { return div().into_any_element() };
        let shelf = e.stickers();
        if self.set == 0 && shelf.recent.is_empty() && shelf.favourites.is_empty() {
            self.set = shelf.sets.first().map_or(0, |s| s.id);
            if self.set != 0 {
                e.load_sticker_set(self.set);
            }
        }
        let shown = match self.set {
            0 if shelf.recent.is_empty() => shelf.favourites.clone(),
            0 => shelf.recent.clone(),
            1 => shelf.favourites.clone(),
            id => shelf.sets.iter().find(|s| s.id == id).map(|s| s.stickers.clone()).unwrap_or_default(),
        };
        let mut tabs = vec![];
        if !shelf.recent.is_empty() || shelf.sets.is_empty() {
            tabs.push((0, "Recent".to_owned()));
        }
        if !shelf.favourites.is_empty() {
            tabs.push((1, "Favourites".into()));
        }
        tabs.extend(shelf.sets.iter().map(|s| (s.id, s.title.clone())));
        let empty = if self.choices.demo { "Your own stickers show up here after you log in." } else if shelf.sets.is_empty() { "No stickers on this account yet." } else { "Getting the stickers" };
        let sets = div().id("sets").flex_none().overflow_x_scroll().px(px(10.)).py(px(6.)).flex().gap(px(5.)).children(tabs.into_iter().map(|(id, name)| {
            let on = self.set == id;
            self.tap(("set", id as u64), name.clone())
                .flex_none()
                .px(px(12.))
                .py(px(5.))
                .rounded_full()
                .bg(alpha(if on { p.accent } else { p.muted }, if on { 0.22 } else { 0.12 }))
                .text_color(if on { p.accent } else { p.text })
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set = id;
                    this.pick_scroll = UniformListScrollHandle::new();
                    if let (Some(e), true) = (&this.engine, !(0..=1).contains(&id)) {
                        e.load_sticker_set(id);
                    }
                    cx.notify();
                }))
        }));
        let list = if shown.is_empty() {
            self.pick_note(empty)
        } else {
            let shown = Arc::new(shown);
            uniform_list(
                ("shelf", self.set as u64),
                shown.len().div_ceil(STICKER_COLUMNS),
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    let part = |i: usize| i * STICKER_COLUMNS..((i + 1) * STICKER_COLUMNS).min(shown.len());
                    if let Some(e) = &this.engine {
                        e.want_files(shown[part(range.start).start..part(range.end.saturating_sub(1)).end].iter().flat_map(|s| [s.thumb_file, s.file]).filter(|f| *f != 0).collect());
                    }
                    range
                        .map(|i| {
                            div().h(px(80.)).flex().children(shown[part(i)].iter().map(|s| {
                                let still = if s.format == "webp" { s.path.clone().or(s.thumb.clone()) } else { s.thumb.clone() };
                                let (file, width, height, emoji) = (s.file, s.width, s.height, s.emoji.clone());
                                this.tap(("pick", s.file as u64), format!("{} Sticker", s.emoji))
                                    .size(px(INNER / STICKER_COLUMNS as f32))
                                    .p(px(6.))
                                    .rounded(px(16.))
                                    .hover(|s| s.bg(alpha(p.accent, 0.14)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .map(|d| match still {
                                        Some(f) => d.child(img(PathBuf::from(f)).size_full().object_fit(ObjectFit::Contain)),
                                        None => d.text_size(px(30.)).child(s.emoji.clone()),
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.give(Outgoing::Sticker { file, width, height, emoji: emoji.clone() }, SendOptions::default());
                                        cx.notify();
                                    }))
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
        div().flex_1().min_h_0().flex().flex_col().child(sets).child(list).into_any_element()
    }

    fn gif_shelf(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let Some(e) = self.engine.clone() else { return div().into_any_element() };
        let shelf = e.gifs();
        let words = self.pick_find.read(cx).value().trim().to_owned();
        let (all, searching) = if words.is_empty() { (shelf.saved, false) } else if shelf.words == words { (shelf.found, shelf.looking) } else { (vec![], true) };
        let list = if all.is_empty() {
            if searching {
                div().flex_1().flex().items_center().justify_center().child(dots(self.motion, "gifs-coming", p.accent)).into_any_element()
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
        div().flex_1().min_h_0().flex().flex_col().gap(px(4.)).child(self.pick_field()).child(list).into_any_element()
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
