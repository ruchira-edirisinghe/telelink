//! Styled text, cards about people and chats, hints while writing, and what else belongs to an open chat.

use crate::lively::Reel;
use crate::sheet::{Click, Sheet};
use crate::style::*;
use crate::window::*;
use crate::{chat, files};
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;
use telelink_core::*;

/// What only lives as long as the window.
#[derive(Default)]
pub struct Extras {
    /// The pages of the card on the screen, the shown one last.
    pub cards: Vec<String>,
    /// Hidden pictures and words the user looked at, by chat and message.
    pub bared: HashSet<(i64, i64)>,
    /// Messages chosen to do something with all of them.
    pub chosen: Vec<i64>,
    /// The switches of a sheet.
    pub flags: [bool; 5],
    pub vanish: i32,
    /// The window for saving or choosing a settings file is open. Another click opens no second one.
    pub settings_window: bool,
    /// The word the hints are for, and the chosen one of them.
    pub word: String,
    pub hint: usize,
    pub pin: usize,
    /// A locked chat the user may see now.
    pub passed: Option<i64>,
    /// Whether words are selected in the text field.
    pub marking: bool,
    /// Custom emoji put into the text field. There they look like the emoji they stand for.
    pub custom: Vec<CustomEmoji>,
    /// What plays when the next message arrives.
    pub effect: i64,
    /// The open set of custom emoji.
    pub set: usize,
    /// It is not known yet who has seen the message whose menu is open.
    pub asks_seen: bool,
    /// When the others were last told that a sticker is being chosen.
    pub told: Option<Instant>,
    /// A sticker that waits for its time, while the sheet for that is open.
    pub later: Option<Outgoing>,
    /// What was in the message field when a change of an old message began.
    pub begun: String,
    /// What the empty message field says now.
    pub hinted: &'static str,
    /// Where the press was that closed the panel with the emoji.
    pub shut_at: Option<Point<gpui_kit::Pixels>>,
    pub picked: Option<Picked>,
    /// What is behind the paperclip.
    pub shelf: crate::attach::Shelf,
    /// Files that are being dragged over the chat.
    pub over: Option<crate::drop::Over>,
    /// How the picture that is looked at lies in the window, and where the middle of its place is.
    pub zoom: crate::zoom::Zoom,
    pub zoom_middle: (f32, f32),
    /// The picture that is being changed before it is sent.
    pub editor: Option<crate::editor::Editor>,
}

/// Words of a message that are marked with the mouse.
#[derive(Clone, Debug, PartialEq)]
pub struct Picked {
    pub message: (i64, i64),
    /// Where it began and where it is now, in the text as it is laid out.
    from: usize,
    to: usize,
    pub held: bool,
    pub words: String,
    /// Where they stand in the message itself.
    pub place: Range<usize>,
}

/// What a part of a text does when it is clicked.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Bare,
    Link(String, String),
    Name(String),
    Person(i64),
    Say(String),
    Tag(String),
    Copy(String),
}

/// Where every UTF-16 unit of a text begins in bytes. Telegram counts the one, Rust the other.
fn places(text: &str) -> Vec<usize> {
    let mut out = Vec::with_capacity(text.len() + 1);
    for (at, c) in text.char_indices() {
        out.extend(std::iter::repeat_n(at, c.len_utf16()));
    }
    out.push(text.len());
    out
}

fn spots(text: &str, spans: &[Span]) -> Vec<(Range<usize>, Mark)> {
    let all = places(text);
    let at = |i: u32| all.get(i as usize).copied().unwrap_or(text.len());
    spans.iter().map(|s| (at(s.start)..at(s.end), s.mark.clone())).filter(|(r, _)| r.start < r.end).collect()
}

/// How large an emoji is next to the letters.
const EMOJI: f32 = 1.25;

/// The space an emoji stands in. `wide` tells how wide a text is next to the size of the letters. The first two
/// are exactly right, but only if the font has them: the computer takes missing ones from a font of its own, and
/// there they can be much narrower.
pub fn room_for_emoji(wide: impl Fn(&str) -> f32) -> String {
    let mut room = String::from("\u{2003}\u{2005}");
    while wide(&room) < EMOJI - 0.01 && room.chars().count() < 12 {
        room.push('\u{2005}');
    }
    room
}

/// Puts space where pictures will stand. Also returns where every one of them was and is now.
fn with_room<T>(text: &str, room: &str, pictures: &mut [(Range<usize>, T)]) -> (String, Vec<(Range<usize>, Range<usize>)>) {
    pictures.sort_by_key(|p| p.0.start);
    let (mut out, mut spots, mut at) = (String::with_capacity(text.len() + 32), Vec::with_capacity(pictures.len()), 0);
    for (r, _) in pictures.iter() {
        out += &text[at..r.start];
        spots.push((r.clone(), out.len()..out.len() + room.len()));
        out += room;
        at = r.end;
    }
    out += &text[at..];
    (out, spots)
}

/// Where a place in the old text is in the new one.
fn shifted(spots: &[(Range<usize>, Range<usize>)], at: usize) -> usize {
    match spots.iter().rev().find(|(old, _)| old.start < at) {
        Some((old, new)) if at < old.end => new.end,
        Some((old, new)) => new.end + at - old.end,
        None => at,
    }
}

