//! Who types, records or sends something right now, and how far a message got.

use crate::style::*;
use crate::window::{TeleLink, clock, first_name, local};
use gpui_kit::prelude::*;
use gpui_kit::{Pixels, *};
use std::f32::consts::TAU;
use std::time::{Duration, Instant};
use telelink_core::*;

/// Faces in front of what a group does. More would only push the words away.
const FACES: usize = 3;

/// The small picture that belongs to what somebody does. `t` runs from 0 to 1 again and again, `k` is its size.
fn moving(act: Act, t: f32, ink: Rgba, k: f32) -> AnyElement {
    let row = div().flex().flex_none().items_center().gap(px(3. * k)).h(px(11. * k));
    let wave = |late: f32| ((t - late).rem_euclid(1.) * TAU).sin();
    match act {
        Act::Type => row
            .children([0., 0.14, 0.28].map(|late| {
                let up = wave(late).max(0.);
                div().relative().top(px(-3. * k * up)).size(px(4.5 * k)).rounded_full().bg(ink).opacity(0.45 + 0.55 * up)
            }))
            .into_any_element(),
        Act::Speak => row.gap(px(2. * k)).children([0., 0.3, 0.6, 0.15].map(|late| div().w(px(2. * k)).h(px(k * (6.5 + 4. * wave(late)))).rounded_full().bg(ink))).into_any_element(),
        Act::Film => row.child(div().size(px(9. * k)).rounded_full().bg(ink).opacity(0.65 + 0.35 * wave(0.))).into_any_element(),
        Act::Send => {
            let bar = div().relative().w(px(18. * k)).h(px(3.5 * k)).rounded_full().overflow_hidden().bg(alpha(ink, 0.28));
            row.child(bar.child(div().absolute().top_0().left(px(k * (27. * t - 9.))).w(px(9. * k)).h_full().rounded_full().bg(ink))).into_any_element()
        }
        // Two eyes that look along the stickers and back.
        Act::Sticker => {
            let look = 0.5 + 0.5 * (wave(0.) * 1.6).clamp(-1., 1.);
            let shut = t > 0.94;
            row.gap(px(2. * k))
                .children([0, 1].map(|_| {
                    let eye = div().relative().w(px(9. * k)).h(px(if shut { 2. } else { 10. } * k)).rounded_full().border(px(1.4 * k)).border_color(ink);
                    eye.when(!shut, |d| d.child(div().absolute().top(px(2.6 * k)).left(px(k * (0.4 + 3. * look))).size(px(3. * k)).rounded_full().bg(ink)))
                }))
                .into_any_element()
        }
        Act::Play => {
            let bite = 0.5 + 0.5 * wave(0.);
            row.gap(px(3. * k))
                .child(div().size(px(k * (8. + bite))).rounded(px(2.5 * k)).bg(ink))
                .children([0., 1.].map(|n| div().relative().left(px(-6. * k * t)).size(px(3. * k)).rounded_full().bg(ink).opacity(if n == 0. { 1. - t } else { 1. })))
                .into_any_element()
        }
    }
}

impl TeleLink {
    /// What somebody does, as a small picture that moves.
    pub fn acting(&self, act: Act, ink: Rgba, k: f32) -> AnyElement {
        moving(act, if self.motion { self.phase(1.25, 24) } else { 0.12 }, ink, k)
    }

    /// The same three dots for everything that takes a moment.
    pub fn dots(&self, ink: Rgba) -> AnyElement {
        self.acting(Act::Type, ink, 1.)
    }

