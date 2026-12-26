//! Searching, and what bots offer behind "/". This PC answers on every key; Telegram is asked when typing pauses.

use crate::style::*;
use crate::window::{Tab, TeleLink, short_time};
use futures::channel::mpsc::UnboundedSender;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;
use telelink_core::*;

/// Passes every answer on, with the number of the question.
pub struct Finds(pub usize, pub UnboundedSender<(usize, Findings)>);

impl Found for Finds {
    fn found(&self, findings: Findings) {
        let _ = self.1.unbounded_send((self.0, findings));
    }
}

/// Where the words that were looked for stand in a text.
pub fn matches(text: &str, query: &str) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    // Lower case can have another length, so every place is kept with its letter.
    let low: Vec<(usize, usize, char)> = text.char_indices().flat_map(|(i, c)| c.to_lowercase().map(move |l| (i, i + c.len_utf8(), l))).collect();
    for word in query.split_whitespace() {
        let word: Vec<char> = word.to_lowercase().chars().collect();
        let mut at = 0;
        while at + word.len() <= low.len() {
            if low[at..at + word.len()].iter().map(|l| l.2).eq(word.iter().copied()) {
                all.push(low[at].0..low[at + word.len() - 1].1);
                at += word.len();
            } else {
                at += 1;
            }
        }
    }
    all.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in all {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// The commands that fit what is typed after "/".
pub fn fitting<'a>(all: &'a [Command], text: &str) -> Vec<&'a Command> {
    match text.strip_prefix('/') {
        Some(word) if !text.contains(char::is_whitespace) => {
            let word = word.split('@').next().unwrap_or_default().to_lowercase();
            all.iter().filter(|c| c.command.to_lowercase().starts_with(&word)).collect()
        }
        _ => vec![],
    }
}

