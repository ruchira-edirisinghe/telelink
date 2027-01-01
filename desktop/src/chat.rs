//! The open chat: messages, the field to write in, stickers, the viewer and the profile.

use crate::sheet::{Sheet, timer_name};
use crate::sound::Recorder;
use crate::style::*;
use crate::window::*;
use crate::{files, store};
use gpui_kit::component::input::Textarea;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::json;
use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use telelink_core::*;

/// Where a message stands among the others of the same person.
#[derive(Clone, Copy)]
struct Place {
    first: bool,
    last: bool,
    group: bool,
}

/// What a message looks like in one line.
pub fn in_short(m: &MessageRow) -> String {
    if !m.text.trim().is_empty() {
        return telelink_core::veiled(&m.text, &m.spans).replace('\n', " ");
    }
    match m.body {
        Body::Photo => "Photo",
        Body::Video => "Video",
        Body::Gif => "GIF",
        Body::Voice => "Voice message",
        Body::VideoNote => "Video message",
        Body::Sticker => "Sticker",
        Body::Emoji => "Emoji",
        Body::Audio => "Music",
        Body::Location => "Location",
        Body::Contact => "Contact",
        Body::Poll => "Poll",
        Body::Call => "Call",
        _ => "File",
    }
    .into()
}

/// Where the addresses in a text are, and what they open.
pub fn links(text: &str) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    let mut at = 0;
    for word in text.split_inclusive(char::is_whitespace) {
        let start = at + word.find(|c: char| !matches!(c, '(' | '[' | '<' | '"' | '\'')).unwrap_or(0);
        let shown = text[start..at + word.len()].trim_end().trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '>', '"', '\'']);
        let low = shown.to_lowercase();
        at += word.len();
        let whole = low.starts_with("https://") || low.starts_with("http://");
        if (whole && shown.len() > 9) || (low.starts_with("www.") && shown.len() > 6) || (low.starts_with("t.me/") && shown.len() > 5) {
            out.push((start..start + shown.len(), if whole { shown.into() } else { format!("https://{shown}") }));
        }
    }
    out
}

/// Bot commands inside a text.
pub fn slashes(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut at = 0;
    for word in text.split_inclusive(char::is_whitespace) {
        let shown = word.trim_end().trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
        if let Some(name) = shown.strip_prefix('/')
            && name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '@'))
        {
            out.push(at..at + shown.len());
        }
        at += word.len();
    }
    out
}

fn only_emoji(text: &str) -> bool {
    !text.is_empty() && text.len() <= 32 && text.chars().all(|c| c as u32 > 0x2190 && !c.is_alphabetic() || matches!(c as u32, 0x200D | 0xFE0F))
}