/// Where a place in the new text was in the old one. The other way round than `shifted`.
fn unshifted(spots: &[(Range<usize>, Range<usize>)], at: usize) -> usize {
    match spots.iter().rev().find(|(_, new)| new.start < at) {
        Some((old, new)) => old.end + at.saturating_sub(new.end),
        None => at,
    }
}

/// What is marked between two places of the new text, there and in the old one. An emoji is marked as a whole.
fn marked(text: &str, spots: &[(Range<usize>, Range<usize>)], a: usize, b: usize) -> (Range<usize>, Range<usize>) {
    let inside = |at: usize| spots.iter().find(|(_, new)| new.start < at && at < new.end);
    let (a, b) = (a.min(b), a.max(b));
    // What stands behind the text only makes room for the time.
    let end = shifted(spots, text.len());
    let from = inside(a).map_or(a, |(_, new)| new.start).min(end);
    let to = inside(b).map_or(b, |(_, new)| new.end).min(end);
    (from..to, unshifted(spots, from)..unshifted(spots, to))
}

/// Cuts overlapping styles into pieces next to each other. Later ones win.
fn pieces(all: Vec<(Range<usize>, HighlightStyle)>) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut cuts: Vec<usize> = all.iter().flat_map(|(r, _)| [r.start, r.end]).collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .filter_map(|w| {
            let mut style = HighlightStyle::default();
            let mut any = false;
            for (_, s) in all.iter().filter(|(r, _)| r.start <= w[0] && r.end >= w[1]) {
                any = true;
                style = HighlightStyle {
                    color: s.color.or(style.color),
                    font_weight: s.font_weight.or(style.font_weight),
                    font_style: s.font_style.or(style.font_style),
                    background_color: s.background_color.or(style.background_color),
                    underline: s.underline.or(style.underline),
                    strikethrough: s.strikethrough.or(style.strikethrough),
                    fade_out: s.fade_out.or(style.fade_out),
                };
            }
            any.then_some((w[0]..w[1], style))
        })
        .collect()
}

/// The word the user is typing, if it can be completed: where it begins, and the word.
fn word_at(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let before = text.get(..cursor)?;
    let from = before.char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(i, c)| i + c.len_utf8());
    let word = &before[from..];
    (word.starts_with(['@', '#', ':']) && word.chars().count() < 40).then_some((from, word))
}

/// Text that stands for a time is shown as the time here.
pub fn human(text: &str) -> String {
    match text.strip_prefix("at:").and_then(|t| t.parse().ok()) {
        Some(t) => {
            let day = day_name(t);
            format!("{day}, {}", clock(t))
        }
        None => text.to_owned(),
    }
}

impl TeleLink {
    // Text