    /// Whoever does something in the open chat, right over the field for the answer.
    pub fn busy_row(&self, chat: &ChatRow) -> Option<AnyElement> {
        let p = self.p;
        let all = self.engine.as_ref()?.busy(chat.id);
        let (act, said) = (all.iter().find(|b| b.act == Act::Type).or(all.last())?.act, self.busy_words(chat, &all));
        let group = chat.kind != ChatKind::Person;
        let row = div()
            .relative()
            .flex_none()
            .px(px(14.))
            .pb(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .when(group, |d| {
                d.child(div().flex().flex_none().children(all.iter().take(FACES).enumerate().map(|(i, b)| {
                    div().when(i > 0, |d| d.ml(px(-10.))).p(px(1.5)).rounded_full().bg(p.solid).child(face(&p, b.id, &b.name, b.avatar.as_deref(), 28., false))
                })))
            })
            .child(
                div()
                    .min_w_0()
                    .px(px(14.))
                    .py(px(8.))
                    .rounded_r(px(self.corners))
                    .rounded_tl(px(self.corners))
                    .bg(p.solid)
                    .shadow(resting(&p))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .text_size(self.t(14.))
                    .text_color(p.muted)
                    .child(self.acting(act, p.accent, 1.3))
                    .children(said.map(|s| div().min_w_0().truncate().child(s))),
            );
        Some(arrive(self.motion, ("busy", chat.id as u64), 0., row))
    }

    /// A single person who types needs no words: everybody knows the dots.
    fn busy_words(&self, chat: &ChatRow, all: &[Doer]) -> Option<String> {
        if chat.kind == ChatKind::Person {
            return all.last().filter(|b| b.act != Act::Type).map(|b| b.words.clone());
        }
        let typing: Vec<&Doer> = all.iter().filter(|b| b.act == Act::Type).collect();
        Some(match typing[..] {
            [] => all.last().map(|b| format!("{} is {}", first_name(&b.name), b.words))?,
            [a] => format!("{} is typing", first_name(&a.name)),
            [a, b] => format!("{} and {} are typing", first_name(&a.name), first_name(&b.name)),
            [a, b, ..] => format!("{}, {} and {} more are typing", first_name(&a.name), first_name(&b.name), typing.len() - 2),
        })
    }

    /// The ticks of the last message in the list of chats.
    pub fn sent_mark(&self, sent: Option<Delivery>) -> Option<AnyElement> {
        let p = self.p;
        let (picture, ink) = match sent? {
            Delivery::Sending => ("clock-bold", p.muted),
            Delivery::Sent => ("check-bold", p.accent),
            Delivery::Read => ("checks-bold", p.accent),
            Delivery::Failed => ("warning-circle-bold", p.danger),
            Delivery::Received => return None,
        };
        Some(icon(picture, ink, 15.).flex_none().into_any_element())
    }

    /// The menu of a message, where the pointer is.
    pub fn message_menu_at(&mut self, m: &MessageRow, at: Point<Pixels>, cx: &mut Context<Self>) {
        let ask = self.engine.as_ref().filter(|e| {
            m.outgoing && m.delivery != Delivery::Sending && m.delivery != Delivery::Failed && e.chat(m.chat_id).is_some_and(|c| c.secret.is_none() && c.id != e.my_id() && matches!(c.kind, ChatKind::Group | ChatKind::Person))
        });
        self.x.asks_seen = ask.is_some();
        if let Some(e) = ask {
            e.load_seen(m.chat_id, m.id);
        }
        (self.sheet, self.at) = (Some(crate::sheet::Sheet::Message(Box::new(m.clone()))), Some(at));
        cx.notify();
    }

    /// "15 Seen" with some of the faces. It leads to the list of all of them.
    pub fn seen_line(&self, m: &MessageRow, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.p;
        let seen = self.engine.as_ref()?.seen(m.chat_id, m.id);
        let said = match &seen {
            None if self.x.asks_seen => "Seen\u{2026}".into(),
            None => return None,
            Some(s) if s.at > 0 && local(s.at).date_naive() == chrono::Local::now().date_naive() => format!("Seen at {}", clock(s.at)),
            Some(s) if s.at > 0 => format!("Seen on {}", local(s.at).format("%-d %B")),
            Some(s) if s.people.is_empty() => "Not seen yet".into(),
            Some(s) => format!("{} Seen", s.people.len()),
        };
        let people = seen.map(|s| s.people).unwrap_or_default();
        let faces = div().flex().flex_none().children(people.iter().take(FACES).enumerate().map(|(i, b)| {
            div().when(i > 0, |d| d.ml(px(-9.))).p(px(1.5)).rounded_full().bg(p.solid).child(face(&p, b.id, &b.name, b.avatar.as_deref(), 21., false))
        }));
        Some(self.line("seen", "checks-bold", said, false).child(faces).on_click(self.to_card(format!("message/{}/{}", m.chat_id, m.id), cx)).into_any_element())
    }

    /// Telegram forgets it after some seconds, so it is told again while somebody goes on looking.
    pub fn looks_for_sticker(&mut self) {
        if self.x.told.is_none_or(|t| t.elapsed() > Duration::from_secs(4)) {
            self.x.told = Some(Instant::now());
            self.with_chat(|e, id| e.doing(id, Some(Act::Sticker)));
        }
    }
}