pub fn size_name(bytes: i64) -> String {
    match bytes {
        ..1_000 => format!("{bytes} B"),
        ..1_000_000 => format!("{} kB", bytes / 1_000),
        ..1_000_000_000 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

impl TeleLink {
    pub fn conversation(&mut self, e: &Engine, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let Some(chat) = self.chat() else {
            let plus = self
                .tap("new-chat", "New chat")
                .h(px(56.))
                .pl(px(17.))
                .pr(px(22.))
                .rounded_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .bg(p.accent)
                .shadow(lifted(&p))
                .text_color(p.on_accent)
                .text_size(self.t(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .hover(|s| s.opacity(0.9))
                .child(icon("plus", p.on_accent, 22.))
                .child("New chat")
                .on_click(cx.listener(|this, _, window, cx| this.open_sheet(Sheet::NewChat, window, cx)));
            return div()
                .flex_1()
                .h_full()
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .child(arrive(self.motion, "no-chat", 0., div().relative().child(self.nothing("art_welcome", "Pick up where you left off", "Choose a chat on the left, or start a new one."))))
                .child(div().absolute().right(px(10.)).bottom(px(10.)).child(arrive(self.motion, "plus-in", 0.08, div().relative().child(plus))))
                .into_any_element();
        };
        let wide = window.viewport_size().width > px(1080.);
        let profile = self.profile.then(|| self.profile_panel(e, &chat, wide, cx));
        if !wide && let Some(profile) = profile {
            return profile;
        }
        let behind = self.behind(&chat.id.to_string(), 28., cx);
        let empty = self.messages.is_empty();
        let far = !empty && (self.apart || self.history.logical_scroll_top().item_ix + 14 < self.messages.len());
        self.far = far;
        let here = cx.entity().downgrade();
        self.history.set_scroll_handler(move |seen, _, cx| {
            let (first, last) = (seen.visible_range.start, seen.visible_range.end);
            // Outside the current update: the list is being scrolled right now.
            let here = here.clone();
            cx.defer(move |cx| {
                let _ = here.update(cx, |this, cx| {
                    if first < 6 {
                        this.with_chat(|e, id| e.load_older(id));
                    }
                    if this.apart && this.target.is_none() && last + 4 > this.messages.len() {
                        this.with_chat(|e, id| e.load_newer(id));
                    }
                    // The list draws itself. Only the button to the newest messages may come or go.
                    let far = !this.messages.is_empty() && (this.apart || first + 14 < this.messages.len());
                    if far != this.far {
                        this.parts.again(crate::part::Place::Chat, cx);
                    }
                });
            });
        });
        let column = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(behind)
            .child(
                div()
                    .size_full()
                    .relative()
                    .flex()
                    .flex_col()
                    // Without bubbles the text needs a calm ground.
                    .when(self.style.plain, |d| d.child(div().absolute().inset_0().rounded(px(28.)).bg(alpha(p.solid, 0.88))))
                    .child(if self.x.chosen.is_empty() { self.chat_head(&chat, cx) } else { self.chosen_bar(&chat, cx) })
                    .children(self.strips(e, &chat, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .relative()
                            .child(arrive(self.motion, ("chat-in", chat.id as u64), 0., div().relative().size_full().child(if empty {
                                div().size_full().flex().items_center().justify_center().child(self.blank_chat(&chat, cx)).into_any_element()
                            } else {
                                list(self.history.clone(), cx.processor(move |this, i, _, cx| this.message(i, cx))).size_full().into_any_element()
                            })))
                            .vertical_scrollbar(&self.history)
                            .child(div().absolute().right(px(16.)).bottom(px(10.)).flex().flex_col().gap(px(12.)).children(self.unseen(&chat, cx)).when(far, |d| {
                                d.child(arrive(
                                    self.motion,
                                    "newest-in",
                                    0.,
                                    self.tap("newest", "Newest messages")
                                        .relative()
                                        .size(px(44.))
                                        .rounded_full()
                                        .bg(p.solid)
                                        .shadow(lifted(&p))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(icon("caret-left", p.accent, 19.).with_transformation(Transformation::rotate(radians(-std::f32::consts::FRAC_PI_2))))
                                        .on_click(cx.listener(|this, _, _, cx| this.newest(cx))),
                                ))
                            })),
                    )
                    .children(self.busy_row(&chat))
                    .children(self.foot(&chat, cx)),
            )
            .children(self.drop_places(cx))
            .on_drag_move::<ExternalPaths>(cx.listener(Self::dragged))
            .on_drop(cx.listener(Self::dropped));
        div().flex_1().min_w_0().h_full().flex().gap(px(12.)).child(column).children(profile).into_any_element()
    }

    fn sponsored(&self, ad: Ad, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let url = ad.url.clone();
        div()
            .mt(px(12.))
            .p(px(14.))
            .rounded(px(20.))
            .bg(p.solid)
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(div().text_size(self.t(13.)).text_color(p.muted).child("Sponsored"))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(ad.title))
            .child(ad.text)
            .when(!url.is_empty(), |d| {
                d.child(self.pill("ad", if ad.button.is_empty() { "Open".into() } else { ad.button }).mt(px(6.)).on_click(cx.listener(move |this, _, _, cx| {
                    this.with_chat(|e, id| e.open_ad(id));
                    files::open_link(&url, cx);
                })))
            })
            .into_any_element()
    }

    fn chat_head(&self, chat: &ChatRow, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let bar = glass(&p).shadow(lifted(&p)).m(px(8.)).flex_none().relative();
        if let Some(found) = &self.finding {
            return self.finder_bar(found, cx);
        }
        let status: Option<String> = chat.activity.clone().or_else(|| (chat.timer > 0).then(|| format!("Messages last {}", timer_name(chat.timer)))).or_else(|| {
            presence(chat)
        });
        let (user, name) = (chat.user_id, chat.title.clone());
        bar.h(px(58.))
            .rounded_full()
            .pl(px(8.))
            .pr(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .when(self.narrow, |d| {
                d.child(self.round("to-chats", "caret-left", "Back to the chats", 38.).on_click(cx.listener(|this, _, _, cx| {
                    this.leave_chat(cx);
                    cx.notify();
                })))
            })
            .child(
                self.tap("details", format!("About {}", chat.title))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .child(face(&p, chat.id, &chat.title, chat.avatar.as_deref(), 42., chat.online))
                    .child(
                        div()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .when(chat.spam, |d| d.child(spam_mark()))
                                    .when(chat.secret.is_some(), |d| d.child(icon("lock-fill", p.accent, 14.)))
                                    .child(div().min_w_0().truncate().text_size(self.t(16.)).line_height(self.t(20.)).font_weight(FontWeight::SEMIBOLD).child(chat.title.clone()))
                                    .children(self.badges(chat.verified, chat.premium, chat.status, 17.)),
                            )
                            .when_some(status, |d, s| {
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .text_size(self.t(13.))
                                        .line_height(self.t(16.))
                                        .text_color(if chat.activity.is_some() || chat.online { p.accent } else { p.muted })
                                        .children(chat.act.map(|a| self.acting(a, p.accent, 0.95)))
                                        .child(div().min_w_0().truncate().child(s)),
                                )
                            }),
                    )
                    .on_click(cx.listener(|this, _, window, cx| if this.profile { this.close_profile(); cx.notify() } else { this.open_profile(window, cx) })),
            )
            .when(chat.kind == ChatKind::Person, |d| {
                d.child(self.soft("call", "phone-fill", "Call").on_click(cx.listener(move |this, _, _, cx| {
                    (this.sheet, this.at) = (Some(Sheet::Call(user, name.clone())), None);
                    cx.notify();
                })))
            })
            .when(chat.scheduled, |d| d.child(self.soft("scheduled", "clock-bold", "Messages to be sent later").on_click(self.to_card(format!("scheduled/{}", chat.id), cx))))
            .when(chat.topics, |d| d.child(self.soft("topics", "article", "Topics").on_click(self.to_card(format!("topics/{}", chat.id), cx))))
            .child(self.soft("find", "magnifying-glass", "Search in this chat").on_click(cx.listener(|this, _, window, cx| {
                this.finding = Some(Findings::default());
                this.finder.update(cx, |f, cx| {
                    f.set_value("", window, cx);
                    f.focus(window, cx);
                });
                cx.notify();
            })))
            .into_any_element()
    }

    /// One message with the title of its day, or the sponsored message at the very end.
    fn message(&mut self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let Some(m) = self.messages.get(i).cloned() else {
            // Telegram's terms: a channel's sponsored message has to stay visible.
            let ad = self.engine.as_ref().zip(self.open).and_then(|(e, id)| e.ad(id));
            return div().px(px(18.)).pb(px(8.)).children(ad.map(|ad| self.sponsored(ad, cx))).into_any_element();
        };
        // The first picture of an album draws all of them.
        let album = |m: &MessageRow| if matches!(m.body, Body::Photo | Body::Video) { m.album } else { 0 };
        let mine = album(&m);
        let from = if mine == 0 { i } else { self.messages[..i].iter().rposition(|o| album(o) != mine).map_or(0, |at| at + 1) };
        if from < i {
            return div().into_any_element();
        }
        let last = if mine == 0 { i } else { i + self.messages[i..].iter().take_while(|o| album(o) == mine).count() - 1 };
        let m = if last > i {
            // The words, the time and the state belong to the whole album.
            let all = &self.messages[i..=last];
            let said = all.iter().find(|o| !o.text.is_empty()).unwrap_or(&m).clone();
            MessageRow { delivery: all[all.len() - 1].delivery, time: all[all.len() - 1].time, buttons: m.buttons.clone(), reactions: m.reactions.clone(), reply: m.reply.clone(), ..said }
        } else {
            m
        };
        let before = i.checked_sub(1).and_then(|i| self.messages.get(i));
        let new_day = before.is_none_or(|b| local(b.time).date_naive() != local(m.time).date_naive());
        let after = self.messages.get(last + 1);
        // Messages of one person that came shortly after each other stand together, with one face at the end.
        let together = |a: &MessageRow, b: &MessageRow| {
            a.outgoing == b.outgoing && a.sender_id == b.sender_id && a.sender == b.sender && a.body != Body::Notice && b.body != Body::Notice && b.time - a.time < 900 && local(a.time).date_naive() == local(b.time).date_naive()
        };
        let place = Place { first: before.is_none_or(|b| !together(b, &m)), last: after.is_none_or(|a| !together(&m, a)), group: self.in_group() || self.style.plain };
        // A sent message gets a new number later; it must not come in a second time.
        let fresh = last + 3 >= self.messages.len() && self.known != 0 && m.id > self.known && (!m.outgoing || self.choices.demo || m.delivery == Delivery::Sending);
        let lit = self.lit.is_some_and(|id| self.messages[i..=last].iter().any(|o| o.id == id));
        let choosing = !self.x.chosen.is_empty() && m.body != Body::Notice;
        let ids: Vec<i64> = self.messages[i..=last].iter().map(|o| o.id).collect();
        let on = choosing && ids.iter().all(|id| self.x.chosen.contains(id));
        let row = div().relative().when(choosing, |d| d.pl(px(34.))).child(self.bubble(&m, place, cx)).when(choosing, |d| {
            // Every click chooses now, whatever is under it.
            d.child(
                self.tap(("choose", m.id as u64), if on { "Leave this message out" } else { "Choose this message" })
                    .absolute()
                    .inset_0()
                    .occlude()
                    .flex()
                    .items_center()
                    .child(if on { icon("check-circle-fill", p.accent, 24.) } else { icon("check-circle", p.muted, 24.) })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let whole = ids.iter().all(|id| this.x.chosen.contains(id));
                        let turn: Vec<i64> = ids.iter().copied().filter(|id| this.x.chosen.contains(id) == whole).collect();
                        turn.into_iter().for_each(|id| this.choose(id));
                        cx.notify();
                    })),
            )
        });
        div()
            .px(px(14.))
            .when(on, |d| d.bg(alpha(p.accent, 0.14)).rounded(px(20.)))
            .when(lit, |d| d.bg(alpha(p.accent, 0.22)).rounded(px(20.)))
            .when(new_day, |d| {
                d.child(
                    div()
                        .py(px(12.))
                        .flex()
                        .justify_center()
                        .child(div().px(px(12.)).py(px(4.)).rounded_full().bg(alpha(p.solid, 0.75)).text_size(self.t(13.)).text_color(p.muted).font_weight(FontWeight::MEDIUM).child(day_name(m.time))),
                )
            })
            .child(arrive(self.motion && fresh, ("new", m.id as u64), 0., row))
            .into_any_element()
    }

    fn blank_chat(&self, chat: &ChatRow, cx: &mut Context<Self>) -> AnyElement {
        if chat.kind == ChatKind::Bot {
            return div()
                .flex()
                .flex_col()
                .items_center()
                .child(self.nothing("art_empty", "Say hello to this bot", "Press Start and it will answer."))
                .child(self.pill("start", "Start").on_click(cx.listener(|this, _, _, _| this.with_chat(|e, id| e.start_bot(id)))))
                .into_any_element();
        }
        if self.target.is_some() {
            return self.dots(self.p.accent);
        }
        self.nothing("art_empty", "Nothing here yet", format!("Say hello to {}.", first_name(&chat.title)))
    }

    /// Shows a message however far back it is.
    pub fn jump(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(i) = self.messages.iter().position(|m| m.id == id) {
            // An album is one row, drawn by its first picture.
            let album = self.messages[i].album;
            let i = if album == 0 { i } else { self.messages[..i].iter().rposition(|m| m.album != album).map_or(0, |at| at + 1) };
            // One message above it stays visible, so it does not hide under the bar.
            self.history.scroll_to(ListOffset { item_ix: i.saturating_sub(1), offset_in_item: px(0.) });
            (self.target, self.lit) = (None, Some(id));
            self.later(1600, cx, move |this, _| {
                if this.lit == Some(id) {
                    this.lit = None;
                }
            });
            return cx.notify();
        }
        if self.target == Some(id) {
            return; // Still on its way.
        }
        self.target = Some(id);
        if let (Some(e), Some(chat)) = (self.engine.clone(), self.open) {
            e.go_to(chat, id);
            self.load(&e, chat);
        }
        self.later(8000, cx, move |this, cx| {
            if this.target == Some(id) {
                this.target = None;
                this.tell("That message could not be found.", cx);
            }
        });
        cx.notify();
    }

    fn newest(&mut self, cx: &mut Context<Self>) {
        if let (Some(e), Some(chat)) = (self.engine.clone(), self.open) {
            self.target = None;
            e.go_to_newest(chat);
            self.load(&e, chat);
        }
        self.history.scroll_to_end();
        cx.notify();
    }

    // Bubbles

    fn bubble(&self, m: &MessageRow, place: Place, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        // The plain style has no bubbles: everybody stands on the left, under their name.
        let plain = self.style.plain;
        let named = place.group && place.first && (!m.outgoing || plain);
        if m.body == Body::Notice {
            let text = if m.sender.trim().is_empty() { m.text.clone() } else { format!("{}: {}", m.sender, m.text) };
            return div().py(px(8.)).flex().justify_center().child(div().px(px(12.)).py(px(3.)).rounded_full().bg(alpha(p.solid, 0.7)).text_size(self.t(13.)).text_color(p.muted).child(text)).into_any_element();
        }
        let mine = m.outgoing && !plain;
        let (ink, quiet): (Rgba, Rgba) = if mine { (p.on_mine, p.mine_muted) } else { (p.text, p.muted) };
        // Next to the others of a run the corners are sharper, and the last one has the tail.
        let tight = px(self.corners.min(6.));
        let big = px(self.corners);
        let (top_edge, below) = (if place.first { big } else { tight }, if place.last { px(0.) } else { tight });
        // One emoji by itself is large and moves.
        let lone = m.body == Body::Emoji && self.style.big;
        let bare = lone || matches!(m.body, Body::Sticker | Body::VideoNote);
        let picture = matches!(m.body, Body::Photo | Body::Video | Body::Gif);
        let mark = match m.delivery {
            Delivery::Sending => Some(("clock-bold", quiet)),
            Delivery::Sent => Some(("check-bold", quiet)),
            Delivery::Read => Some(("checks-bold", if bare || plain { p.accent } else { p.read })),
            Delivery::Failed => Some(("warning-circle-bold", if bare { p.danger } else { rgb(UNREAD) })),
            Delivery::Received => None,
        };
        let faint = if bare { p.muted } else { quiet };
        let worded = !m.text.trim().is_empty() && !lone && !matches!(m.body, Body::Poll | Body::Call);
        let card = m.link.as_ref().is_some_and(|l| !l.title.is_empty() || !l.text.is_empty());
        // The time stands beside the last line of a text, or on the picture.
        let above = picture && m.above && worded;
        let beside = worded && !card && !bare && !above;
        let over = picture && (!worded || above) && !card;
        let mut inside = div().relative().flex().flex_col();
        if named || m.forwarded.is_some() || m.reply.is_some() {
            inside = inside.child(
                div()
                    .px(px(12.))
                    .pt(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .when(named, |d| {
                        let green = if p.dark { rgb(0x6CC25F) } else { rgb(0x2A6E22) };
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .child(div().min_w_0().truncate().text_size(self.t(14.)).font_weight(FontWeight::SEMIBOLD).text_color(name_ink(&p, m.sender_id, m.accent)).child(if m.sender.is_empty() && m.outgoing { "You".into() } else { m.sender.clone() }))
                                .children(self.badges(m.verified, m.premium, m.status, 14.))
                                .when(!m.role.is_empty(), |d| {
                                    d.child(div().flex_none().px(px(7.)).rounded_full().bg(alpha(green, if p.dark { 0.17 } else { 0.13 })).text_color(green).text_size(self.t(12.)).font_weight(FontWeight::MEDIUM).child(m.role.clone()))
                                }),
                        )
                    })
                    .when_some(m.forwarded.clone(), |d, from| {
                        let (who, message) = (m.origin, m.origin_message);
                        let line = self.tap(("origin", m.id as u64), format!("Forwarded from {from}")).text_size(self.t(13.)).font_weight(FontWeight::MEDIUM).text_color(faint).child(format!("Forwarded from {from}"));
                        d.child(if who == 0 {
                            line.cursor_default()
                        } else {
                            line.hover(|s| s.opacity(0.75)).on_click(cx.listener(move |this, _, _, cx| {
                                if who > 0 {
                                    this.card(format!("person/{who}"), cx);
                                } else if let Some(e) = &this.engine {
                                    e.follow(if message != 0 { format!("at:{who}/{message}") } else { format!("chat:{who}") });
                                }
                            }))
                        })
                    })
                    .when_some(m.reply.clone(), |d, r| {
                        let to = r.message_id;
                        d.child(
                            self.tap(("answered", m.id as u64), "Go to the answered message")
                                .px(px(10.))
                                .py(px(5.))
                                .rounded(px(12.))
                                .bg(alpha(faint, 0.18))
                                .child(div().text_size(self.t(13.)).font_weight(FontWeight::SEMIBOLD).truncate().child(if r.sender.trim().is_empty() { "Reply".into() } else { r.sender }))
                                .child(div().text_size(self.t(14.)).text_color(faint).truncate().child(self.hushed(&r.text.replace('\n', " "), faint)))
                                .on_click(cx.listener(move |this, _, _, cx| this.jump(to, cx))),
                        )
                    }),
            );
        }
        if above {
            inside = inside.child(div().px(px(12.)).pt(px(6.)).pb(px(3.)).child(self.said(m, "", 15., cx)));
        }
        inside = match m.body {
            Body::Photo | Body::Video | Body::Gif => inside.child(self.preview(m, cx)),
            Body::Emoji if lone => inside.child(self.lone(m, cx)),
            Body::Sticker | Body::VideoNote => inside.child(self.sticker(m, cx)),
            Body::Voice => inside.child(div().px(px(14.)).pt(px(9.)).child(self.voice(m, ink, quiet, cx))),
            Body::Audio | Body::File => inside.child(div().px(px(14.)).pt(px(10.)).child(self.file(m, ink, quiet, cx))),
            Body::Location => inside.child(div().px(px(14.)).pt(px(10.)).child(self.place(m, ink, quiet, cx))),
            Body::Contact => inside.children(m.media.as_ref().map(|c| {
                let user = c.user_id;
                self.tap(("contact", m.id as u64), format!("Open {}", c.name))
                    .px(px(14.))
                    .pt(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .child(face(&p, c.user_id, &c.name, None, 44., false))
                    .child(div().child(div().font_weight(FontWeight::SEMIBOLD).child(c.name.clone())).child(div().text_size(self.t(14.)).text_color(quiet).child(c.detail.clone())))
                    .on_click(cx.listener(move |this, _, _, _| {
                        if let (Some(e), true) = (&this.engine, user != 0) {
                            e.open_person(user);
                        }
                    }))
            })),
            Body::Poll => inside.child(div().px(px(14.)).pt(px(10.)).child(self.ballot(m, ink, quiet, cx))),
            Body::Call => inside.child(
                div()
                    .px(px(14.))
                    .pt(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(icon(if m.text.to_lowercase().contains("video") { "video-camera-fill" } else { "phone-fill" }, ink, 20.))
                    .child(if m.seconds > 0 { format!("{}, {}", m.text, length(m.seconds)) } else { m.text.clone() }),
            ),
            _ => inside,
        };
        if worded && !above {
            let large = self.style.big && m.body == Body::Text && only_emoji(&m.text);
            // Room for the time at the end of the last line. If it does not fit there, it gets a line of its own.
            let room = if beside && !large { self.gap_for(m) } else { String::new() };
            let top = px(if named || m.forwarded.is_some() || m.reply.is_some() { 2. } else { 6. });
            inside = inside.child(div().px(px(12.)).pt(top).when(beside, |d| d.pb(px(6.))).when(large, |d| d.text_size(self.t(38.)).line_height(self.t(48.)).pb(px(18.))).child(self.said(m, &room, if large { 38. } else { 15. }, cx)));
        }
        if let Some(l) = m.link.as_ref().filter(|l| !l.title.is_empty() || !l.text.is_empty()) {
            let url = l.url.clone();
            let here = cx.entity().downgrade();
            inside = inside.child(
                div().px(px(14.)).pt(px(7.)).child(
                    self.tap(("card", m.id as u64), format!("Open {}", l.url))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(14.))
                        .bg(alpha(quiet, 0.16))
                        .hover(|s| s.bg(alpha(quiet, 0.26)))
                        .when(!l.site.is_empty(), |d| d.child(div().text_size(self.t(13.)).font_weight(FontWeight::SEMIBOLD).text_color(quiet).child(l.site.clone())))
                        .when(!l.title.is_empty(), |d| d.child(div().font_weight(FontWeight::SEMIBOLD).child(l.title.clone())))
                        .when(!l.text.is_empty(), |d| d.child(div().text_size(self.t(14.)).max_h(px(80.)).overflow_hidden().child(l.text.clone())))
                        .on_click(move |_, _, cx| {
                            let _ = here.update(cx, |this, _| if let Some(e) = &this.engine { e.open_link(url.clone(), String::new()) });
                        }),
                ),
            );
        }
        inside = inside.child(
            div().flex().justify_end().when(beside || over, |d| d.absolute().right_0().bottom_0()).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .pl(px(14.))
                    .pr(px(10.))
                    .pt(px(2.))
                    .pb(px(5.))
                    .when(bare, |d| d.px(px(9.)).py(px(3.)).rounded_full().bg(p.solid))
                    .when(over, |d| d.m(px(7.)).px(px(8.)).py(px(2.)).rounded_full().bg(rgba(0x00000099)))
                    .text_size(self.t(12.))
                    .line_height(self.t(16.))
                    .text_color(if over { rgb(0xFFFFFF) } else { faint })
                    .when(m.effect != 0, |d| {
                        let id = m.id;
                        d.child(self.tap(("effect-again", id as u64), "Play the effect again").child(icon("sparkle", if over { rgb(0xFFFFFF) } else { faint }, 13.)).on_click(cx.listener(move |this, _, _, _| this.with_chat(|e, chat| e.tapped(chat, id)))))
                    })
                    .when(m.pinned, |d| d.child(icon("push-pin-fill", if over { rgb(0xFFFFFF) } else { faint }, 11.)))
                    .when(m.views > 0, |d| d.child(icon("eye", if over { rgb(0xFFFFFF) } else { faint }, 13.)).child(many(m.views)))
                    .when(!m.signature.is_empty(), |d| d.child(div().max_w(px(140.)).truncate().child(m.signature.clone())))
                    .when(m.edited, |d| d.child("edited"))
                    .child(clock(m.time))
                    .when_some(mark, |d, (name, color)| d.child(icon(name, if over { rgb(0xFFFFFF) } else { color }, 14.))),
            ),
        );
        if m.thread {
            let id = m.id;
            let text = match m.answers { 0 => "Leave a comment".into(), 1 => "1 comment".into(), n => format!("{} comments", many(n)) };
            inside = inside.child(
                self.tap(("comments", m.id as u64), text.clone())
                    .mx(px(6.))
                    .mb(px(6.))
                    .px(px(9.))
                    .py(px(7.))
                    .rounded(px(12.))
                    .bg(alpha(p.accent, 0.1))
                    .hover(|s| s.bg(alpha(p.accent, 0.2)))
                    .text_color(p.accent)
                    .text_size(self.t(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon("chat-circle", p.accent, 17.))
                    .child(div().flex_1().child(text))
                    .child(icon("caret-right", p.accent, 12.))
                    .on_click(cx.listener(move |this, _, _, _| this.with_chat(|e, chat| e.open_comments(chat, id)))),
            );
        }
        let row = m.clone();
        let twice = m.clone();
        let body = inside
            .id(("message", m.id as u64))
            .max_w(px(500.))
            .when(picture, |d| d.w(px(340.)))
            .when(!bare && !plain, |d| if m.outgoing { d.bg(p.own()) } else { d.bg(p.theirs) })
            // Without bubbles every message still lies on a card of its own, or light looks would run together.
            .when(!bare && plain, |d| d.bg(if m.outgoing { mix(p.theirs, p.accent, if p.dark { 0.2 } else { 0.13 }) } else { p.theirs }).shadow(resting(&p)))
            .when(!bare && !plain && !p.dark, |d| d.shadow(vec![BoxShadow { color: hsla(0., 0., 0., 0.10), offset: point(px(0.), px(1.)), blur_radius: px(1.5), spread_radius: px(0.), inset: false }]))
            .map(|d| {
                if plain {
                    d.rounded(big)
                } else if m.outgoing {
                    d.rounded_l(big).rounded_tr(top_edge).rounded_br(below)
                } else {
                    d.rounded_r(big).rounded_tl(top_edge).rounded_bl(below)
                }
            })
            .overflow_hidden()
            .text_color(if bare { p.text } else { ink })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| this.message_menu_at(&row, e.position, cx)),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                // The second click may also mark words.
                if e.click_count() != 2 || this.x.picked.is_some() {
                    return;
                }
                if this.pref("double-click") == "react" {
                    this.react(&twice, &this.pref("heart"), false, cx);
                } else if this.engine.as_ref().and_then(|e| e.chat(twice.chat_id)).is_some_and(|c| c.can_send) {
                    this.answer_to(&twice, None, window, cx);
                }
            }));
        // The tail points at whoever wrote it.
        let tail = (place.last && !bare && !plain).then(|| {
            let (name, color) = if m.outgoing { ("tail-right", p.mine_to) } else { ("tail-left", p.theirs) };
            icon(name, color, 14.).absolute().bottom_0().map(|t| if m.outgoing { t.right(px(-7.)) } else { t.left(px(-7.)) })
        });
        let seen = place.group && !mine;
        // One click to pass a post on.
        let channel = self.chat().is_some_and(|c| c.id == m.chat_id && c.kind == ChatKind::Channel && !c.protected);
        let share = (self.style.share && channel && !m.once && m.delivery != Delivery::Sending).then(|| {
            let to = Sheet::Forward(m.chat_id, vec![m.id]);
            div().absolute().right(px(-46.)).bottom(px(2.)).child(
                self.round(("share", m.id as u64), "arrow-bend-up-right", "Forward", 36.).bg(p.solid).shadow(resting(&p)).on_click(cx.listener(move |this, _, window, cx| this.open_sheet(to.clone(), window, cx))),
            )
        });
        div()
            .relative()
            .flex()
            .flex_col()
            .map(|d| if mine { d.items_end().pr(px(6.)).pl(px(50.)) } else { d.items_start().pr(px(50.)).pl(px(if seen { 48. } else { 6. })) })
            .mt(px(if place.first { 9. } else { 3. }))
            .child(div().relative().children(tail).child(body).children(share))
            .children(m.buttons.iter().enumerate().map(|(r, row)| {
                div().w_full().max_w(px(400.)).pt(px(5.)).flex().gap(px(5.)).children(row.iter().enumerate().map(|(i, b)| {
                    let (id, press) = (m.id, b.clone());
                    self.tap(SharedString::from(format!("button-{id}-{r}-{i}")), b.text.clone())
                        .flex_1()
                        .min_h(px(40.))
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(14.))
                        .bg(p.solid)
                        .hover(|s| s.bg(mix(p.solid, p.accent, 0.16)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_center()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(b.text.clone())
                        .on_click(cx.listener(move |this, _, _, _| this.with_chat(|e, chat| e.press_button(chat, id, press.clone()))))
                }))
            }))
            .when(!m.reactions.is_empty(), |d| {
                d.child(div().relative().flex().flex_wrap().gap(px(5.)).pt(px(4.)).children(m.reactions.iter().enumerate().map(|(i, r)| {
                    let (row, key) = (m.clone(), r.key.clone());
                    let (held, paid) = ((m.clone(), r.key.clone()), r.paid);
                    let flying = self.bursts.iter().filter(|b| b.1 == m.id && b.2 == r.key).map(|b| burst(b.0, &r.emoji)).collect::<Vec<_>>();
                    let ink = if r.mine { p.on_accent } else { p.text };
                    self.tap(SharedString::from(format!("reaction-{}-{i}", m.id)), format!("{} {}", r.emoji, r.count))
                        .relative()
                        .pl(px(7.))
                        .pr(px(10.))
                        .py(px(3.))
                        .rounded_full()
                        .bg(if r.mine { p.accent } else { p.solid })
                        .shadow(resting(&p))
                        .text_color(ink)
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_size(self.t(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(if r.paid { icon("star-fill", if r.mine { p.on_accent } else { p.accent }, 17.).into_any_element() } else { self.emoji(&r.key, &r.emoji, 20., r.key != r.emoji, ink) })
                        .child(r.count.to_string())
                        .children(flying.into_iter().map(deferred))
                        .children(self.at_reaction(m.id, &r.key))
                        // Paid ones cost Stars, and nothing is bought here.
                        .when(!paid, |d| {
                            d.on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                let (m, key) = held.clone();
                                this.press(cx, move |this, cx| this.react(&m, &key, true, cx));
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !std::mem::take(&mut this.held) {
                                    this.react(&row, &key, false, cx);
                                }
                            }))
                        })
                })))
            })
            .when(seen && place.last, |d| {
                let me = self.me();
                let (who, photo) = if m.outgoing && m.face.is_none() { (me.0, me.2) } else { (m.sender_id, m.face.clone().or_else(|| self.engine.as_ref()?.chat(m.chat_id).filter(|c| c.id > 0)?.avatar)) };
                d.child(
                    self.tap(("face", m.id as u64), format!("About {}", m.sender))
                        .absolute()
                        .left_0()
                        .bottom_0()
                        .child(face(&p, who, if m.outgoing { &me.1 } else { &m.sender }, photo.as_deref(), 36., false))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if who > 0 {
                                this.card(format!("person/{who}"), cx);
                            }
                        })),
                )
            })
            .into_any_element()
    }

    /// Hard spaces as wide as the time under a message.
    fn gap_for(&self, m: &MessageRow) -> String {
        let mark = if m.delivery == Delivery::Received { 0. } else { 18. };
        let wide = (clock(m.time).len() as f32 * 6.6 + if m.edited { 40. } else { 0. } + if m.views > 0 { 18. + many(m.views).len() as f32 * 7. } else { 0. } + if m.pinned { 15. } else { 0. } + (m.signature.chars().count() as f32 * 6.6).min(144.)) * self.scale + mark + 6.;
        format!(" {}", "\u{a0}".repeat((wide / self.gap).ceil() as usize))
    }

    fn disc(&self, name: &str, size: f32) -> Div {
        div().size(px(size)).rounded_full().bg(rgba(0x00000099)).flex().items_center().justify_center().child(icon(name, white(), size * 0.46))
    }

    fn moving(&self, media: &Media) -> Div {
        let part = if media.size > 0 { (media.moved * 100 / media.size).clamp(0, 100) } else { 0 };
        div().px(px(12.)).py(px(6.)).rounded_full().bg(rgba(0x00000099)).text_color(white()).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(format!("{part}%"))
    }

    fn preview(&self, m: &MessageRow, cx: &mut Context<Self>) -> AnyElement {
        let media = m.media.clone().unwrap_or_default();
        let ratio = if media.width > 0 && media.height > 0 { (media.width as f32 / media.height as f32).clamp(0.62, 1.9) } else { 1.25 };
        // A thin edge of the bubble stays around it.
        let edge = if self.style.plain { 0. } else { 4. };
        let (wide, round) = (340. - 2. * edge, px((self.corners - edge).max(4.)));
        let album: Vec<&MessageRow> = if m.album != 0 && m.body != Body::Gif && self.open == Some(m.chat_id) { self.messages.iter().filter(|o| o.album == m.album && matches!(o.body, Body::Photo | Body::Video)).collect() } else { vec![] };
        if album.len() > 1 {
            // Two in a row; an odd one takes a row of its own.
            let half = (wide - 4.) / 2.;
            let odd = album.len() % 2 == 1;
            return div()
                .p(px(edge))
                .flex()
                .flex_wrap()
                .gap(px(4.))
                .children(album.into_iter().enumerate().map(|(i, o)| {
                    let row = o.clone();
                    let size = if odd && i == 0 { size(px(wide), px(wide * 0.62)) } else { size(px(half), px(half)) };
                    div()
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                // The menu of this picture, not of the whole album.
                                cx.stop_propagation();
                                this.message_menu_at(&row, e.position, cx);
                            }),
                        )
                        .child(self.framed(o, size, px(12.), cx))
                }))
                .into_any_element();
        }
        div().p(px(edge)).child(self.framed(m, size(px(wide), px(wide / ratio)), round, cx)).into_any_element()
    }

    /// A photo or video in a frame of this size.
    fn framed(&self, m: &MessageRow, size: Size<gpui_kit::Pixels>, round: gpui_kit::Pixels, cx: &mut Context<Self>) -> Tap {
        let p = self.p;
        let media = m.media.clone().unwrap_or_default();
        let row = m.clone();
        let (bared, from) = if m.spoiler { self.uncovered(m.chat_id, m.id) } else { (1., None) };
        let covered = bared == 0.;
        let small = size.width < px(200.);
        let frame = self
            .tap(("picture", m.id as u64), if m.body == Body::Photo { "Photo" } else { "Video" })
            .relative()
            .w(size.width)
            .h(size.height)
            .rounded(round)
            .bg(alpha(p.muted, 0.22))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(move |this, _, window, cx| {
                if covered {
                    this.uncover(row.chat_id, row.id, window);
                    return cx.notify();
                }
                this.view(&row, window, cx)
            }));
        if covered {
            return frame
                .child(self.veiled(media.thumb.as_deref().or(media.path.as_deref().filter(|_| m.body == Body::Photo)), round, 0., None))
                .child(div().px(px(12.)).py(px(4.)).rounded_full().bg(rgba(0x00000099)).text_color(white()).text_size(px(13.)).relative().child(if small { "Spoiler" } else { "Spoiler. Click to show it" }));
        }
        if m.once {
            return frame
                .bg(linear_gradient(135., linear_color_stop(p.sea, 0.), linear_color_stop(p.sand, 1.)))
                .flex_col()
                .gap(px(9.))
                .child(self.disc("fire-fill", 56.))
                .child(div().px(px(12.)).py(px(4.)).rounded_full().bg(rgba(0x00000099)).text_color(white()).text_size(px(13.)).child(if m.outgoing { "Sent to be seen once" } else { "Click to see it once" }));
        }
        let shown = if m.body == Body::Photo { media.path.clone().or(media.thumb.clone()) } else { media.thumb.clone() };
        let veil = (bared < 1.).then(|| self.veiled(media.thumb.as_deref().or(shown.as_deref()), round, bared, from));
        frame
            .children(shown.map(|f| img(PathBuf::from(f)).absolute().inset_0().size_full().rounded(round).object_fit(ObjectFit::Cover)))
            .map(|d| {
                if media.active && media.path.is_none() {
                    d.child(self.moving(&media))
                } else if m.body != Body::Photo {
                    d.child(self.disc("play-fill", 56.))
                } else if media.file == 0 && media.path.is_none() {
                    d.child(icon("image-fill", p.muted, 40.))
                } else if media.path.is_none() {
                    d.child(self.disc("download-simple", 56.))
                } else {
                    d
                }
            })
            .when(m.body == Body::Video, |d| {
                d.child(div().absolute().top(px(9.)).left(px(9.)).px(px(8.)).py(px(2.)).rounded_full().bg(rgba(0x00000099)).text_color(white()).text_size(px(12.)).child(length(m.seconds)))
            })
            .children(veil)
    }

    /// One emoji by itself. A click plays it for everybody in the chat, as far as Telegram does.
    fn lone(&self, m: &MessageRow, cx: &mut Context<Self>) -> AnyElement {
        const WIDE: f32 = 118.;
        let (chat, id) = (m.chat_id, m.id);
        // A custom one has its picture even if the others come from this computer.
        let art = (self.style.art || !m.spans.is_empty()).then(|| m.media.as_ref().and_then(moving_part).or_else(|| self.art_of(&m.text))).flatten();
        let rolls = m.seconds > 0;
        let reel = art.filter(|_| !rolls || self.motion).and_then(|a| self.reel(&a, WIDE, rolls || self.style.play, self.p.text));
        self.tap(("lone", id as u64), m.text.clone())
            .relative()
            .min_w(px(WIDE))
            .h(px(WIDE + 12.))
            .flex()
            .items_center()
            .justify_center()
            .map(|d| match reel {
                Some(r) => d.child(self.film_view(&r, WIDE, Some(if rolls { self.since(id) } else { self.moved(id) }))),
                None => d.text_size(px(84.)).line_height(px(WIDE)).child(if rolls && !self.motion { format!("{} {}", m.text, m.seconds) } else { m.text.clone() }),
            })
            .children(self.at_message(id, m.outgoing, WIDE, WIDE + 12.))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(e) = &this.engine {
                    e.tapped(chat, id);
                }
                if !rolls {
                    this.move_again(id);
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn sticker(&self, m: &MessageRow, cx: &mut Context<Self>) -> AnyElement {
        let Some(media) = m.media.clone() else { return div().into_any_element() };
        let note = m.body == Body::VideoNote;
        let reel = (!note).then(|| moving_part(&media)).flatten().and_then(|a| self.reel(&a, 180., self.style.play, self.p.text));
        // Until a moving one is drawn, its still picture is there.
        let still = if !note && media.path.as_ref().is_some_and(|f| f.ends_with(".webp")) { media.path.clone() } else { media.thumb.clone() };
        let row = m.clone();
        self.tap(("sticker", m.id as u64), if note { "Video message" } else { "Sticker" })
            .size(px(180.))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .children(reel.as_ref().map(|r| self.film_view(r, 180., None)))
            .children(still.filter(|_| reel.is_none()).map(|f| {
                let i = img(PathBuf::from(f)).size_full();
                if note { i.rounded_full().object_fit(ObjectFit::Cover) } else { i.object_fit(ObjectFit::Contain) }
            }))
            .children(self.at_message(m.id, m.outgoing, 180., 180.))
            .when(note, |d| d.child(div().absolute().inset_0().flex().items_center().justify_center().child(if media.active { self.moving(&media) } else { self.disc("play-fill", 54.) })))
            .on_click(cx.listener(move |this, _, window, cx| {
                if note {
                    this.view(&row, window, cx);
                } else if let Some(e) = &this.engine {
                    e.tapped(row.chat_id, row.id);
                }
            }))
            .into_any_element()
    }

    fn handle(&self, m: &MessageRow, picture: &str, label: &'static str, ink: Rgba) -> Tap {
        let (back, tone) = if m.outgoing && !self.style.plain { (alpha(ink, 0.2), ink) } else { (alpha(self.p.accent, 0.16), self.p.accent) };
        let media = m.media.clone().unwrap_or_default();
        let base = self.tap(("handle", m.id as u64), label).size(px(46.)).flex_none().rounded_full().bg(back).flex().items_center().justify_center();
        if media.active {
            let part = if media.size > 0 { media.moved * 100 / media.size } else { 0 };
            base.child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(tone).child(format!("{part}%")))
        } else {
            base.child(icon(picture, tone, 21.))
        }
    }

    pub fn play(&mut self, m: &MessageRow, cx: &mut Context<Self>) {
        let media = m.media.clone().unwrap_or_default();
        let Some(path) = media.path else {
            if let (Some(e), true) = (&self.engine, media.file != 0) {
                e.download(media.file);
            }
            return;
        };
        let new = self.player.path.as_deref() != Some(&path);
        let speed = self.pref("speed").parse().unwrap_or(1.);
        if let Err(e) = self.player.toggle(&path, speed) {
            return self.tell(format!("That could not be played: {e}"), cx);
        }
        if new {
            // Tells the sender it was heard. Anything that disappears starts its time now.
            if let (Some(e), false) = (&self.engine, m.outgoing) {
                e.open_content(m.chat_id, m.id);
            }
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(90)).await;
                    let more = this.update(cx, |this, cx| {
                        // Nothing moves while it is paused.
                        if this.player.playing() || this.player.ended() {
                            cx.notify();
                        }
                        if this.player.ended() {
                            this.player.stop();
                        }
                        this.player.path.as_deref() == Some(&path)
                    });
                    if !more.unwrap_or(false) {
                        break;
                    }
                }
            })
            .detach();
        }
        cx.notify();
    }

    fn voice(&self, m: &MessageRow, ink: Rgba, quiet: Rgba, cx: &mut Context<Self>) -> AnyElement {
        let media = m.media.clone().unwrap_or_default();
        let mine = media.path.is_some() && self.player.path == media.path;
        let playing = mine && self.player.playing();
        let place = if mine { self.player.place() } else { 0. };
        let most = media.waveform.iter().copied().max().unwrap_or(1).max(1) as f32;
        const N: usize = 38;
        let row = m.clone();
        div()
            .flex()
            .items_center()
            .gap(px(11.))
            .child(self.handle(m, if playing { "pause-fill" } else { "play-fill" }, if playing { "Pause" } else { "Play voice message" }, ink).on_click(cx.listener(move |this, _, _, cx| this.play(&row, cx))))
            .child(
                div()
                    .child(div().h(px(28.)).flex().items_center().children((0..N).map(|i| {
                        let v = if media.waveform.is_empty() { 0.2 } else { media.waveform[i * media.waveform.len() / N] as f32 / most };
                        let on = mine && i as f32 / N as f32 <= place;
                        div()
                            .id(("bar", i))
                            .h_full()
                            .w(px(5.))
                            .flex()
                            .items_center()
                            .child(div().w(px(3.)).h(px(3.5 + 24. * v)).rounded_full().bg(if on { ink } else { alpha(quiet, 0.6) }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if mine {
                                    this.player.seek(i as f32 / N as f32);
                                    cx.notify();
                                }
                            }))
                    })))
                    .child(div().text_size(self.t(13.)).text_color(quiet).child(length(if mine { (m.seconds as f32 * place) as u32 } else { m.seconds }))),
            )
            .when(mine, |d| {
                let speed = if self.player.speed == 1.5 { "1.5x".into() } else { format!("{}x", self.player.speed as u32) };
                d.child(self.tap(("speed", m.id as u64), "Playback speed").px(px(9.)).py(px(4.)).rounded_full().bg(alpha(quiet, 0.25)).text_size(self.t(13.)).font_weight(FontWeight::SEMIBOLD).child(speed).on_click(cx.listener(|this, _, _, cx| {
                    this.player.faster();
                    if let Some(e) = &this.engine {
                        e.set_pref("speed".into(), this.player.speed.to_string());
                    }
                    cx.notify();
                })))
            })
            .into_any_element()
    }

    fn file(&self, m: &MessageRow, ink: Rgba, quiet: Rgba, cx: &mut Context<Self>) -> AnyElement {
        let media = m.media.clone().unwrap_or_default();
        let song = m.body == Body::Audio;
        let playing = song && media.path.is_some() && self.player.path == media.path && self.player.playing();
        let (picture, label) = match (&media.path, song) {
            _ if playing => ("pause-fill", "Pause"),
            (_, true) => ("play-fill", "Play"),
            (None, _) => ("download-simple", "Download"),
            _ => ("file-fill", "Open"),
        };
        let mut detail: Vec<String> = Vec::new();
        if !media.detail.trim().is_empty() {
            detail.push(media.detail.clone());
        }
        if song {
            detail.push(length(m.seconds));
        }
        if media.size > 0 {
            detail.push(size_name(media.size));
        }
        let row = m.clone();
        let path = media.path.clone();
        div()
            .flex()
            .items_center()
            .gap(px(11.))
            .child(self.handle(m, picture, label, ink).on_click(cx.listener(move |this, _, _, cx| match &path {
                Some(path) if !song => this.open_file(PathBuf::from(path), cx),
                _ => this.play(&row, cx),
            })))
            .child(
                div()
                    .min_w_0()
                    .max_w(px(300.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(if media.name.is_empty() { "File".into() } else { media.name }))
                    .child(div().text_size(self.t(13.)).text_color(quiet).truncate().child(detail.join(", "))),
            )
            .into_any_element()
    }

    /// Documents, pictures, sound and films open. Everything else could be a program, so it is only shown in its folder.
    fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        files::mark_foreign(&path);
        if files::is_plain(&path) {
            cx.open_with_system(&path);
        } else {
            cx.reveal_path(&path);
            self.tell("This kind of file could run a program, so it is only shown in its folder. Open it there if you trust the sender.", cx);
        }
    }

    fn place(&self, m: &MessageRow, ink: Rgba, quiet: Rgba, _: &mut Context<Self>) -> AnyElement {
        let at = m.media.clone().unwrap_or_default();
        let (back, tone) = if m.outgoing && !self.style.plain { (alpha(ink, 0.2), ink) } else { (alpha(self.p.accent, 0.16), self.p.accent) };
        let url = format!("https://www.openstreetmap.org/?mlat={0}&mlon={1}#map=16/{0}/{1}", at.latitude, at.longitude);
        self.tap(("place", m.id as u64), "Open in maps")
            .flex()
            .items_center()
            .gap(px(11.))
            .child(div().size(px(46.)).rounded_full().bg(back).flex().items_center().justify_center().child(icon("map-pin-fill", tone, 23.)))
            .child(
                div()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(if at.name.is_empty() { "Location".into() } else { at.name }))
                    .child(div().text_size(self.t(13.)).text_color(quiet).child(if at.detail.is_empty() { "Open in maps".into() } else { at.detail })),
            )
            .on_click(move |_, _, cx| files::open_link(&url, cx))
            .into_any_element()
    }

    fn ballot(&self, m: &MessageRow, ink: Rgba, quiet: Rgba, cx: &mut Context<Self>) -> AnyElement {
        let Some(poll) = m.poll.clone() else { return div().into_any_element() };
        let voted = poll.options.iter().any(|o| o.chosen);
        let open = !voted && !poll.closed;
        let id = m.id;
        let picks = self.votes.get(&id).cloned().unwrap_or_default();
        let count = if poll.voters == 1 { "1 vote".into() } else { format!("{} votes", poll.voters) };
        let link = |name: &'static str, text: String| self.tap((name, id as u64), text.clone()).text_size(self.t(14.)).font_weight(FontWeight::SEMIBOLD).child(text);
        div()
            .min_w(px(250.))
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(div().text_size(self.t(16.)).font_weight(FontWeight::SEMIBOLD).child(poll.question.clone()))
            .children(poll.options.iter().enumerate().map(|(i, o)| {
                let many = poll.multiple;
                let on = o.chosen || picks.contains(&(i as i32));
                let fill = div().absolute().left_0().top_0().bottom_0().rounded(px(13.)).bg(alpha(quiet, 0.3));
                let part = o.percent as f32 / 100.;
                self.tap(SharedString::from(format!("vote-{id}-{i}")), o.text.clone())
                    .relative()
                    .rounded(px(13.))
                    .overflow_hidden()
                    .bg(alpha(quiet, 0.16))
                    .when(!open, |d| {
                        d.child(if self.motion {
                            fill.with_animation(SharedString::from(format!("fill-{id}-{i}-{part}")), Animation::new(Duration::from_millis(450)), move |f, t| f.w(relative(part * out(t)))).into_any_element()
                        } else {
                            fill.w(relative(part)).into_any_element()
                        })
                    })
                    .child(
                        div()
                            .relative()
                            .px(px(12.))
                            .py(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(on, |d| d.child(icon("check-bold", ink, 14.)))
                            .child(div().flex_1().child(o.text.clone()))
                            .when(!open, |d| d.child(div().text_size(self.t(14.)).font_weight(FontWeight::SEMIBOLD).child(format!("{}%", o.percent)))),
                    )
                    .when(open, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            if many {
                                let picks = this.votes.entry(id).or_default();
                                match picks.iter().position(|v| *v == i as i32) {
                                    Some(at) => drop(picks.remove(at)),
                                    None => picks.push(i as i32),
                                }
                            } else {
                                this.with_chat(|e, chat| e.vote(chat, id, vec![i as i32]));
                            }
                            cx.notify();
                        }))
                    })
            }))
            .child(if open && !picks.is_empty() {
                link("vote", "Vote".into())
                    .on_click(cx.listener(move |this, _, _, _| {
                        let picks = this.votes.remove(&id).unwrap_or_default();
                        this.with_chat(|e, chat| e.vote(chat, id, picks));
                    }))
                    .into_any_element()
            } else if voted && !poll.closed {
                link("unvote", format!("{count}. Take back my vote")).text_color(quiet).on_click(cx.listener(move |this, _, _, _| this.with_chat(|e, chat| e.vote(chat, id, vec![])))).into_any_element()
            } else {
                div().text_size(self.t(13.)).text_color(quiet).child(if poll.closed { format!("{count}, closed") } else { count }).into_any_element()
            })
            .into_any_element()
    }

    // Writing

    fn foot(&mut self, chat: &ChatRow, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.p;
        if !chat.can_send {
            let Some(state) = chat.secret else { return self.join_bar(chat, cx) };
            let waiting = state == Secret::Pending;
            return Some(
                glass(&p)
                    .m(px(8.))
                    .px(px(18.))
                    .py(px(14.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icon(if waiting { "hourglass" } else { "lock-open" }, p.accent, 21.))
                    .child(if waiting { format!("Waiting for {} to come online", first_name(&chat.title)) } else { "This secret chat has ended".into() })
                    .when(waiting, |d| d.child(self.dots(p.accent)))
                    .into_any_element(),
            );
        }
        let about = self.edit.as_ref().map(|m| ("pencil-simple-bold", "Editing".to_owned(), in_short(m))).or_else(|| {
            self.reply.as_ref().map(|m| ("arrow-bend-up-left", format!("Replying to {}", if m.outgoing { "yourself" } else { &m.sender }), self.quote.as_ref().map_or_else(|| in_short(m), |q| format!("“{}”", telelink_core::veiled(&q.text, &q.spans).replace('\n', " ")))))
        });
        let typed = !self.draft.read(cx).value().trim().is_empty();
        let wishing = self.wishing(cx).filter(|_| self.edit.is_none());
        let later = self.edit.is_none() && wishing.is_none() && chat.secret.is_none();
        let main = |id: &'static str, picture: &str, label: &'static str| {
            let mark = icon(picture, p.on_accent, 20.);
            let mark = if self.motion {
                mark.with_animation((id, 1usize), Animation::new(Duration::from_millis(260)), |m, t| m.size(px(20. * over(t).max(0.1)))).into_any_element()
            } else {
                mark.into_any_element()
            };
            self.tap(id, label).size(px(44.)).flex_none().rounded_full().bg(p.accent).hover(|s| s.opacity(0.88)).flex().items_center().justify_center().child(mark)
        };
        let (busy, helped) = self.helped(chat.id);
        let glows = self.recorder.is_none() && self.edit.is_none() && (wishing == Some(true) || busy || helped);
        let bar = div().bg(p.solid).when(!glows, |d| d.shadow(lifted(&p))).rounded(px(28.)).p(px(5.)).flex().items_end().gap(px(2.));
        let bar = if let Some(r) = &self.recorder {
            let bars = r.bars.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let from = bars.len().saturating_sub(70);
            bar.items_center()
                .child(self.round("record-stop", "trash", "Throw away", 44.).on_click(cx.listener(|this, _, _, cx| {
                    this.recorder = None;
                    this.with_chat(|e, id| e.doing(id, None));
                    cx.notify();
                })))
                .child(self.pulse())
                .child(div().w(px(46.)).font_weight(FontWeight::SEMIBOLD).child(length(r.since.elapsed().as_secs() as u32)))
                .child(div().flex_1().min_w_0().h(px(28.)).overflow_hidden().flex().items_center().gap(px(2.)).children(bars[from..].iter().map(|v| div().w(px(3.)).flex_none().h(px(3. + *v as f32 * 0.8)).rounded_full().bg(p.accent))))
                .child(main("record-send", "paper-plane-tilt-fill", "Send voice message").on_click(cx.listener(|this, _, _, cx| {
                    match this.recorder.take().and_then(Recorder::finish) {
                        Some(voice) => this.give(voice, SendOptions::default()),
                        None => this.tell("That was too short to send.", cx),
                    }
                    cx.notify();
                })))
        } else {
            // Also next to the text, not only right on it.
            let draft = self.draft.clone();
            let slash = chat.kind == ChatKind::Bot && !self.commands.is_empty();
            bar.on_mouse_down(MouseButton::Left, move |_, window, cx| draft.update(cx, |d, cx| d.focus(window, cx)))
                .child(self.round("attach", "paperclip", "Attach", 44.).on_click(cx.listener(|this, _, window, cx| this.open_sheet(Sheet::Attach, window, cx))))
                .child(div().flex_1().min_w_0().py(px(6.)).map(|d| if self.lent() {
                    d.px(px(12.)).text_color(p.muted).child("Message")
                } else {
                    let this = cx.entity().downgrade();
                    d.child(Textarea::new(&self.draft).appearance(false).text_size(self.t(15.)).line_height(self.t(21.)).on_paste(move |item, window, cx| this.update(cx, |this, cx| this.paste(item, window, cx)).unwrap_or(false)))
                }))
                // One button at most next to the smiley, so there is room to write. In a group "/" is typed.
                .when(slash && matches!(self.draft.read(cx).value().as_ref(), "" | "/"), |d| {
                    let on = !self.draft.read(cx).value().is_empty();
                    d.child(
                        self.tap("slash", "Bot commands")
                            .size(px(44.))
                            .flex_none()
                            .rounded_full()
                            .hover(|s| s.bg(alpha(p.accent, 0.18)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if on { p.accent } else { p.muted })
                            .child("/")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.draft.update(cx, |d, cx| {
                                    d.set_value(if on { "" } else { "/" }, window, cx);
                                    d.focus(window, cx);
                                });
                                cx.notify();
                            })),
                    )
                })
                .when(self.edit.is_none() && !slash, |d| d.child(self.round("tgmcp", "robot", "Let your AI assistant answer", 44.).when(wishing.is_some(), |d| d.bg(alpha(p.accent, 0.2))).on_click(cx.listener(|this, _, window, cx| {
                    let on = crate::assist::wish_in(&this.draft.read(cx).value()).is_some();
                    this.draft.update(cx, |d, cx| {
                        let text = d.value().to_string();
                        // What was written already becomes the wish. A second click takes the command away again.
                        let text = if on { text.trim_start().trim_start_matches(crate::assist::WISH).trim_start().to_owned() } else { format!("{} {}", crate::assist::WISH, text.trim_start()) };
                        d.set_value("", window, cx);
                        d.insert(text, window, cx);
                        d.focus(window, cx);
                    });
                    cx.notify();
                }))))
                .child(self.round("picker-open", "smiley", "Emoji, stickers and GIFs", 44.).when(self.shelf.is_some(), |d| d.bg(alpha(p.accent, 0.2))).on_click(cx.listener(|this, e: &ClickEvent, window, cx| {
                    // The press of this same click has closed it already.
                    if this.x.shut_at.take().is_some_and(|at| matches!(e, ClickEvent::Mouse(m) if m.down.position == at)) {
                        return;
                    }
                    match this.shelf.take() {
                        Some(_) => cx.notify(),
                        None => {
                            this.recent_again();
                            this.open_picker(this.last_shelf, window, cx);
                        }
                    }
                })))
                .when(typed && later, |d| {
                    d.child(self.round("send-when", "clock-bold", "Send later, or without a sound", 44.).on_click(cx.listener(|this, e: &ClickEvent, window, cx| {
                        this.x.later = None;
                        this.open_sheet(Sheet::When, window, cx);
                        this.at = Some(e.position());
                    })))
                })
                .child(if typed {
                    main("send", "paper-plane-tilt-fill", "Send")
                        .on_click(cx.listener(|this, _, window, cx| this.send(SendOptions::default(), window, cx)))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                                if !later {
                                    return;
                                }
                                this.x.later = None;
                                this.open_sheet(Sheet::When, window, cx);
                                this.at = Some(e.position);
                            }),
                        )
                } else {
                    main("record", "microphone-fill", "Record a voice message").on_click(cx.listener(|this, _, _, cx| this.record(cx)))
                })
        };
        let panel = self.picker(cx).map(|d| div().absolute().right_0().bottom(relative(1.)).pb(px(8.)).child(d));
        let commands = self.command_list(cx);
        // While a caption is written, they are shown below it.
        let hints = if matches!(self.sheet, Some(Sheet::Files(_))) { None } else { self.hint_list(cx) };
        Some(
            div()
                .relative()
                .m(px(8.))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(6.))
                .when_some(about, |d, (picture, title, text)| {
                    d.child(arrive(
                        self.motion,
                        "about",
                        0.,
                        div()
                            .bg(p.solid)
                            .shadow(lifted(&p))
                            .relative()
                            .pl(px(16.))
                            .pr(px(6.))
                            .py(px(5.))
                            .rounded(px(20.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(icon(picture, p.accent, 18.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_size(self.t(13.)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(title))
                                    .child(div().text_size(self.t(14.)).truncate().child(self.hushed(&text, p.text))),
                            )
                            .child(self.round("about-close", "x", "Cancel", 34.).on_click(cx.listener(|this, _, window, cx| {
                                this.stop_editing(window, cx);
                                cx.notify();
                            }))),
                    ))
                })
                .when_some(wishing, |d, on| d.child(self.wish_strip(on, cx)))
                .when(helped && wishing.is_none(), |d| d.child(self.helper_strip(chat.id, cx)))
                .children(self.mark_strip(cx))
                .children(hints)
                .children(commands)
                .child(self.aura(glows, busy, bar))
                // Over the messages, so they stay where they are.
                .children(panel)
                .into_any_element(),
        )
    }

    /// Says what "/tgmcp" does, above the field it is written in.
    fn wish_strip(&self, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let (title, text) = if on {
            ("Your assistant answers here", "Say what it should write, or just press enter. This line is not sent to the chat.")
        } else {
            ("AI assistants are off", "Click here to connect one. Then it can read this chat and answer for you.")
        };
        let strip = self
            .tap("wish-strip", title)
            .relative()
            .px(px(16.))
            .py(px(8.))
            .rounded(px(20.))
            .bg(p.solid)
            .shadow(lifted(&p))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(icon("robot", p.accent, 22.))
            .child(div().flex_1().min_w_0().child(div().font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(title)).child(div().text_size(self.t(13.)).text_color(p.muted).child(text)))
            .when(!on, |d| d.child(icon("caret-right", p.muted, 14.)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !on {
                    this.tab = Tab::Settings;
                    this.pages.clear();
                    this.go("ai".into());
                    cx.notify();
                }
            }));
        arrive(self.motion, "wish-strip-in", 0., strip)
    }

    /// The newest messages of a chat that is not open. A click anywhere opens it.
    pub fn peek_rows(&self, e: &Engine, id: i64, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(chat) = e.chat(id) else { return vec![] };
        let all = e.messages(id);
        let last = &all[all.len().saturating_sub(14)..];
        let group = chat.kind == ChatKind::Group;
        let mut rows = vec![self.title(chat.title.clone()), self.small("Only a look. Opening the chat marks its messages as read.")];
        if last.is_empty() {
            rows.push(div().py(px(26.)).flex().justify_center().child(self.dots(self.p.accent)).into_any_element());
        } else {
            let theirs = last.iter().enumerate().map(|(i, m)| {
                let same = |b: Option<&MessageRow>| b.is_some_and(|b| b.sender_id == m.sender_id && b.outgoing == m.outgoing);
                self.bubble(m, Place { first: !same(i.checked_sub(1).and_then(|i| last.get(i))), last: !same(last.get(i + 1)), group }, cx)
            });
            let seen: Vec<AnyElement> = theirs.collect();
            rows.push(
                self.tap("peeked", "Open the chat")
                    .relative()
                    .mx(px(4.))
                    .px(px(8.))
                    .pb(px(10.))
                    .rounded(px(20.))
                    .bg(self.p.base)
                    .overflow_hidden()
                    .children(seen)
                    // Nothing in it can be pressed by itself.
                    .child(div().absolute().inset_0().block_mouse_except_scroll())
                    .into_any_element(),
            );
        }
        rows.push(self.deed("peek-open", "chat-circle", "Open the chat", false, cx, move |this, window, cx| this.open_chat(id, window, cx)));
        rows
    }

    fn pulse(&self) -> AnyElement {
        let dot = div().size(px(10.)).flex_none().rounded_full().bg(self.p.danger);
        dot.opacity(if self.motion { 0.65 + 0.35 * (self.phase(1.1, 20) * std::f32::consts::TAU).sin() } else { 1. }).into_any_element()
    }

    fn record(&mut self, cx: &mut Context<Self>) {
        self.player.stop();
        match Recorder::start() {
            Ok(r) => {
                let since = r.since;
                self.recorder = Some(r);
                cx.spawn(async move |this, cx| {
                    for n in 0.. {
                        let more = this.update(cx, |this, cx| {
                            if n % 40 == 0 {
                                this.with_chat(|e, id| e.doing(id, Some(Act::Speak)));
                            }
                            cx.notify();
                            this.recorder.as_ref().is_some_and(|r| r.since == since)
                        });
                        if !more.unwrap_or(false) {
                            break;
                        }
                        cx.background_executor().timer(Duration::from_millis(100)).await;
                    }
                })
                .detach();
            }
            Err(e) => self.tell(format!("The microphone could not be used: {e}"), cx),
        }
        cx.notify();
    }

    /// Pictures and files from the clipboard are sent, text goes into the field.
    fn paste(&mut self, item: &ClipboardItem, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut all = Vec::new();
        for e in item.entries() {
            match e {
                ClipboardEntry::ExternalPaths(p) => all.extend(p.paths().iter().filter(|p| p.is_file()).cloned()),
                ClipboardEntry::Image(i) => {
                    let to = store::outbox().join(format!("picture-{}.png", chrono::Local::now().timestamp_millis()));
                    // Screenshots can arrive in formats Telegram does not take.
                    if image::load_from_memory(i.bytes()).is_ok_and(|p| p.to_rgb8().save(&to).is_ok()) {
                        all.push(to);
                    }
                }
                _ => {}
            }
        }
        let any = !all.is_empty();
        if any {
            self.open_sheet(Sheet::Files(all), window, cx);
        }
        any
    }

    // Looking at pictures

    pub fn view(&mut self, m: &MessageRow, window: &mut Window, cx: &mut Context<Self>) {
        let media = m.media.clone().unwrap_or_default();
        // Your own disappearing picture is not shown again, like in every Telegram app.
        if m.once && m.outgoing {
            return;
        }
        if media.path.is_none() {
            if let (Some(e), true) = (&self.engine, media.file != 0) {
                e.download(media.file);
            }
            if m.body == Body::Photo {
                self.viewing = Some(m.clone());
            }
        } else if m.body == Body::Photo {
            self.viewing = Some(m.clone());
        } else if m.once {
            // Handing it to another program would leave a copy behind.
            return self.tell("Videos to be seen once can only be opened on your phone.", cx);
        } else if let Some(path) = media.path {
            self.open_file(PathBuf::from(path), cx);
        }
        if m.once && self.viewing.is_some() && media_ready(m) {
            self.opened(m);
        }
        if self.viewing.is_some() {
            // Keys are for the picture now, not for the message field behind it.
            window.blur(cx);
        }
        self.guard(window);
        cx.notify();
    }

    fn opened(&self, m: &MessageRow) {
        if let (Some(e), false) = (&self.engine, m.outgoing) {
            e.open_content(m.chat_id, m.id);
        }
    }

    pub fn viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let kept = self.viewing.clone()?;
        // The file may have arrived since it was opened. A picture seen once stays until it is closed.
        // One from the profile can be older than the messages on the screen.
        let shared: Vec<MessageRow> = if self.profile { self.engine.as_ref().map(|e| e.shared()).unwrap_or_default().into_iter().rev().collect() } else { vec![] };
        let from = if shared.iter().any(|m| m.id == kept.id) { &shared } else { &self.messages };
        let m = from.iter().find(|m| m.id == kept.id && m.media.is_some()).cloned().unwrap_or(kept.clone());
        if kept.once && !media_ready(&kept) && media_ready(&m) {
            self.opened(&m);
            self.viewing = Some(m.clone());
        }
        let media = m.media.clone().unwrap_or_default();
        let protected = m.once || self.chat().is_some_and(|c| c.protected);
        let photos: Vec<&MessageRow> = from.iter().filter(|x| x.body == Body::Photo && !x.once && x.media.is_some()).collect();
        let at = photos.iter().position(|x| x.id == m.id);
        let step = |by: isize| at.and_then(|i| photos.get(i.checked_add_signed(by)?)).map(|x| (*x).clone());
        let (before, after) = (step(-1), step(1));
        let path = media.path.clone();
        let shown = path.clone().or(media.thumb.clone()).unwrap_or_default();
        let show = div().child(self.zoomable(&PathBuf::from(shown), window, cx));
        let show = if self.motion {
            show.with_animation(("view", m.id as u64), Animation::new(Duration::from_millis(220)), |d, t| d.opacity(out(t))).into_any_element()
        } else {
            show.into_any_element()
        };
        let button = |id: &'static str, picture: &str, label: &'static str| {
            self.tap(id, label).size(px(48.)).flex_none().rounded_full().bg(rgba(0xFFFFFF26)).hover(|s| s.bg(rgba(0xFFFFFF45))).flex().items_center().justify_center().child(icon(picture, white(), 22.))
        };
        let go = |id: &'static str, picture: &str, label, to: Option<MessageRow>, cx: &mut Context<Self>| match to {
            Some(to) => button(id, picture, label).on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.view(&to, window, cx)
            })).into_any_element(),
            None => div().size(px(48.)).flex_none().into_any_element(),
        };
        let (saved, shown) = (path.clone(), path.clone());
        let menu = path.clone().filter(|_| !protected);
        Some(
            div()
                .id("viewer")
                .absolute()
                .inset_0()
                .occlude()
                .when_some(menu, |d, path| d.on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| this.picture_menu(&path, e.position, window, cx))))
                .bg(rgba(0x000000E6))
                .text_color(white())
                .flex()
                .flex_col()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.viewing = None;
                    this.guard(window);
                    cx.notify();
                }))
                .child(
                    div()
                        .pt(px(44.))
                        .px(px(20.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .flex_1()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(if m.outgoing { "You".into() } else { m.sender.clone() }))
                                .child(div().text_size(px(13.)).text_color(rgba(0xFFFFFFB3)).child(format!("{}, {}", day_name(m.time), clock(m.time)))),
                        )
                        .child(self.zoom_buttons(cx))
                        .when(!protected && saved.is_some(), |d| {
                            d.child(button("save", "download-simple", "Save a copy").on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.save_copy(PathBuf::from(saved.clone().unwrap_or_default()), window, cx);
                            })))
                            .child(button("reveal", "folder", "Show in its folder").on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                let path = PathBuf::from(shown.clone().unwrap_or_default());
                                files::mark_foreign(&path);
                                cx.reveal_path(&path);
                            }))
                        })
                        .child(button("close", "x", "Close")),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .px(px(20.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(go("before", "caret-left", "Previous photo", before, cx))
                        .child(if path.is_none() { div().relative().child(show).child(div().absolute().inset_0().flex().items_center().justify_center().child(self.moving(&media))).into_any_element() } else { show })
                        .child(go("after", "caret-right", "Next photo", after, cx)),
                )
                .child(div().h(px(60.)).px(px(30.)).flex().items_center().justify_center().child(m.text.clone()))
                .into_any_element(),
        )
    }

    /// What can be done with an open picture, where the mouse is.
    fn picture_menu(&mut self, path: &str, at: Point<gpui_kit::Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.open_sheet(Sheet::Picture(path.into()), window, cx);
        self.at = Some(at);
    }

    /// As PNG, which every program takes.
    pub fn copy_picture(&mut self, from: PathBuf, cx: &mut Context<Self>) {
        let made = cx.background_executor().spawn(async move {
            let mut out = std::io::Cursor::new(Vec::new());
            let read = image::ImageReader::open(from).ok()?.with_guessed_format().ok()?.decode().ok()?;
            read.write_to(&mut out, image::ImageFormat::Png).ok()?;
            Some(out.into_inner())
        });
        cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| match made {
                Some(bytes) => {
                    cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, bytes)));
                    this.tell("Picture copied", cx);
                }
                None => this.tell("The picture could not be copied.", cx),
            });
        })
        .detach();
    }

    pub fn save_copy(&mut self, from: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let folder = dirs::download_dir().unwrap_or_else(store::folder);
        let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "photo.jpg".into());
        let to = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(to))) = to.await {
                // The mark goes along with the copy.
                files::mark_foreign(&from);
                let done = std::fs::copy(&from, &to);
                let _ = this.update(cx, |this, cx| match done {
                    Ok(_) => this.tell("Saved", cx),
                    Err(e) => this.tell(format!("It could not be saved: {e}"), cx),
                });
            }
        })
        .detach();
    }

    // About a person or group

    pub fn open_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = self.chat() else { return };
        self.profile = true;
        self.about = (chat.id, String::new(), String::new());
        self.slide = (0, Instant::now());
        if let Some(e) = &self.engine {
            e.load_pictures(chat.id);
        }
        self.load_shared(Shared::PhotosAndVideos);
        if chat.user_id != 0 {
            let id = chat.id;
            self.ask(json!({"@type": "getUserFullInfo", "user_id": chat.user_id}), window, cx, move |this, v, _, _| {
                if this.about.0 == id {
                    this.about.1 = v["bio"]["text"].as_str().unwrap_or_default().into();
                }
            });
            self.ask(json!({"@type": "getUser", "user_id": chat.user_id}), window, cx, move |this, v, _, _| {
                if this.about.0 == id {
                    let part = |v: &serde_json::Value, sign: &str| v.as_str().filter(|s| !s.is_empty()).map(|s| format!("{sign}{s}"));
                    this.about.2 = [part(&v["usernames"]["editable_username"], "@"), part(&v["phone_number"], "+")].into_iter().flatten().collect::<Vec<_>>().join(", ");
                }
            });
        }
        cx.notify();
    }

    pub fn close_profile(&mut self) {
        self.profile = false;
        if let Some(e) = &self.engine {
            e.close_shared();
        }
    }

    fn load_shared(&mut self, what: Shared) {
        self.shared = what;
        self.with_chat(|e, id| e.load_shared(id, what, false));
    }

    fn profile_panel(&mut self, e: &Engine, chat: &ChatRow, wide: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let (id, user, name) = (chat.id, chat.user_id, chat.title.clone());
        let slides = self.slides(e, id, if wide { 312. } else { 420. }, cx);
        let group = matches!(chat.kind, ChatKind::Group | ChatKind::Channel);
        let deed = |key: &'static str, picture: &str, text: &'static str| {
            self.tap(key, text)
                .flex_1()
                .py(px(10.))
                .rounded(px(18.))
                .bg(p.card)
                .shadow(resting(&p))
                .hover(|s| s.bg(mix(p.card, p.accent, 0.14)))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(5.))
                .text_size(self.snug(12.))
                .font_weight(FontWeight::MEDIUM)
                .child(icon(picture, p.accent, 21.))
                .child(text)
        };
        let muted = chat.muted;
        let row = chat.clone();
        let found = e.shared();
        let (spam, unsaved) = (chat.spam, chat.unsaved);
        let sheet = |to: Sheet, cx: &mut Context<Self>| -> crate::sheet::Click { Box::new(cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| this.open_sheet(to.clone(), window, cx))) };
        let mine = chat.kind == ChatKind::Saved;
        let mut lines: Vec<AnyElement> = vec![
            self.line("profile-more", "sliders-horizontal", if group { "Members, links and rules" } else { "Name, note and more" }, false)
                .child(icon("caret-right", p.muted, 13.))
                .on_click(self.to_card(if group { format!("chat/{id}") } else { format!("person/{user}") }, cx))
                .into_any_element(),
            self.line("profile-notify", "bell", "Notifications", false).child(icon("caret-right", p.muted, 13.)).on_click(self.to_card(format!("notify/{id}"), cx)).into_any_element(),
            self.line("profile-tags", "tag", if chat.tags.is_empty() { "Add tags" } else { "Tags" }, false).children(self.tag_marks(&chat.tags, None)).on_click(sheet(Sheet::Tags(id), cx)).into_any_element(),
        ];
        if mine {
            lines.drain(..2);
        }
        if unsaved && !mine {
            lines.push(self.line("save-person", "user", "Save to contacts", false).on_click(sheet(Sheet::Save(id), cx)).into_any_element());
        }
        if spam || (unsaved && self.on("spam-tags")) {
            let (picture, text) = if spam { ("shield-check", "Not spam") } else { ("warning-circle-bold", "Mark as spam") };
            lines.push(self.line("spam", picture, text, false).on_click(cx.listener(move |this, _, _, _| this.with_chat(|e, id| e.set_spam(id, !spam)))).into_any_element());
        }
        if chat.kind == ChatKind::Person || chat.can_send {
            match chat.secret {
                Some(state) => {
                    if state == Secret::Ready {
                        lines.push(self.line("key", "key", "Compare the encryption key", false).on_click(sheet(Sheet::Key(id), cx)).into_any_element());
                    }
                    if state != Secret::Closed {
                        lines.push(self.line("end-secret", "lock-open", "End this secret chat", true).on_click(sheet(Sheet::EndSecret(id), cx)).into_any_element());
                    }
                }
                None if chat.kind == ChatKind::Person => lines.push(self.line("secret", "lock", "Start a secret chat", false).on_click(sheet(Sheet::StartSecret(user, name.clone()), cx)).into_any_element()),
                None => {}
            }
            if chat.secret.is_none_or(|s| s == Secret::Ready) {
                lines.push(self.line("timer", "timer", format!("Delete new messages after: {}", timer_name(chat.timer)), false).on_click(sheet(Sheet::Timer(id), cx)).into_any_element());
            }
        }
        if chat.secret.is_none() {
            lines.push(self.line("downloads", "download-simple", format!("Media downloads: {}", crate::sheet::download_name(&e.auto_download(id))), false).on_click(sheet(Sheet::Downloads(id), cx)).into_any_element());
        }
        let (archived, locked) = (chat.archived, chat.locked);
        lines.push(self.line("profile-archive", "archive", if archived { "Take out of the archive" } else { "Archive" }, false).on_click(cx.listener(move |this, _, _, cx| this.archive(id, !archived, cx))).into_any_element());
        lines.push(self.line("profile-lock", if locked { "lock-open" } else { "lock" }, if locked { "Unlock this chat" } else { "Lock this chat" }, false).on_click(cx.listener(move |this, _, window, cx| this.lock_one(id, !locked, window, cx))).into_any_element());
        lines.push(self.line("profile-day", "calendar-blank", "Go to a day", false).on_click(sheet(Sheet::Day(id), cx)).into_any_element());
        if !chat.protected && chat.secret.is_none() {
            lines.push(self.line("profile-save", "export", "Save the chat as a text file", false).on_click(cx.listener(move |this, _, window, cx| this.save_chat(id, window, cx))).into_any_element());
        }
        if user != 0 && !mine {
            lines.push(self.line("block", "prohibit", "Block", true).on_click(sheet(Sheet::Block(user, name.clone()), cx)).into_any_element());
        }
        if chat.secret.is_none() && chat.kind != ChatKind::Saved {
            lines.push(self.line("report", "flag", "Report", true).on_click(sheet(Sheet::Report(id, vec![], None), cx)).into_any_element());
        }
        lines.push(self.line("leave", "trash", if group { "Leave" } else { "Delete this chat" }, true).on_click(sheet(Sheet::Leave(id), cx)).into_any_element());
        let line = presence(chat).unwrap_or_default();

        let tabs = [(Shared::PhotosAndVideos, "Photos"), (Shared::Files, "Files"), (Shared::Links, "Links"), (Shared::Voice, "Voice"), (Shared::Music, "Music"), (Shared::Gifs, "GIFs")];
        let shared: AnyElement = if found.is_empty() {
            self.nothing("art_media", "Nothing here yet", "What you share in this chat is collected here.")
        } else if matches!(self.shared, Shared::PhotosAndVideos | Shared::Gifs) {
            div()
                .flex()
                .flex_wrap()
                .gap(px(5.))
                .children(found.into_iter().map(|m| {
                    let media = m.media.clone().unwrap_or_default();
                    let still = media.thumb.or(media.path.filter(|_| m.body == Body::Photo)).filter(|_| !m.spoiler);
                    self.tap(("shared", m.id as u64), if m.body == Body::Photo { "Photo" } else { "Video" })
                        .relative()
                        .size(px(if wide { 98. } else { 120. }))
                        .rounded(px(14.))
                        .bg(p.card)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("image-fill", p.muted, 26.))
                        .children(still.map(|f| img(PathBuf::from(f)).absolute().inset_0().size_full().rounded(px(14.)).object_fit(ObjectFit::Cover)))
                        .on_click(cx.listener(move |this, _, window, cx| this.view(&m, window, cx)))
                }))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .children(found.into_iter().map(|mut m| {
                    // The rows are the bubbles' own, so playing, downloading and opening work the same here.
                    m.outgoing = false;
                    let what = match self.shared {
                        Shared::Voice => self.voice(&m, p.text, p.muted, cx),
                        Shared::Links => {
                            let url = m.link.as_ref().map(|l| l.url.clone()).or_else(|| links(&m.text).first().map(|l| l.1.clone())).unwrap_or_default();
                            let title = m.link.as_ref().map(|l| l.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| m.text.clone());
                            let open = url.clone();
                            self.tap(("shared-link", m.id as u64), title.clone())
                                .child(div().font_weight(FontWeight::SEMIBOLD).truncate().child(title.replace('\n', " ")))
                                .child(div().text_size(self.t(13.)).text_color(p.muted).truncate().child(url))
                                .on_click(move |_, _, cx| files::open_link(&open, cx))
                                .into_any_element()
                        }
                        _ => self.file(&m, p.text, p.muted, cx),
                    };
                    div().p(px(12.)).rounded(px(18.)).bg(p.card).overflow_hidden().child(what)
                }))
                .into_any_element()
        };
        let panel = glass(&p)
            .shadow(lifted(&p))
            .h_full()
            .rounded(px(28.))
            .overflow_hidden()
            .relative()
            .map(|d| if wide { d.w(px(340.)).flex_none() } else { d.flex_1().min_w_0() })
            .child(
                div().id(("profile", id as u64)).size_full().overflow_y_scroll().p(px(14.)).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(div().flex().justify_end().child(self.round("profile-close", "x", "Close", 36.).on_click(cx.listener(|this, _, _, cx| {
                            this.close_profile();
                            cx.notify();
                        }))))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .text_center()
                                .gap(px(3.))
                                .map(|d| match slides {
                                    Some(s) => d.child(s),
                                    None => d.child(face(&p, id, &chat.title, chat.avatar.as_deref(), 104., chat.online)),
                                })
                                .when(spam, |d| d.child(div().pt(px(8.)).child(spam_mark())))
                                .child(div().pt(px(8.)).text_size(self.t(23.)).line_height(self.t(30.)).font_weight(FontWeight::BOLD).flex().items_center().justify_center().gap(px(7.)).child(div().min_w_0().child(chat.title.clone())).children(self.badges(chat.verified, chat.premium, chat.status, 21.)))
                                .when(!line.is_empty(), |d| d.child(div().text_color(if chat.online { p.accent } else { p.muted }).child(line)))
                                .when(!self.about.2.is_empty(), |d| d.child(div().text_color(p.muted).child(self.about.2.clone())))
                                .when(!self.about.1.is_empty(), |d| d.child(div().pt(px(4.)).child(self.about.1.clone()))),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .when(chat.kind == ChatKind::Person, |d| d.child(deed("profile-call", "phone-fill", "Call").on_click(sheet(Sheet::Call(user, name.clone()), cx))))
                                .child(deed("mute", if muted { "bell-fill" } else { "bell-slash-fill" }, if muted { "Unmute" } else { "Mute" }).on_click(cx.listener(move |this, _, _, _| this.mute(&row))))
                                .child(deed("wallpaper", "image-fill", "Wallpaper").on_click(cx.listener(move |this, _, _, cx| {
                                    this.tab = Tab::Settings;
                                    this.go(format!("wallpaper/{id}"));
                                    cx.notify();
                                }))),
                        )
                        .child(div().rounded(px(20.)).bg(p.card).shadow(resting(&p)).p(px(4.)).children(lines))
                        .child(div().id("shared-tabs").overflow_x_scroll().flex().gap(px(5.)).children(tabs.map(|(what, name)| {
                            let on = what == self.shared;
                            self.tap(name, name)
                                .flex_none()
                                .px(px(13.))
                                .py(px(7.))
                                .rounded_full()
                                .bg(if on { p.accent } else { p.card })
                                .text_color(if on { p.on_accent } else { p.text })
                                .text_size(self.t(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.load_shared(what);
                                    cx.notify();
                                }))
                        })))
                        .child(shared),
                ),
            );
        arrive(self.motion, ("profile-in", id as u64), 0., panel)
    }

    /// The pictures of a person or group, one after the other. Nothing if there is none.
    pub fn slides(&mut self, e: &Engine, id: i64, wide: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        const STAYS: f32 = 5.;
        let p = self.p;
        let all = e.pictures(id);
        let now = self.slide.0.min(all.len().checked_sub(1)?);
        let next = (now + 1) % all.len();
        e.want_files([now, next].iter().flat_map(|i| [all[*i].thumb_file, all[*i].file]).filter(|f| *f != 0).collect());
        let round = px(24.);
        let picture = |shown: &Picture| shown.path.clone().or(shown.thumb.clone()).map(|f| img(PathBuf::from(f)).absolute().inset_0().size_full().rounded(round).object_fit(ObjectFit::Cover));
        let several = all.len() > 1;
        let turn = self.slide.1;
        let shown = match picture(&all[now]) {
            Some(i) if self.motion => i.with_animation(("slide", all[now].id as u64), Animation::new(Duration::from_millis(320)), |i, t| i.opacity(out(t))).into_any_element(),
            Some(i) => i.into_any_element(),
            None => div().absolute().inset_0().flex().items_center().justify_center().child(self.dots(p.accent)).into_any_element(),
        };
        if several && self.motion {
            // The next one comes by itself, unless somebody turned the pictures in the meantime.
            let left = (STAYS - turn.elapsed().as_secs_f32()).max(0.05);
            if self.slide_waits != Some(turn) {
                self.slide_waits = Some(turn);
                self.later((left * 1000.) as u64, cx, move |this, _| {
                    if this.slide.1 == turn && this.large.is_none() {
                        this.slide = (next, Instant::now());
                    }
                });
            }
        }
        let arrow = |key: &'static str, name: &str, label: &'static str, to: usize, cx: &mut Context<Self>| {
            self.tap(key, label).size(px(34.)).rounded_full().bg(rgba(0x00000066)).hover(|s| s.bg(rgba(0x000000A0))).flex().items_center().justify_center().child(icon(name, white(), 16.)).on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.slide = (to, Instant::now());
                cx.notify();
            }))
        };
        Some(
            self.tap("slides", "Profile pictures")
                .relative()
                .w(px(wide))
                .h(px(wide * 0.92))
                .rounded(round)
                .overflow_hidden()
                .bg(p.card)
                // The one before stays below while the next one fades in.
                .children(self.slide_under(&all, now).and_then(picture))
                .child(shown)
                .when(several, |d| {
                    d.child(div().absolute().top_0().left_0().right_0().h(px(46.)).rounded_t(round).bg(linear_gradient(180., linear_color_stop(rgba(0x00000070), 0.), linear_color_stop(rgba(0x00000000), 1.))))
                        .child(div().absolute().top(px(10.)).left(px(16.)).right(px(16.)).flex().gap(px(4.)).children((0..all.len().min(20)).map(|i| div().flex_1().h(px(3.)).rounded_full().bg(if i == now.min(19) { rgb(0xFFFFFF) } else { rgba(0xFFFFFF66) }))))
                        .child(
                            div().absolute().inset_0().px(px(10.)).flex().items_center().justify_between()
                                .child(arrow("slide-before", "caret-left", "Previous picture", (now + all.len() - 1) % all.len(), cx))
                                .child(arrow("slide-after", "caret-right", "Next picture", next, cx)),
                        )
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    window.blur(cx);
                    this.large = Some(id);
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    fn slide_under<'a>(&self, all: &'a [Picture], now: usize) -> Option<&'a Picture> {
        (all.len() > 1).then(|| &all[(now + all.len() - 1) % all.len()])
    }

    /// The same picture over the whole window.
    pub fn large_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.large?;
        let e = self.engine.clone()?;
        let all = e.pictures(id);
        let Some(last) = all.len().checked_sub(1) else {
            self.large = None;
            return None;
        };
        let now = self.slide.0.min(last);
        let shown = &all[now];
        let picture = div().child(self.zoomable(&PathBuf::from(shown.path.clone().or(shown.thumb.clone()).unwrap_or_default()), window, cx));
        let picture = if self.motion { picture.with_animation(("large", shown.id as u64), Animation::new(Duration::from_millis(220)), |d, t| d.opacity(out(t))).into_any_element() } else { picture.into_any_element() };
        let button = |key: &'static str, name: &str, label: &'static str| self.tap(key, label).size(px(48.)).flex_none().rounded_full().bg(rgba(0xFFFFFF26)).hover(|s| s.bg(rgba(0xFFFFFF45))).flex().items_center().justify_center().child(icon(name, white(), 22.));
        let go = |key: &'static str, name: &str, label: &'static str, by: usize, cx: &mut Context<Self>| {
            if last == 0 {
                return div().size(px(48.)).flex_none().into_any_element();
            }
            button(key, name, label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.slide = ((now + by) % (last + 1), Instant::now());
                    cx.notify();
                }))
                .into_any_element()
        };
        let saved = shown.path.clone().filter(|_| !e.chat(id).is_some_and(|c| c.protected));
        Some(
            div()
                .id("large")
                .absolute()
                .inset_0()
                .occlude()
                .when_some(saved.clone(), |d, path| d.on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| this.picture_menu(&path, e.position, window, cx))))
                .bg(rgba(0x000000E6))
                .text_color(white())
                .flex()
                .flex_col()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.large = None;
                    this.slide.1 = Instant::now();
                    cx.notify();
                }))
                .child(
                    div()
                        .pt(px(44.))
                        .px(px(20.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().flex_1().child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} of {}", now + 1, last + 1))).child(div().text_size(px(13.)).text_color(rgba(0xFFFFFFB3)).child(if shown.date > 0 { day_name(shown.date) } else { String::new() })))
                        .child(self.zoom_buttons(cx))
                        .when_some(saved, |d, from| {
                            d.child(button("large-save", "download-simple", "Save a copy").on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.save_copy(PathBuf::from(&from), window, cx);
                            })))
                        })
                        .child(button("large-close", "x", "Close")),
                )
                .child(div().flex_1().min_h_0().px(px(20.)).pb(px(40.)).flex().items_center().justify_between().child(go("large-before", "caret-left", "Previous picture", last, cx)).child(picture).child(go("large-after", "caret-right", "Next picture", 1, cx)))
                .into_any_element(),
        )
    }

    pub fn mute(&self, c: &ChatRow) {
        if let Some(e) = &self.engine {
            e.mute_chat(c.id, if c.muted { 0 } else { 2_000_000_000 });
        }
    }

    /// What was written under files that were not sent is there to go on with.
    fn give_back(&mut self, e: &Engine, to: i64, words: String, emoji: Vec<CustomEmoji>, here: bool, window: &mut Window, cx: &mut Context<Self>) {
        if here && self.open == Some(to) {
            let field = if self.edit.is_some() { self.x.begun.clone() } else { self.draft.read(cx).value().to_string() };
            let all = if field.trim().is_empty() { words } else { format!("{words}\n{field}") };
            self.x.custom.extend(emoji);
            return if self.edit.is_some() { self.x.begun = all } else { self.write(all, window, cx) };
        }
        let now = self.drafts.get(&to).filter(|_| here).cloned().unwrap_or_else(|| e.draft(to));
        let all = if now.trim().is_empty() { words } else { format!("{words}\n{now}") };
        if here {
            self.drafts.insert(to, all.clone());
        }
        e.keep_draft(to, all);
    }

    /// Asks for files and shows them before they are sent.
    pub fn choose_files(&mut self, whole: bool, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Send".into()) });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(all))) = asked.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.open_sheet(Sheet::Files(all), window, cx);
                    this.flag = whole;
                });
            }
        })
        .detach();
    }

    pub fn send_files(&mut self, all: Vec<PathBuf>, caption: String, whole: bool, mut how: SendOptions, together: bool, window: &mut Window, cx: &mut Context<Self>) {
        // Another chat may be open by the time they are ready.
        let (Some(to), Some(engine)) = (self.open, self.engine.clone()) else { return };
        let (account, words) = (self.choices.now, caption.clone());
        (how.reply_to, how.quote) = (self.reply.take().map_or(0, |m| m.id), self.quote.take());
        cx.spawn_in(window, async move |this, cx| {
            let count = all.len();
            let made: Vec<Outgoing> = cx
                .background_executor()
                // The words go with the first one that can be read, as in other apps.
                .spawn(async move {
                    let mut caption = caption.as_str();
                    all.iter().filter_map(|f| files::outgoing(f, caption, whole).inspect(|_| caption = "")).collect()
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if made.len() < count {
                    this.tell("Some files could not be read.", cx);
                }
                let here = this.choices.now == account;
                if !here {
                    this.tell("Nothing was sent, because you switched to another account.", cx);
                }
                if here && !made.is_empty() {
                    this.give_all(to, made, how, together);
                } else if !words.is_empty() {
                    this.give_back(&engine, to, words, how.emoji, here, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// A sticker or emoji that moves, once it is on this computer.
fn moving_part(m: &Media) -> Option<Sticker> {
    let path = m.path.clone().filter(|p| p.ends_with(".tgs") || p.ends_with(".webm"))?;
    Some(Sticker { path: Some(path), tone: m.tone, plain: m.plain, ..Default::default() })
}

fn media_ready(m: &MessageRow) -> bool {
    m.media.as_ref().is_some_and(|m| m.path.is_some())
}

/// Small copies of a reaction flying up and apart.
fn burst(n: usize, emoji: &str) -> AnyElement {
    div()
        .absolute()
        .left(px(8.))
        .top(px(-4.))
        .children((0..9).map(|i| {
            let side = (i as f32 - 4.) * 13. + ((n * 7 + i * 5) % 9) as f32;
            let (late, high, big) = ((i % 3) as f32 * 0.09, 70. + ((i * 37) % 50) as f32, 14. + ((i * 11) % 13) as f32);
            div().absolute().text_size(px(big)).child(emoji.to_owned()).with_animation(("burst", n * 100 + i), Animation::new(Duration::from_millis(1250)), move |d, t| {
                let t = ((t - late) / (1. - late)).clamp(0., 1.);
                d.left(px(side * out(t))).top(px(-high * out(t))).opacity(if t == 0. { 0. } else { ((1. - t) * 2.2).min(1.) })
            })
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{links, only_emoji, size_name, slashes};
    use core::prelude::v1::test;

    #[test]
    fn finds_links() {
        let of = |t: &str| links(t).into_iter().map(|(r, u)| (t[r].to_owned(), u)).collect::<Vec<_>>();
        assert_eq!(of("see (https://a.lk/x), ok"), [("https://a.lk/x".into(), "https://a.lk/x".into())]);
        assert_eq!(of("හරි www.a.lk/ගම. t.me/abc"), [("www.a.lk/ගම".to_owned(), "https://www.a.lk/ගම".to_owned()), ("t.me/abc".into(), "https://t.me/abc".into())]);
        assert!(of("http:// www. ( ").is_empty());
        assert!(of("").is_empty());
    }

    #[test]
    fn finds_commands() {
        let of = |t: &str| slashes(t).into_iter().map(|r| t[r].to_owned()).collect::<Vec<_>>();
        assert_eq!(of("Try /route, or /help@trip_bot."), ["/route", "/help@trip_bot"]);
        assert!(of("1/2 and/or / //x /5 /usr/bin").is_empty());
    }

    #[test]
    fn names_sizes_and_emoji() {
        assert_eq!((size_name(900).as_str(), size_name(12_400).as_str(), size_name(3_250_000).as_str()), ("900 B", "12 kB", "3.2 MB"));
        assert!(only_emoji("❤") && only_emoji("👍🏽🔥") && !only_emoji("ok") && !only_emoji("සු") && !only_emoji(""));
    }
}