    /// The words of a message with their styles. Links, names, tags and commands can be clicked.
    pub fn said(&self, m: &MessageRow, room: &str, size: f32, cx: &mut Context<Self>) -> AnyElement {
        let (p, text) = (self.p, m.text.as_str());
        let mine = m.outgoing && !self.style.plain;
        let ink = if mine { p.on_mine } else { p.text };
        let lively = if mine { p.on_mine } else { p.accent };
        let (bared, from) = self.uncovered(m.chat_id, m.id);
        let under = UnderlineStyle { thickness: px(1.), color: None, wavy: false };
        let mut looks: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        let mut covers: Vec<Range<usize>> = Vec::new();
        let mut pictures: Vec<(Range<usize>, Option<Rc<Reel>>)> = Vec::new();
        let mut acts: Vec<(Range<usize>, Act)> = Vec::new();
        for (r, mark) in spots(text, &m.spans) {
            let shown = text[r.clone()].to_owned();
            let mut s = HighlightStyle::default();
            let act = match mark {
                Mark::Bold => { s.font_weight = Some(FontWeight::BOLD); None }
                Mark::Italic => { s.font_style = Some(FontStyle::Italic); None }
                Mark::Underline => { s.underline = Some(under); None }
                Mark::Strike => { s.strikethrough = Some(StrikethroughStyle { thickness: px(1.), color: None }); None }
                Mark::Code | Mark::Block { .. } => {
                    s.background_color = Some(alpha(ink, 0.12).into());
                    Some(Act::Copy(shown))
                }
                Mark::Quote => {
                    (s.font_style, s.background_color) = (Some(FontStyle::Italic), Some(alpha(ink, 0.08).into()));
                    None
                }
                Mark::Spoiler if bared < 1. => {
                    covers.push(r.clone());
                    Some(Act::Bare)
                }
                Mark::Spoiler => None,
                Mark::Emoji { id } => {
                    let reel = self.art_of(&id.to_string()).and_then(|a| self.reel(&a, size * EMOJI, self.style.play, ink));
                    if reel.is_some() {
                        pictures.push((r.clone(), reel));
                    }
                    None
                }
                Mark::Link { url } => {
                    (s.color, s.underline) = (Some(lively.into()), Some(under));
                    Some(Act::Link(url, shown))
                }
                Mark::Name { name } => { s = self.lit_name(lively); Some(Act::Name(name)) }
                Mark::Person { user_id } => { s = self.lit_name(lively); Some(Act::Person(user_id)) }
                Mark::Hashtag => { s.color = Some(lively.into()); s.font_weight = Some(FontWeight::MEDIUM); Some(Act::Tag(shown)) }
                Mark::Command => { s.color = Some(lively.into()); s.font_weight = Some(FontWeight::MEDIUM); Some(Act::Say(shown)) }
            };
            if let Some(act) = act {
                acts.push((r.clone(), act));
            }
            looks.push((r, s));
        }
        // What Telegram did not mark itself, such as the samples and older messages.
        let mut also: Vec<(Range<usize>, Act)> = chat::links(text).into_iter().map(|(r, url)| (r.clone(), Act::Link(url, text[r].to_owned()))).collect();
        if !self.commands.is_empty() {
            also.extend(chat::slashes(text).into_iter().map(|r| (r.clone(), Act::Say(text[r].to_owned()))));
        }
        for (r, act) in also {
            if !acts.iter().any(|(a, _)| a.start < r.end && r.start < a.end) {
                looks.push((r.clone(), HighlightStyle { color: Some(lively.into()), underline: Some(under), ..Default::default() }));
                acts.push((r, act));
            }
        }
        let touches = |a: &Range<usize>, b: &Range<usize>| a.start < b.end && b.start < a.end;
        if self.style.art || !covers.is_empty() {
            let all = places(text);
            for spot in emoji_in(text.to_owned()) {
                let r = all[spot.start as usize]..all[spot.end as usize];
                // An emoji keeps its colours when its letters are made invisible, so a hidden one always gives way.
                let hidden = covers.iter().any(|c| touches(c, &r));
                let reel = self.art_of(&spot.text).and_then(|a| self.reel(&a, size * EMOJI, false, ink));
                if (hidden || reel.is_some()) && !pictures.iter().any(|(o, _)| touches(o, &r)) {
                    pictures.push((r, reel));
                }
            }
        }
        // Hidden words could be read by marking them, and what is protected is not to be copied.
        let free = !m.once && covers.is_empty() && !self.chat().is_some_and(|c| c.id == m.chat_id && c.protected);
        if !free && looks.is_empty() && covers.is_empty() && pictures.is_empty() {
            return SharedString::from(format!("{text}{room}")).into_any_element();
        }
        // Hidden words show none of their styles, but keep their width.
        for (r, s) in looks.iter_mut().filter(|(r, _)| covers.iter().any(|c| touches(c, r))) {
            let _ = r;
            *s = HighlightStyle { font_weight: s.font_weight, font_style: s.font_style, ..Default::default() };
        }
        looks.extend(covers.iter().map(|c| (c.clone(), HighlightStyle { fade_out: Some(1. - bared), ..Default::default() })));
        acts.retain(|(r, a)| *a == Act::Bare || !covers.iter().any(|c| touches(c, r)));
        let (whole, spots) = with_room(text, &self.stand, &mut pictures);
        let moved = |r: &Range<usize>| shifted(&spots, r.start)..shifted(&spots, r.end);
        let mut looks: Vec<(Range<usize>, HighlightStyle)> = looks.into_iter().map(|(r, s)| (moved(&r), s)).collect();
        let here = (m.chat_id, m.id);
        let picked = self.x.picked.as_ref().filter(|p| free && p.message == here);
        let held = picked.is_some_and(|p| p.held);
        if let Some(p) = picked {
            let (part, _) = marked(text, &spots, p.from, p.to);
            if !part.is_empty() {
                looks.push((part, HighlightStyle { background_color: Some(alpha(ink, 0.3).into()), ..Default::default() }));
            }
        }
        let covers: Vec<Range<usize>> = covers.iter().map(moved).collect();
        let (ranges, acts): (Vec<_>, Vec<_>) = acts.into_iter().map(|(r, a)| (moved(&r), a)).unzip();
        let (chat_id, id) = (m.chat_id, m.id);
        let whole = SharedString::from(whole + room);
        let styled = StyledText::new(whole.clone()).with_highlights(pieces(looks));
        let layout = styled.layout().clone();
        let words = InteractiveText::new(("text", m.id as u64), styled).on_click(ranges, {
            let here = cx.entity().downgrade();
            move |i, window, cx| {
                let _ = here.update(cx, |this, cx| {
                    // Marking a part of a link does not open it.
                    if this.x.picked.as_ref().is_none_or(|p| p.words.is_empty()) {
                        this.act(chat_id, id, acts[i].clone(), window, cx);
                    }
                });
            }
        });
        let art: Vec<_> = pictures
            .iter()
            .zip(&spots)
            // Under the dust there is nothing yet.
            .filter(|(_, (_, to))| bared > 0.5 || !covers.iter().any(|c| touches(c, to)))
            .filter_map(|((_, reel), (_, to))| Some((to.start, self.inline(reel.as_ref()?))))
            .collect();
        let wide = self.t(size * EMOJI);
        let on_words = layout.clone();
        let (under, me) = (layout.clone(), cx.entity().downgrade());
        let (old, places) = (m.text.clone(), spots.clone());
        div()
            .relative()
            .child(words)
            .when(free, |d| {
                let begin = layout.clone();
                // One begins a little before the first letter as often as on it, so the edge of the bubble counts too.
                d.mx(px(-12.)).px(px(12.)).cursor_text().on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let at = begin.index_for_position(e.position).unwrap_or_else(|near| near);
                    this.x.picked = Some(Picked { message: here, from: at, to: at, held: true, words: String::new(), place: 0..0 });
                    this.parts.again(crate::part::Place::Chat, cx);
                }))
            })
            // While the button is held the mouse may be anywhere, not only over these words.
            .when(held, |d| {
                d.child(
                    canvas(|_, _, _| (), move |_, _, window, _| {
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                            if phase != DispatchPhase::Capture || e.pressed_button != Some(MouseButton::Left) {
                                return;
                            }
                            let at = under.index_for_position(e.position).unwrap_or_else(|near| near);
                            let _ = me.update(cx, |this, cx| {
                                if let Some(p) = this.x.picked.as_mut().filter(|p| p.held && p.message == here && p.to != at) {
                                    p.to = at;
                                    p.place = marked(&old, &places, p.from, at).1;
                                    p.words = old[p.place.clone()].to_owned();
                                    this.parts.again(crate::part::Place::Chat, cx);
                                }
                            });
                        });
                    })
                    .absolute()
                    .inset_0(),
                )
            })
            .when(!art.is_empty(), |d| {
                d.child(
                    canvas(|_, _, _| (), move |_, _, window, _| {
                        for (at, paint) in &art {
                            if let Some(place) = on_words.position_for_index(*at) {
                                let top = place.y + (on_words.line_height() - wide) / 2.;
                                paint(Bounds::new(point(place.x, top), gpui_kit::size(wide, wide)), window);
                            }
                        }
                    })
                    .absolute()
                    .inset_0(),
                )
            })
            .when(!covers.is_empty(), |d| d.child(self.dust_over(layout, whole, covers, ink, from.map(|f| (f, bared)))))
            .into_any_element()
    }

    /// Somebody who is mentioned stands out, so it is seen that the name can be clicked.
    fn lit_name(&self, ink: Rgba) -> HighlightStyle {
        HighlightStyle { color: Some(ink.into()), font_weight: Some(FontWeight::SEMIBOLD), background_color: Some(alpha(ink, 0.15).into()), ..Default::default() }
    }

    fn act(&mut self, chat: i64, message: i64, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.engine.clone() else { return };
        match act {
            Act::Bare => self.uncover(chat, message, window),
            Act::Link(url, shown) => e.open_link(url, shown),
            Act::Name(name) => e.open_name(name),
            Act::Person(id) => self.card(format!("person/{id}"), cx),
            Act::Say(text) => self.say(text, window, cx),
            Act::Copy(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.tell("Copied", cx);
            }
            Act::Tag(tag) => self.find_here(tag, window, cx),
        }
        cx.notify();
    }

    /// Opens the search in this chat with something already typed.
    pub fn find_here(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = Some(Findings::default());
        self.finder.update(cx, |f, cx| {
            f.set_value(text, window, cx);
            f.focus(window, cx);
        });
        self.look_inside(window, cx);
        cx.notify();
    }

    // Cards

    /// Shows a page about somebody or something over the chat. Somebody met in a group gets the page for that group.
    pub fn card(&mut self, page: String, cx: &mut Context<Self>) {
        let Some(e) = self.engine.clone() else { return };
        let page = match (self.open, page.strip_prefix("person/")) {
            (Some(chat), Some(who)) if !who.contains('/') && self.in_group() => format!("{page}/{chat}"),
            _ => page,
        };
        e.open_settings(page.clone());
        if !matches!(self.sheet, Some(Sheet::Page)) {
            self.x.cards.clear();
        }
        self.x.cards.push(page);
        (self.sheet, self.at) = (Some(Sheet::Page), None);
        cx.notify();
    }

    /// One page back. Returns false when there was none.
    pub fn card_back(&mut self, cx: &mut Context<Self>) -> bool {
        if !matches!(self.sheet, Some(Sheet::Page)) || self.x.cards.len() < 2 {
            return false;
        }
        self.x.cards.pop();
        cx.notify();
        true
    }

    pub fn card_rows(&mut self, e: &Engine, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let Some(id) = self.x.cards.last().cloned() else { return vec![] };
        let page = self.page_of(e, &id);
        let who = id.strip_prefix("person/").and_then(|w| w.split('/').next()?.parse::<i64>().ok());
        let mut rows = vec![div()
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(4.))
            .when(self.x.cards.len() > 1, |d| d.child(self.round("card-back", "caret-left", "Back", 38.).on_click(cx.listener(|this, _, _, cx| { this.card_back(cx); }))))
            .child(div().flex_1().min_w_0().child(if who.is_some() { div().into_any_element() } else { self.title(page.title.clone()) }))
            .child(self.round("card-close", "x", "Close", 38.).on_click(cx.listener(|this, _, _, cx| {
                this.x.cards.clear();
                this.close_sheet(cx);
            })))
            .into_any_element()];
        if let Some(who) = who {
            let one = e.person(who);
            rows.push(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .pb(px(10.))
                    .child(face(&p, who, &one.name, one.avatar.as_deref(), 92., one.online))
                    .child(div().pt(px(8.)).text_center().text_size(self.t(21.)).line_height(self.t(27.)).font_weight(FontWeight::BOLD).flex().items_center().justify_center().gap(px(7.)).child(div().min_w_0().child(one.name.clone())).children(self.badges(one.verified, one.premium, one.status, 20.)))
                    .when(one.online, |d| d.child(div().text_size(self.t(14.)).text_color(p.accent).child("online")))
                    .into_any_element(),
            );
        }
        if page.loading {
            rows.push(div().py(px(14.)).flex().justify_center().child(self.dots(p.accent)).into_any_element());
        }
        let boxes: Vec<AnyElement> = page.sections.iter().flat_map(|s| self.boxed(&page.id, s, cx)).collect();
        rows.push(div().flex().flex_col().gap(px(8.)).px(px(4.)).pb(px(6.)).children(boxes).into_any_element());
        rows
    }

    /// Follows a row: into another page, into a chat, or out of the app.
    pub fn lead(&mut self, to: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(url) = to.strip_prefix("open:") {
            files::open_link(url, cx);
        } else if to.starts_with("status:") {
            if let Some(e) = &self.engine {
                e.load_statuses();
                e.load_emoji_shelf();
            }
            self.open_sheet(Sheet::Status, window, cx);
        } else if let Some(chat) = to.strip_prefix("photo:").and_then(|c| c.parse().ok()) {
            self.choose_photo(window, cx, move |this, f, _, _| {
                if let Some(e) = &this.engine {
                    e.set_chat_photo(chat, f.to_string_lossy().into_owned());
                }
            });
        } else if self.engine.as_ref().is_some_and(|e| e.follow(to.clone())) {
            if !to.starts_with("copy:") && matches!(self.sheet, Some(Sheet::Page)) {
                self.x.cards.clear();
                self.close_sheet(cx);
            }
        } else if matches!(self.sheet, Some(Sheet::Page)) {
            self.card(to, cx);
        } else {
            self.go(to);
        }
        cx.notify();
    }

    // Above the messages

    /// The topic or comments on the screen, the pinned messages, and people who want to come in.
    pub fn strips(&self, e: &Engine, chat: &ChatRow, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let id = chat.id;
        let strip = |key: &'static str, picture: &str, title: String, text: String| {
            self.tap(key, title.clone())
                .mx(px(8.))
                .mb(px(6.))
                .flex_none()
                .pl(px(16.))
                .pr(px(6.))
                .min_h(px(44.))
                .rounded(px(22.))
                .bg(p.solid)
                .shadow(resting(&p))
                .hover(|s| s.bg(mix(p.solid, p.accent, 0.08)))
                .flex()
                .items_center()
                .gap(px(11.))
                .child(icon(picture, p.accent, 19.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .py(px(4.))
                        .child(div().text_size(self.t(13.)).line_height(self.t(18.)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).truncate().child(title))
                        .when(!text.is_empty(), |d| d.child(div().text_size(self.t(14.)).line_height(self.t(19.)).truncate().child(self.hushed(&text, p.text)))),
                )
        };
        let mut out = Vec::new();
        if let Some(t) = e.thread(id) {
            let (title, text) = if t.comments { (t.title.clone(), "Under one post") } else { (t.title.clone(), "Topic") };
            out.push(
                strip("thread", if t.comments { "chat-circle" } else { "article" }, title, text.into())
                    .child(self.round("thread-close", "x", "Show the whole chat", 34.).on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(e) = &this.engine {
                            e.close_thread(id);
                        }
                        cx.notify();
                    })))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.chat().is_some_and(|c| c.topics) {
                            this.card(format!("topics/{id}"), cx);
                        }
                    }))
                    .into_any_element(),
            );
        }
        let pins = e.pins(id);
        if let Some(m) = pins.get(self.x.pin % pins.len().max(1)) {
            let (to, now, all) = (m.id, self.x.pin % pins.len(), pins.len());
            let title = if all == 1 { "Pinned message".into() } else { format!("Pinned message {} of {all}", all - now) };
            out.push(
                strip("pinned", "push-pin", title, chat::in_short(m))
                    .child(self.round("pinned-open", "caret-right", "The next pinned message", 34.).when(all == 1, |d| d.invisible()).on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.x.pin += 1;
                        cx.notify();
                    })))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.x.pin += 1;
                        this.jump(to, cx);
                    }))
                    .into_any_element(),
            );
        }
        if chat.waiting > 0 {
            let text = if chat.waiting == 1 { "1 person wants to join".into() } else { format!("{} people want to join", chat.waiting) };
            out.push(strip("waiting", "hourglass", text, String::new()).child(icon("caret-right", p.muted, 13.).mr(px(10.))).on_click(cx.listener(move |this, _, _, cx| this.card(format!("requests/{id}"), cx))).into_any_element());
        }
        out
    }

    /// Buttons over the messages that lead to where the user was mentioned, or got a reaction.
    pub fn unseen(&self, chat: &ChatRow, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        [("mentions", "at", "Where you are mentioned", chat.mentions, false), ("hearts", "heart", "Reactions to your messages", chat.hearts, true)]
            .into_iter()
            .filter(|b| b.3 > 0)
            .map(|(key, picture, name, n, hearts)| {
                self.tap(key, name)
                    .relative()
                    .size(px(44.))
                    .rounded_full()
                    .bg(p.solid)
                    .shadow(lifted(&p))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(picture, p.accent, 20.))
                    .child(div().absolute().top(px(-6.)).right(px(-2.)).child(self.count(n, false)))
                    .on_click(cx.listener(move |this, _, _, _| this.with_chat(|e, id| e.next_unseen(id, hearts))))
                    .into_any_element()
            })
            .collect()
    }

    /// Takes the place of the bar on top while messages are being chosen.
    pub fn chosen_bar(&self, chat: &ChatRow, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let picked: Vec<&MessageRow> = self.messages.iter().filter(|m| self.x.chosen.contains(&m.id)).collect();
        let free = !chat.protected && picked.iter().all(|m| !m.once);
        let words = picked.iter().filter(|m| !m.text.is_empty()).map(|m| format!("{}: {}", if m.outgoing { "You" } else { &m.sender }, m.text)).collect::<Vec<_>>().join("\n");
        let all = self.x.chosen.clone();
        let (id, gone) = (chat.id, all.clone());
        glass(&p)
            .shadow(lifted(&p))
            .m(px(8.))
            .flex_none()
            .relative()
            .h(px(58.))
            .rounded_full()
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(self.soft("chosen-stop", "x", "Stop choosing").on_click(cx.listener(|this, _, _, cx| {
                this.x.chosen.clear();
                cx.notify();
            })))
            .child(div().flex_1().text_size(self.t(16.)).font_weight(FontWeight::SEMIBOLD).child(if all.len() == 1 { "1 message".into() } else { format!("{} messages", all.len()) }))
            .when(free && !words.is_empty(), |d| {
                d.child(self.soft("chosen-copy", "copy", "Copy").on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(words.clone()));
                    this.x.chosen.clear();
                    this.tell("Copied", cx);
                })))
            })
            .when(free, |d| d.child(self.soft("chosen-forward", "arrow-bend-up-right", "Forward").on_click(cx.listener(move |this, _, window, cx| this.open_sheet(Sheet::Forward(id, all.clone()), window, cx)))))
            .child(self.soft("chosen-delete", "trash", "Delete").on_click(cx.listener(move |this, _, window, cx| this.open_sheet(Sheet::Delete(id, gone.clone()), window, cx))))
            .into_any_element()
    }

    pub fn choose(&mut self, id: i64) {
        match self.x.chosen.iter().position(|c| *c == id) {
            Some(at) => drop(self.x.chosen.remove(at)),
            None => self.x.chosen.push(id),
        }
    }

    // Below the messages

    /// What stands at the bottom of a chat nobody can write in, or that the user has not joined.
    pub fn join_bar(&self, chat: &ChatRow, cx: &mut Context<Self>) -> Option<AnyElement> {
        if chat.kind == ChatKind::Person || chat.secret.is_some() {
            return None;
        }
        let row = chat.clone();
        let bar = |key: &'static str, text: &'static str| self.pill(key, text).m(px(8.)).flex_none();
        Some(if !chat.joined {
            bar("join", if chat.kind == ChatKind::Channel { "Join this channel" } else { "Join this group" }).on_click(cx.listener(|this, _, _, _| this.with_chat(|e, id| e.join(id)))).into_any_element()
        } else {
            let p = self.p;
            let text = if chat.muted { "Unmute" } else { "Mute" };
            self.tap("foot-mute", text)
                .m(px(8.))
                .flex_none()
                .h(px(50.))
                .rounded_full()
                .bg(p.solid)
                .shadow(resting(&p))
                .hover(|s| s.bg(mix(p.solid, p.accent, 0.1)))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(9.))
                .text_color(p.accent)
                .font_weight(FontWeight::SEMIBOLD)
                .child(icon(if chat.muted { "bell" } else { "bell-slash" }, p.accent, 19.))
                .child(text)
                .on_click(cx.listener(move |this, _, _, _| this.mute(&row)))
                .into_any_element()
        })
    }

    /// The caption of what is about to be sent, when it has a field of its own.
    fn caption(&self) -> Option<&Entity<InputState>> {
        self.fields.first().filter(|_| matches!(self.sheet, Some(Sheet::Files(_))))
    }

    /// Whether the message field is in the sheet with the files now, as their caption.
    pub fn lent(&self) -> bool {
        self.fields.is_empty() && matches!(self.sheet, Some(Sheet::Files(_)))
    }

    /// The text that is being written, and where in it.
    pub fn writing(&self, cx: &App) -> (String, usize) {
        match self.caption() {
            Some(f) => {
                let f = f.read(cx);
                (f.value().to_string(), f.cursor())
            }
            None => {
                let d = self.draft.read(cx);
                (d.value().to_string(), d.cursor())
            }
        }
    }

    /// Looks for people, tags or emoji for the word before the cursor.
    pub fn hint_typed(&mut self, cx: &App) {
        let (text, cursor) = self.writing(cx);
        let word = word_at(&text, cursor).map(|w| w.1.to_owned()).unwrap_or_default();
        if word != self.x.word {
            self.x.hint = 0;
            self.x.word = word.clone();
            self.with_chat(|e, id| e.look_for(id, word));
        }
    }

    fn hints(&self) -> Vec<Hint> {
        if self.x.word.is_empty() { vec![] } else { self.engine.as_ref().zip(self.open).map(|(e, id)| e.hints(id)).unwrap_or_default() }
    }

    pub fn hint_list(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (p, all) = (self.p, self.hints());
        let at = self.x.hint.min(all.len().checked_sub(1)?);
        let from = at.saturating_sub(5);
        Some(arrive(
            self.motion,
            "hints",
            0.,
            div().relative().rounded(px(24.)).bg(p.solid).shadow(lifted(&p)).overflow_hidden().p(px(5.)).children(all.into_iter().enumerate().skip(from).take(6).map(|(i, h)| {
                let text = h.text.clone();
                self.tap(("hint", i), h.title.clone())
                    .px(px(10.))
                    .py(px(5.))
                    .rounded(px(18.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .when(i == at, |d| d.bg(alpha(p.accent, 0.16)))
                    .hover(|s| s.bg(alpha(p.accent, 0.12)))
                    .when(h.user_id != 0, |d| {
                        let photo = self.engine.as_ref().and_then(|e| e.person(h.user_id).avatar);
                        d.child(face(&p, h.user_id, &h.title, photo.as_deref(), 30., false))
                    })
                    .child(div().font_weight(FontWeight::MEDIUM).truncate().child(h.title.clone()))
                    .child(div().text_size(self.t(14.)).text_color(p.muted).child(h.detail.clone()))
                    .on_click(cx.listener(move |this, _, window, cx| this.take_hint(text.clone(), window, cx)))
            })),
        ))
    }

    fn take_hint(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let (all, cursor) = self.writing(cx);
        if let Some((from, _)) = word_at(&all, cursor) {
            let new = format!("{}{text} {}", &all[..from], &all[cursor..]);
            let at = from + text.len() + 1;
            match self.caption().cloned() {
                Some(f) => f.update(cx, |d, cx| {
                    d.set_value(new, window, cx);
                    d.set_selected_range(at..at, cx);
                    d.focus(window, cx);
                }),
                None => self.draft.update(cx, |d, cx| {
                    d.set_value(new, window, cx);
                    d.set_selected_range(at..at, cx);
                    d.focus(window, cx);
                }),
            }
        }
        self.x.word.clear();
        self.with_chat(|e, id| e.look_for(id, String::new()));
        cx.notify();
    }

    /// Returns true when the key was for the hints.
    pub fn hint_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let all = self.hints();
        if all.is_empty() {
            return false;
        }
        let at = self.x.hint.min(all.len() - 1);
        match key {
            "up" => self.x.hint = at.checked_sub(1).unwrap_or(all.len() - 1),
            "down" => self.x.hint = (at + 1) % all.len(),
            "enter" | "tab" => self.take_hint(all[at].text.clone(), window, cx),
            "escape" => {
                self.x.word.clear();
                self.with_chat(|e, id| e.look_for(id, String::new()));
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Styles for the selected words, right above the text field.
    pub fn mark_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.x.marking || !self.on("markdown") {
            return None;
        }
        let p = self.p;
        let all = [("text-b", "Bold", "**"), ("text-italic", "Italic", "__"), ("text-strikethrough", "Struck through", "~~"), ("eye-slash", "Spoiler, hidden until it is clicked", "||"), ("code", "Code", "`"), ("link", "Link", "[")];
        Some(arrive(
            self.motion,
            "marks",
            0.,
            div().relative().flex().child(div().rounded_full().bg(p.solid).shadow(lifted(&p)).p(px(4.)).flex().gap(px(2.)).children(
                all.map(|(picture, name, sign)| self.round(name, picture, name, 38.).on_click(cx.listener(move |this, _, window, cx| this.wrap(sign, window, cx)))),
            )),
        ))
    }

    /// Puts signs around the selected words that Telegram turns into a style.
    pub fn wrap(&mut self, sign: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.update(cx, |d, cx| {
            let r = d.selected_range();
            let all = d.value();
            let Some(words) = all.get(r.clone()).filter(|w| !w.trim().is_empty()) else { return };
            let (before, after) = if sign == "[" { ("[", "](https://)") } else { (sign, sign) };
            let new = format!("{before}{words}{after}");
            // For a link the cursor waits where the address goes.
            let at = r.start + new.len() - usize::from(sign == "[");
            d.replace(new, window, cx);
            d.set_selected_range(at..at, cx);
            d.focus(window, cx);
        });
        cx.notify();
    }

    // Kept on this computer

    pub fn save_chat(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.engine.as_ref().and_then(|e| e.chat(id)) else { return };
        let name: String = chat.title.chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
        let asked = cx.prompt_for_new_path(&files::downloads(), Some(&format!("{}.txt", if name.trim().is_empty() { "Chat" } else { name.trim() })));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(to))) = asked.await {
                let _ = this.update(cx, |this, cx| {
                    this.tell("Saving the chat", cx);
                    if let Some(e) = &this.engine {
                        e.export_chat(id, to.to_string_lossy().into_owned());
                    }
                });
            }
        })
        .detach();
    }

    /// Times to choose from without typing.
    pub fn moments(&self, cx: &mut Context<Self>, go: impl Fn(&mut Self, i64, &mut Window, &mut Context<Self>) + Clone + 'static) -> AnyElement {
        use chrono::{Duration, Local, NaiveTime, TimeZone};
        let now = Local::now();
        let on = |days: i64, hour: u32| {
            let day = (now + Duration::days(days)).date_naive().and_time(NaiveTime::from_hms_opt(hour, 0, 0).unwrap_or_default());
            Local.from_local_datetime(&day).earliest().map_or(0, |t| t.timestamp())
        };
        let mut all = vec![("In an hour", (now + Duration::hours(1)).timestamp())];
        if chrono::Timelike::hour(&now) < 18 {
            all.push(("This evening", on(0, 19)));
        }
        all.extend([("Tomorrow morning", on(1, 9)), ("In a week", (now + Duration::days(7)).timestamp())]);
        let p = self.p;
        div()
            .flex()
            .flex_wrap()
            .gap(px(7.))
            .p(px(6.))
            .children(all.into_iter().map(|(name, at)| {
                let go = go.clone();
                self.chip(name, name, false).text_color(p.accent).on_click(cx.listener(move |this, _, window, cx| {
                    this.close_sheet(cx);
                    go(this, at, window, cx);
                }))
            }))
            .into_any_element()
    }

    pub fn chip(&self, id: impl Into<ElementId>, text: impl Into<SharedString>, on: bool) -> Tap {
        let (p, text) = (self.p, text.into());
        self.tap(id, text.clone())
            .px(px(13.))
            .py(px(7.))
            .rounded_full()
            .bg(if on { p.accent } else { alpha(p.accent, 0.14) })
            .text_color(if on { p.on_accent } else { p.text })
            .when(!on, |d| d.hover(|s| s.bg(alpha(p.accent, 0.26))))
            .text_size(self.t(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text)
    }

    /// One of the switches of a sheet.
    pub fn flag_line(&self, i: usize, picture: &str, text: &'static str, cx: &mut Context<Self>) -> AnyElement {
        self.line(("flag", i), picture, text, false)
            .child(self.switch(self.x.flags[i]))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.x.flags[i] = !this.x.flags[i];
                cx.notify();
            }))
            .into_any_element()
    }

    pub fn to_card(&self, page: String, cx: &mut Context<Self>) -> Click {
        Box::new(cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| this.card(page.clone(), cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn counts_like_telegram() {
        let text = "Hi 😀 Ann, é";
        let spans = [Span { start: 6, end: 9, mark: Mark::Bold }, Span { start: 11, end: 12, mark: Mark::Italic }, Span { start: 90, end: 99, mark: Mark::Code }];
        let all: Vec<&str> = spots(text, &spans).into_iter().map(|(r, _)| &text[r]).collect();
        assert_eq!(all, ["Ann", "é"]);
    }

    #[test]
    fn an_emoji_gets_the_room_it_needs() {
        // Fonts that have the wide spaces, and one from which the computer takes narrow ones.
        let right = |t: &str| t.chars().map(|c| if c == '\u{2003}' { 1. } else { 0.25 }).sum::<f32>();
        let narrow = |t: &str| t.chars().count() as f32 * 0.278;
        assert_eq!(room_for_emoji(right), "\u{2003}\u{2005}");
        let room = room_for_emoji(narrow);
        assert!((EMOJI..EMOJI + 0.278).contains(&narrow(&room)), "{}", narrow(&room));
        // A font that tells nothing does not keep it busy.
        assert!(room_for_emoji(|_| 0.).chars().count() <= 12);
    }

    #[test]
    fn marking_takes_emoji_as_a_whole() {
        let text = "Hi 😀 Ann";
        let at = text.find('😀').unwrap();
        let mut pictures = [(at..at + 4, ())];
        let (new, spots) = with_room(text, "___", &mut pictures);
        assert_eq!(new, "Hi ___ Ann");
        let words = |a, b| { let (here, there) = marked(text, &spots, a, b); (new[here].to_owned(), &text[there]) };
        assert_eq!(words(0, 2), ("Hi".into(), "Hi"));
        // From the middle of the emoji, in both directions.
        assert_eq!(words(4, 10), ("___ Ann".into(), "😀 Ann"));
        assert_eq!(words(5, 0), ("Hi ___".into(), "Hi 😀"));
        assert_eq!(words(7, 7), ("".into(), ""));
        // The room for the time does not count.
        assert_eq!(words(7, 40), ("Ann".into(), "Ann"));
    }

    #[test]
    fn overlapping_styles_become_pieces() {
        let bold = HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() };
        let slanted = HighlightStyle { font_style: Some(FontStyle::Italic), ..Default::default() };
        let all = pieces(vec![(0..10, bold), (5..15, slanted), (20..22, bold)]);
        let ranges: Vec<_> = all.iter().map(|a| a.0.clone()).collect();
        assert_eq!(ranges, [0..5, 5..10, 10..15, 20..22]);
        assert!(all[1].1.font_weight.is_some() && all[1].1.font_style.is_some() && all[2].1.font_weight.is_none());
    }

    #[test]
    fn finds_the_word_being_typed() {
        assert_eq!(word_at("hey @ka", 7), Some((4, "@ka")));
        assert_eq!(word_at("hey @ka there", 7), Some((4, "@ka")));
        assert_eq!(word_at("hey there", 9), None);
        assert_eq!(word_at("a@b", 3), None);
        assert_eq!(word_at("සුභ #ta", "සුභ #ta".len()), Some(("සුභ ".len(), "#ta")));
    }
}