impl TeleLink {
    /// Asks this device now and Telegram a little later, unless more was typed.
    fn hunt(&mut self, query: String, chat: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        self.asked += 1;
        let (mine, Some(e)) = (self.asked, self.engine.clone()) else { return };
        if query.is_empty() {
            e.stop_search();
            return cx.notify();
        }
        let to = self.finds.clone();
        let ask = move |online| {
            let answer = Arc::new(Finds(mine, to.clone()));
            match chat {
                Some(id) => e.find_in_chat(id, query.clone(), online, answer),
                None => e.search(query.clone(), online, answer),
            }
        };
        ask(false);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            if this.update(cx, |this, _| this.asked == mine).unwrap_or(false) {
                ask(true);
            }
        })
        .detach();
        cx.notify();
    }

    pub fn look_outside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().trim().to_owned();
        if query.is_empty() || self.tab != Tab::Chats {
            self.found = None;
        } else if self.found.is_none() {
            self.found = Some(Findings::default());
        }
        let query = if self.tab == Tab::Chats { query } else { String::new() };
        self.hunt(query, None, window, cx);
    }

    pub fn look_inside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.finder.read(cx).value().trim().to_owned();
        if self.finding.is_none() {
            return;
        }
        if query.is_empty() {
            self.finding = Some(Findings::default());
        }
        self.hunt(query, self.open, window, cx);
    }

    pub fn answered(&mut self, number: usize, f: Findings, cx: &mut Context<Self>) {
        if number != self.asked {
            return;
        }
        if self.finding.is_some() {
            self.finding = Some(f);
        } else if self.found.is_some() {
            self.found = Some(f);
        }
        cx.notify();
    }

    /// The text with the words that were looked for standing out.
    fn marked(&self, text: &str, query: &str) -> StyledText {
        let style = HighlightStyle { color: Some(self.p.accent.into()), font_weight: Some(FontWeight::BOLD), ..Default::default() };
        let text = text.replace('\n', " ");
        let places = matches(&text, query);
        StyledText::new(text).with_highlights(places.into_iter().map(|r| (r, style)))
    }

    fn looking(&self, none: bool) -> AnyElement {
        div()
            .p(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(9.))
            .text_size(self.t(14.))
            .text_color(self.p.muted)
            .child(dots(self.motion, "looking", self.p.muted))
            .child(if none { "Looking further back" } else { "Looking for more" })
            .into_any_element()
    }

    /// Everything the big search found.
    pub fn results(&self, f: &Findings, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let mut rows: Vec<AnyElement> = f.chats.iter().map(|c| self.chat_row(c, true, cx)).collect();
        if !f.people.is_empty() {
            rows.push(self.section("People"));
            rows.extend(f.people.iter().map(|c| self.person_row(c, cx)));
        }
        if !f.messages.is_empty() {
            rows.push(self.section("Messages"));
            rows.extend(f.messages.iter().enumerate().map(|(i, m)| {
                let (chat, message) = (m.chat_id, m.message_id);
                let who = if m.outgoing { "You: ".into() } else if m.sender.is_empty() || m.sender == m.chat { String::new() } else { format!("{}: ", m.sender) };
                self.row(("hit", i), format!("{who}{}", m.text), false)
                    .child(face(&p, chat, &m.chat, m.avatar.as_deref(), 42., false))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .items_center()
                                    .child(div().min_w_0().truncate().text_size(self.t(15.)).font_weight(FontWeight::SEMIBOLD).child(m.chat.clone()))
                                    .children(self.badges_of(chat, 15.))
                                    .child(div().flex_1())
                                    .child(div().flex_none().text_size(self.t(12.)).text_color(p.muted).child(short_time(m.time))),
                            )
                            .child(div().text_size(self.t(14.)).text_color(p.muted).line_clamp(2).child(self.marked(&format!("{who}{}", m.text), query))),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_chat(chat, window, cx);
                        this.jump(message, cx);
                    }))
                    .into_any_element()
            }));
        }
        if !f.public.is_empty() {
            rows.push(self.section("On Telegram"));
            rows.extend(f.public.iter().map(|c| self.chat_row(c, false, cx)));
        }
        let none = rows.is_empty();
        if !f.done {
            rows.push(self.looking(none));
        } else if none {
            rows.push(self.nothing("art_empty", "Nothing found", "Check the spelling, or try fewer words."));
        }
        rows
    }

    /// The search field at the top of a chat, with what it found below.
    pub fn finder_bar(&self, f: &Findings, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let query = self.finder.read(cx).value().trim().to_owned();
        let bar = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .pl(px(8.))
            .child(icon("magnifying-glass", p.muted, 18.))
            .child(div().flex_1().min_w_0().child(Input::new(&self.finder).appearance(false)))
            .child(self.round("find-close", "x", "Close the search", 36.).on_click(cx.listener(|this, _, _, cx| {
                this.stop_finding();
                cx.notify();
            })));
        let list = div().id("found").max_h(px(340.)).overflow_y_scroll().children(f.messages.iter().map(|m| {
            let id = m.message_id;
            self.tap(("found", id as u64), m.text.clone())
                .px(px(14.))
                .py(px(8.))
                .rounded(px(16.))
                .hover(|s| s.bg(p.card))
                .child(div().line_clamp(2).child(self.marked(&m.text, &query)))
                .child(div().text_size(self.t(13.)).text_color(p.muted).child(format!("{}, {}", if m.outgoing { "You" } else { &m.sender }, short_time(m.time))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.stop_finding();
                    this.jump(id, cx);
                }))
        }));
        div()
            .m(px(8.))
            .flex_none()
            .p(px(8.))
            .rounded(px(28.))
            .bg(p.solid)
            .shadow_lg()
            .child(bar)
            .when(!query.is_empty(), |d| {
                d.child(if !f.done {
                    list.child(self.looking(f.messages.is_empty()))
                } else if f.messages.is_empty() {
                    list.child(div().p(px(14.)).text_color(p.muted).child("Nothing found"))
                } else {
                    list
                })
            })
            .into_any_element()
    }

    pub fn stop_finding(&mut self) {
        self.finding = None;
        self.asked += 1;
        if let Some(e) = &self.engine {
            e.stop_search();
        }
    }

    // Commands

    pub fn say(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.give(Outgoing::Text { text }, SendOptions::default());
        self.draft.update(cx, |d, cx| d.set_value("", window, cx));
        cx.notify();
    }

    /// The list over the text field. Arrow keys move in it, enter sends.
    pub fn command_list(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.p;
        let text = self.draft.read(cx).value();
        let fits = fitting(&self.commands, &text);
        if fits.is_empty() || self.edit.is_some() {
            return None;
        }
        let several = self.commands.iter().any(|c| c.bot_id != self.commands[0].bot_id);
        let at = self.command_at.min(fits.len() - 1);
        Some(arrive(
            self.motion,
            "commands",
            0.,
            div().relative().rounded(px(24.)).bg(p.solid).shadow_lg().overflow_hidden().child(
                div().id("command-list").track_scroll(&self.command_scroll).max_h(px(280.)).overflow_y_scroll().p(px(5.)).children(fits.into_iter().enumerate().map(|(i, c)| {
                    let (send, fill) = (c.text.clone(), c.text.clone());
                    self.tap(("command", i), format!("/{} {}", c.command, c.description))
                        .px(px(12.))
                        .py(px(6.))
                        .rounded(px(16.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .when(i == at, |d| d.bg(alpha(p.accent, 0.16)))
                        .hover(|s| s.bg(alpha(p.accent, 0.12)))
                        .when(several, |d| d.child(face(&p, c.bot_id, &c.bot, None, 26., false)))
                        .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(format!("/{}", c.command)))
                        .child(div().flex_1().min_w_0().truncate().text_size(self.t(14.)).text_color(p.muted).child(c.description.clone()))
                        // For commands that need a word after them.
                        .child(self.round(("fill", i), "pencil-simple-bold", format!("Write more after /{}", c.command), 32.).on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            let text = format!("{fill} ");
                            this.draft.update(cx, |d, cx| {
                                d.set_value(text, window, cx);
                                d.focus(window, cx);
                            });
                        })))
                        .on_click(cx.listener(move |this, _, window, cx| this.say(send.clone(), window, cx)))
                })),
            ),
        ))
    }

    /// Returns true when the key was for the list.
    pub fn command_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let text = self.draft.read(cx).value().to_string();
        let fits: Vec<String> = fitting(&self.commands, &text).into_iter().map(|c| c.text.clone()).collect();
        if fits.is_empty() || self.edit.is_some() {
            return false;
        }
        let at = self.command_at.min(fits.len() - 1);
        match key {
            "up" => self.command_at = at.checked_sub(1).unwrap_or(fits.len() - 1),
            "down" => self.command_at = (at + 1) % fits.len(),
            "enter" => {
                self.command_at = 0;
                self.say(fits[at].clone(), window, cx);
            }
            "tab" => {
                let text = format!("{} ", fits[at]);
                self.draft.update(cx, |d, cx| d.set_value(text, window, cx));
            }
            "escape" => self.draft.update(cx, |d, cx| d.set_value("", window, cx)),
            _ => return false,
        }
        self.command_scroll.scroll_to_item(self.command_at);
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{fitting, matches};
    use core::prelude::v1::test;
    use telelink_core::Command;

    #[test]
    fn marks_words_in_any_case_and_script() {
        assert_eq!(matches("The Fort and the fort", "FORT"), [4..8, 17..21]);
        assert_eq!(matches("fortress", "fort tress"), [0..8]);
        // This letter gets longer in lower case.
        let text = "İstanbul හමුවෙමු";
        let found = matches(text, "istanbul හමු");
        assert_eq!(found.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>().last(), Some(&"හමු"));
        assert!(matches("abc", "  ").is_empty() && matches("", "a").is_empty());
    }

    #[test]
    fn commands_fit_while_the_first_word_is_typed() {
        let one = |c: &str| Command { command: c.into(), description: String::new(), bot: String::new(), bot_id: 1, text: format!("/{c}") };
        let all = [one("start"), one("stop"), one("help")];
        let names = |t: &str| fitting(&all, t).into_iter().map(|c| c.command.clone()).collect::<Vec<_>>();
        assert_eq!(names("/"), ["start", "stop", "help"]);
        assert_eq!(names("/St"), ["start", "stop"]);
        assert_eq!(names("/help@bot"), ["help"]);
        assert!(names("/start now").is_empty() && names("hello /start").is_empty() && names("").is_empty());
    }
}
