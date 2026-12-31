//! Everything that asks something: right-click menus next to the pointer and sheets that come up from below.

use crate::style::*;
use crate::window::{TeleLink, first_name, many};
use crate::{files, wall};
use chrono::{Local, NaiveDateTime, TimeZone};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;
use telelink_core::*;

#[derive(Clone)]
pub enum Sheet {
    Message(Box<MessageRow>),
    /// What is behind "More" in its menu.
    MessageMore(Box<MessageRow>),
    /// The picture that is looked at.
    Picture(PathBuf),
    /// The chat and the messages.
    Delete(i64, Vec<i64>),
    Forward(i64, Vec<i64>),
    /// A page about somebody or something, see `more.rs`.
    Page,
    Invited(Box<Invite>),
    /// What is new: in this version, or in the newer one.
    News(bool),
    /// When to be reminded of a message.
    Remind(i64, i64),
    /// Go to a day of a chat.
    Day(i64),
    /// Texts the user sends often.
    Quick,
    /// A translation, or a voice message as text.
    Words(String),
    Chat(i64),
    /// The newest messages of a chat, without opening it.
    Peek(i64),
    Leave(i64),
    Save(i64),
    Block(i64, String),
    /// The chat, the messages it is about, and what Telegram asked last.
    Report(i64, Vec<i64>, Option<ReportStep>),
    Call(i64, String),
    Link(String),
    /// A bot's button leads out of the app.
    Leaving(String),
    Attach,
    Poll,
    Contact,
    Place,
    When,
    Files(Vec<PathBuf>),
    Tags(i64),
    /// The tag's number, or 0 for a new one.
    TagEdit(i32),
    Setting(String, Box<Row>),
    Accounts,
    NewSecret,
    StartSecret(i64, String),
    EndSecret(i64),
    Timer(i64),
    Downloads(i64),
    Key(i64),
    NewContact,
    NewGroup,
    NewChannel,
    /// One of the user's own profile pictures.
    RemovePicture(i64),
    /// Somebody to write to, from the plus button.
    NewChat,
    /// Somebody to call.
    NewCall,
    /// Everything a message can be answered with.
    Reactions(Box<MessageRow>),
    /// The emoji next to the user's own name.
    Status,
    /// Something that plays when the message arrives.
    Effects,
    /// What to do with a sticker of the picker.
    Sticker(Box<Sticker>),
    /// A whole pack of stickers, to look at before it is added.
    Pack(i64),
    /// Something an AI assistant wants to do, by its number.
    Wish(String),
    /// An urgent alarm.
    Alarm(String),
}

/// What a click does, ready to be handed to any button.
pub type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

const SECRET_TIMES: [(i32, &str); 7] = [(0, "Off"), (5, "5 seconds"), (30, "30 seconds"), (60, "1 minute"), (3600, "1 hour"), (86_400, "1 day"), (604_800, "1 week")];
/// Telegram allows ordinary chats whole days only.
const TIMES: [(i32, &str); 4] = [(0, "Off"), (86_400, "1 day"), (604_800, "1 week"), (2_678_400, "1 month")];
pub const IDEAS: [&str; 6] = ["Work", "Friends", "Family", "Movies", "Study", "Shopping"];
const DATE: &str = "%Y-%m-%d %H:%M";

const DOWNLOADS: [(&str, &str); 3] = [("", "As in the settings"), ("always", "Always"), ("never", "Never")];

pub fn download_name(what: &str) -> &'static str {
    DOWNLOADS.iter().find(|d| d.0 == what).map_or("", |d| d.1)
}

pub fn timer_name(seconds: i32) -> String {
    match SECRET_TIMES.iter().chain(&TIMES).find(|t| t.0 == seconds) {
        Some(t) => t.1.into(),
        None if seconds % 86_400 == 0 => format!("{} days", seconds / 86_400),
        None if seconds % 3600 == 0 => format!("{} hours", seconds / 3600),
        None => format!("{seconds} seconds"),
    }
}

/// When to send, from what was typed. Telegram refuses times in the past.
fn moment(text: &str, now: i64) -> Option<i64> {
    let t = NaiveDateTime::parse_from_str(text.trim(), DATE).ok()?;
    let at = Local.from_local_datetime(&t).earliest()?.timestamp();
    (at > now + 10).then_some(at)
}

impl TeleLink {
    pub fn close_sheet(&mut self, cx: &mut Context<Self>) {
        self.put_off();
        self.fields.clear();
        // A question asked by a card leads back to it.
        if matches!(self.sheet, Some(Sheet::Setting(..))) && !self.x.cards.is_empty() {
            self.sheet = Some(Sheet::Page);
            return cx.notify();
        }
        self.x.cards.clear();
        (self.sheet, self.at) = (None, None);
        self.hint_typed(cx);
        self.next_wish();
        cx.notify();
    }

    pub fn open_sheet(&mut self, sheet: Sheet, window: &mut Window, cx: &mut Context<Self>) {
        (self.at, self.flag, self.tint) = (None, false, 0);
        if !matches!(sheet, Sheet::Setting(..) | Sheet::Page) {
            self.x.cards.clear();
        }
        (self.x.flags, self.x.vanish) = (Default::default(), 0);
        self.picked.clear();
        self.pixels.clear();
        self.key_image = None;
        // Label, value and whether it is hidden.
        let mut want: Vec<(String, String, bool)> = Vec::new();
        let mut add = |label: &str, value: &str| want.push((label.into(), value.into(), false));
        match &sheet {
            Sheet::Attach => self.open_shelf(cx),
            Sheet::Forward(..) | Sheet::Contact => add("Find a chat", ""),
            Sheet::Reactions(_) => add("Search", ""),
            Sheet::Remind(..) => add("Year-month-day hour:minute", &(Local::now() + chrono::Duration::hours(1)).format(DATE).to_string()),
            Sheet::Day(_) => add("Year-month-day", &Local::now().format("%Y-%m-%d").to_string()),
            Sheet::NewSecret => add("Find a person", ""),
            Sheet::NewChat => add("Search people and chats", ""),
            Sheet::Save(id) => {
                let title = self.engine.as_ref().and_then(|e| e.chat(*id)).map(|c| c.title).unwrap_or_default();
                // A bare phone number is not a name.
                let (first, last) = if title.chars().any(char::is_alphabetic) { title.split_once(' ').unwrap_or((&title, "")) } else { ("", "") };
                add("First name", first);
                add("Last name", last);
            }
            Sheet::Poll => {
                add("Question", "");
                add("Answer 1", "");
                add("Answer 2", "");
            }
            Sheet::Report(_, _, Some(ReportStep::Write { .. })) => add("What happened?", ""),
            Sheet::Place => add("Latitude and longitude, or a map link", ""),
            Sheet::When => add("Year-month-day hour:minute", &(Local::now() + chrono::Duration::hours(1)).format(DATE).to_string()),
            Sheet::Files(all) => {
                // Pictures stand together unless the user wants them one by one.
                self.x.flags[2] = all.len() > 1;
                // What is being written goes under them. A change of an old message and a wish stay where they are.
                if self.edit.is_some() || crate::assist::wish_in(&self.draft.read(cx).value()).is_some() {
                    add("Add a caption", "")
                }
            }
            Sheet::Tags(_) => add("New tag", ""),
            Sheet::TagEdit(id) => {
                let tag = self.tags.iter().find(|t| t.id == *id).cloned();
                self.tint = tag.as_ref().map_or(self.tags.len() as u8 % 8, |t| t.color % 8);
                if let (Some(_), Some(e)) = (&tag, &self.engine) {
                    self.picked = e.chats(Filter::Tag { id: *id }).iter().map(|c| c.id).collect();
                }
                add("Name, like Work or Movies", tag.as_ref().map_or("", |t| &t.name));
                add("Find a chat", "");
            }
            Sheet::Setting(_, row) => match &row.kind {
                RowKind::Form { fields, .. } => want.extend(fields.iter().map(|f| (f.label.clone(), f.value.clone(), f.secret))),
                RowKind::Chats { selected } => {
                    self.picked = selected.clone();
                    add("Find a chat", "");
                }
                _ => {}
            },
            Sheet::NewCall => add("Search your contacts", ""),
            Sheet::NewContact => {
                add("Phone number with country code", "");
                add("First name", "");
                add("Last name", "");
            }
            Sheet::NewGroup => add("Group name", ""),
            Sheet::NewChannel => {
                add("Channel name", "");
                add("What it is about", "");
            }
            Sheet::Key(id) => self.key_picture(*id, window, cx),
            Sheet::Peek(id) => {
                if let Some(e) = &self.engine {
                    e.peek(*id);
                }
            }
            _ => {}
        }
        self.fields.clear();
        for (label, value, secret) in want {
            self.add_field(label, value, secret, window, cx);
        }
        self.sheet = Some(sheet);
        if let Some(first) = self.fields.first() {
            first.update(cx, |f, cx| f.focus(window, cx));
        } else if self.lent() {
            self.draft.update(cx, |d, cx| d.focus(window, cx));
        }
        cx.notify();
    }

    /// Another menu in the place of the open one.
    pub fn next_menu(&mut self, sheet: Sheet, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.at;
        self.open_sheet(sheet, window, cx);
        self.at = at;
    }

    fn add_field(&mut self, label: String, value: String, secret: bool, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| {
            let mut f = InputState::new(window, cx).placeholder(label);
            f.set_value(value, window, cx);
            f.set_masked(secret, window, cx);
            f
        });
        cx.subscribe_in(&field, window, |this, _, e: &InputEvent, window, cx| match e {
            InputEvent::PressEnter { .. } => {
                if !(matches!(this.sheet, Some(Sheet::Files(_))) && this.hint_key("enter", window, cx)) {
                    this.submit(window, cx);
                }
            }
            InputEvent::Change => {
                if matches!(this.sheet, Some(Sheet::Files(_))) {
                    this.hint_typed(cx);
                }
                // The last answer of a poll is always an empty one to go on with.
                if matches!(this.sheet, Some(Sheet::Poll)) && this.fields.len() < 11 && this.fields.last().is_some_and(|f| !f.read(cx).value().is_empty()) {
                    let n = this.fields.len();
                    this.add_field(format!("Answer {n}"), String::new(), false, window, cx);
                }
                cx.notify();
            }
            _ => {}
        })
        .detach();
        self.fields.push(field);
    }

    pub fn typed(&self, i: usize, cx: &App) -> String {
        self.fields.get(i).map(|f| f.read(cx).value().to_string()).unwrap_or_default()
    }

    /// The main button of a sheet, also reached with enter.
    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(sheet), Some(e)) = (self.sheet.clone(), self.engine.clone()) else { return };
        let text = |i: usize| self.typed(i, cx).trim().to_owned();
        match sheet {
            Sheet::Save(id) => {
                let (first, last) = (text(0), text(1));
                if first.is_empty() {
                    return self.tell("A first name is needed.", cx);
                }
                if let Some(c) = e.chat(id) {
                    e.save_contact(c.user_id, first, last);
                }
            }
            Sheet::Poll => {
                let question = text(0);
                let options: Vec<String> = (1..self.fields.len()).map(text).filter(|o| !o.is_empty()).collect();
                if question.is_empty() || options.len() < 2 {
                    return self.tell("A poll needs a question and two answers.", cx);
                }
                let multiple = self.flag;
                self.give(Outgoing::Poll { question, options, multiple, anonymous: true }, SendOptions::default());
            }
            Sheet::Report(chat, about, Some(ReportStep::Write { option, optional })) => {
                if text(0).is_empty() && !optional {
                    return self.tell("Write a few words, so the moderators know what to look for.", cx);
                }
                let (chat, about, option, words) = (chat, about.clone(), option.clone(), text(0));
                self.close_sheet(cx);
                return self.report(chat, about, option, words, window, cx);
            }
            Sheet::Place => match files::place(&text(0)) {
                Some((latitude, longitude)) => self.give(Outgoing::Location { latitude, longitude }, SendOptions::default()),
                None => return self.tell("Paste two numbers like 6.0329, 80.2168, or a link from a map.", cx),
            },
            Sheet::Forward(from, ids) => {
                if self.picked.is_empty() {
                    return self.tell("Choose at least one chat.", cx);
                }
                let how = ForwardOptions { hide_sender: self.x.flags[0], hide_caption: self.x.flags[1], silent: self.x.flags[2] };
                for to in &self.picked {
                    e.forward(from, ids.clone(), *to, how.clone());
                }
                let text = if self.picked.len() == 1 { "Forwarded".into() } else { format!("Forwarded to {} chats", self.picked.len()) };
                self.x.chosen.clear();
                self.tell(text, cx);
            }
            Sheet::Remind(chat, id) => match moment(&text(0), Local::now().timestamp()) {
                Some(at) => e.remind(chat, id, at),
                None => return self.tell("Type a time to come, like 2027-01-31 18:30.", cx),
            },
            Sheet::Day(chat) => match chrono::NaiveDate::parse_from_str(&text(0), "%Y-%m-%d").ok().and_then(|d| Local.from_local_datetime(&d.and_time(Default::default())).earliest()) {
                Some(day) => e.go_to_day(chat, day.timestamp()),
                None => return self.tell("Type a day like 2026-05-31.", cx),
            },
            Sheet::When => match moment(&text(0), Local::now().timestamp()) {
                Some(at) => self.send_so(SendOptions { at, ..Default::default() }, window, cx),
                None => return self.tell("Type a time to come, like 2027-01-31 18:30.", cx),
            },
            Sheet::Files(all) => {
                let (caption, whole) = (self.writing(cx).0.trim().to_owned(), self.flag);
                let f = self.x.flags;
                let mut how = SendOptions { spoiler: f[0], above: f[1], silent: f[3], vanish: self.x.vanish, ..Default::default() };
                if self.lent() {
                    how.emoji = std::mem::take(&mut self.x.custom);
                    self.write(String::new(), window, cx);
                    self.with_chat(|e, id| e.keep_draft(id, String::new()));
                }
                self.send_files(all, caption, whole, how, f[2], window, cx);
            }
            Sheet::Tags(id) => {
                let name = text(0);
                if name.is_empty() {
                    return self.close_sheet(cx);
                }
                let tag = e.save_tag(0, name, self.tags.len() as u8 % 8);
                e.tag_chats(vec![id], tag, true);
                self.fields[0].update(cx, |f, cx| f.set_value("", window, cx));
                self.fresh();
                return cx.notify();
            }
            Sheet::TagEdit(id) => {
                let name = text(0);
                if name.is_empty() {
                    return self.tell("Give the tag a name.", cx);
                }
                let before: Vec<i64> = if id == 0 { vec![] } else { e.chats(Filter::Tag { id }).iter().map(|c| c.id).collect() };
                let tag = e.save_tag(id, name, self.tint);
                let (more, less): (Vec<i64>, Vec<i64>) =
                    (self.picked.iter().copied().filter(|c| !before.contains(c)).collect(), before.iter().copied().filter(|c| !self.picked.contains(c)).collect());
                if !more.is_empty() {
                    e.tag_chats(more, tag, true);
                }
                if !less.is_empty() {
                    e.tag_chats(less, tag, false);
                }
                self.fresh();
            }
            Sheet::Setting(page, row) => match row.kind {
                RowKind::Form { .. } => {
                    let all = (0..self.fields.len()).map(|i| self.typed(i, cx)).collect();
                    if !self.set_setting(&page, &row.id, all, window, cx) {
                        return;
                    }
                }
                RowKind::Chats { .. } => {
                    let all = self.picked.iter().map(i64::to_string).collect();
                    if !self.set_setting(&page, &row.id, all, window, cx) {
                        return;
                    }
                }
                _ => return,
            },
            Sheet::NewContact => {
                let (phone, first, last) = (text(0), text(1), text(2));
                if phone.is_empty() || first.is_empty() {
                    return self.tell("A number and a first name are needed.", cx);
                }
                e.add_contact(phone, first, last);
            }
            Sheet::NewGroup => {
                let name = text(0);
                if name.is_empty() || self.picked.is_empty() {
                    return self.tell("Give the group a name and choose who is in it.", cx);
                }
                e.new_group(name, self.picked.clone());
            }
            Sheet::NewChat => {
                let Some(first) = self.reachable(&text(0)).into_iter().next() else { return };
                self.close_sheet(cx);
                return self.write_to(first.0, first.1, window, cx);
            }
            Sheet::NewChannel => {
                let (name, about) = (text(0), text(1));
                if name.is_empty() {
                    return self.tell("Give the channel a name.", cx);
                }
                e.new_channel(name, about);
            }
            _ => return,
        }
        self.close_sheet(cx);
        if self.sheet.is_none() && self.open.is_some() {
            self.draft.update(cx, |d, cx| d.focus(window, cx));
        }
    }

    // Parts

    /// One thing to choose in a sheet, a menu or a settings group.
    pub fn line(&self, id: impl Into<ElementId>, picture: &str, text: impl Into<SharedString>, danger: bool) -> Tap {
        let (p, text) = (self.p, text.into());
        let ink = if danger { p.danger } else { p.text };
        self.tap(id, text.clone())
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(40.))
            .px(px(12.))
            .py(px(7.))
            .rounded(px(16.))
            .hover(|s| s.bg(alpha(if danger { p.danger } else { p.accent }, 0.13)))
            .when(!picture.is_empty(), |d| d.child(icon(picture, if danger { ink } else { p.accent }, 19.)))
            .child(div().flex_1().min_w_0().text_color(ink).font_weight(FontWeight::MEDIUM).child(text))
    }

    fn choice(&self, id: impl Into<ElementId>, picture: &str, text: impl Into<SharedString>, on: bool) -> Tap {
        self.line(id, picture, text, false).when(on, |d| d.child(icon("check-bold", self.p.accent, 17.)))
    }

    pub fn title(&self, text: impl Into<SharedString>) -> AnyElement {
        div().px(px(12.)).pt(px(6.)).pb(px(4.)).text_size(self.t(19.)).line_height(self.t(25.)).font_weight(FontWeight::BOLD).child(text.into()).into_any_element()
    }

    pub fn small(&self, text: impl Into<SharedString>) -> AnyElement {
        div().px(px(12.)).pb(px(6.)).text_size(self.t(14.)).text_color(self.p.muted).child(text.into()).into_any_element()
    }

    pub fn form_field(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(f) = self.fields.get(i) else { return div().into_any_element() };
        div().flex_none().mx(px(6.)).my(px(3.)).h(px(44.)).px(px(12.)).rounded(px(16.)).bg(alpha(self.p.muted, 0.14)).flex().items_center().gap(px(6.)).child(div().flex_1().min_w_0().child(Input::new(f).appearance(false).text_size(self.t(15.)).line_height(self.t(21.)))).children(self.eraser(f, cx)).into_any_element()
    }

    /// The words under files. Usually it is the message field itself, so nothing gets lost on the way there and back.
    fn caption_field(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.lent() {
            return self.form_field(0, cx);
        }
        div().flex_none().mx(px(6.)).my(px(3.)).min_h(px(44.)).px(px(12.)).py(px(6.)).rounded(px(16.)).bg(alpha(self.p.muted, 0.14)).flex().items_center().child(div().flex_1().min_w_0().child(Textarea::new(&self.draft).appearance(false).text_size(self.t(15.)).line_height(self.t(21.)))).into_any_element()
    }

    fn go_button(&self, text: impl Into<SharedString>, cx: &mut Context<Self>) -> AnyElement {
        self.pill("submit", text).mx(px(6.)).mt(px(8.)).on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))).into_any_element()
    }

    pub fn cancel(&self, cx: &mut Context<Self>) -> AnyElement {
        self.line("cancel", "x", "Cancel", false).on_click(cx.listener(|this, _, _, cx| this.close_sheet(cx))).into_any_element()
    }

    /// Runs something and closes the sheet.
    pub fn deed(&self, id: &'static str, picture: &str, text: impl Into<SharedString>, danger: bool, cx: &mut Context<Self>, what: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> AnyElement {
        self.line(id, picture, text, danger)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.close_sheet(cx);
                what(this, window, cx);
            }))
            .into_any_element()
    }

    fn face_row(&self, key: &'static str, id: i64, name: &str, avatar: Option<&str>, on: bool) -> Tap {
        self.tap((key, id as u64), name.to_owned())
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(10.))
            .py(px(6.))
            .rounded(px(18.))
            .hover(|s| s.bg(alpha(self.p.accent, 0.13)))
            .child(face(&self.p, id, name, avatar, 38., false))
            .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name.to_owned()))
            .children(self.badges_of(id, 15.))
            .child(div().flex_1())
            .when(on, |d| d.child(icon("check-circle-fill", self.p.accent, 22.)))
    }

    /// Chats with a mark on the chosen ones, which come first.
    fn pick_chats(&self, find: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let find = find.trim().to_lowercase();
        if matches!(&self.sheet, Some(Sheet::Setting(_, r)) if r.id.contains("people")) {
            // Only people can be let in or added.
            return self.people.iter().filter(|c| c.name.to_lowercase().contains(&find)).take(80).map(|c| self.face_row("pick-chat", c.user_id, &c.name, c.avatar.as_deref(), self.picked.contains(&c.user_id)).on_click(self.picking(c.user_id, cx)).into_any_element()).collect();
        }
        let mut all = self.engine.as_ref().map(|e| e.chats(Filter::All)).unwrap_or_default();
        let before: Vec<i64> = match &self.sheet {
            Some(Sheet::TagEdit(id)) => all.iter().filter(|c| c.tags.iter().any(|t| t.id == *id)).map(|c| c.id).collect(),
            Some(Sheet::Setting(_, r)) => match &r.kind {
                RowKind::Chats { selected } => selected.clone(),
                _ => vec![],
            },
            _ => vec![],
        };
        // As they were when the sheet opened, so nothing jumps while clicking.
        all.sort_by_key(|c| !before.contains(&c.id));
        all.iter()
            .filter(|c| c.title.to_lowercase().contains(&find))
            .take(80)
            .map(|c| self.face_row("pick-chat", c.id, &c.title, c.avatar.as_deref(), self.picked.contains(&c.id)).on_click(self.picking(c.id, cx)).into_any_element())
            .collect()
    }

    fn picking(&self, id: i64, cx: &mut Context<Self>) -> Click {
        Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
            match this.picked.iter().position(|v| *v == id) {
                Some(at) => drop(this.picked.remove(at)),
                None => this.picked.push(id),
            }
            cx.notify();
        }))
    }

    pub fn dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sheet = self.sheet.clone()?;
        let p = self.p;
        let menu = self.at;
        let rows = self.sheet_rows(&sheet, cx);
        let foot = matches!(sheet, Sheet::Attach).then(|| self.shelf_foot(cx));
        // The reactions stand on their own over the menu, and open to a large plate with all of them.
        let above = match &sheet {
            Sheet::Message(m) if menu.is_some() && self.engine.as_ref().and_then(|e| e.chat(m.chat_id)).is_some_and(|c| c.secret.is_none()) => Some(self.quick_reactions(m, cx)),
            _ => None,
        };
        let (apart, grid) = (above.is_some(), matches!(sheet, Sheet::Reactions(_)));
        let wide = if grid { 392. } else if matches!(sheet, Sheet::Message(_) | Sheet::MessageMore(_)) { 252. } else { 290. };
        let room = window.viewport_size();
        let motion = self.motion;
        let key = std::mem::discriminant(&sheet);
        let key = {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut h = DefaultHasher::new();
            key.hash(&mut h);
            h.finish()
        };
        let list = div().id(("sheet", key)).overflow_y_scroll().p(px(8.)).flex().flex_col().children(rows);
        let shell = div().bg(p.solid).text_color(p.text).rounded(px(26.)).shadow_xl().occlude().overflow_hidden().flex().flex_col().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let body = match menu {
            Some(at) => anchored()
                .position(at)
                .snap_to_window_with_margin(px(10.))
                .child(arrive(
                    motion,
                    ("menu", key),
                    0.,
                    div().relative().flex().flex_col().items_center().gap(px(8.)).children(above).child(shell.w(px(wide)).child(list.max_h((room.height - px(if apart { 100. } else { 40. })).min(px(if grid { 460. } else { 2000. }))))),
                ))
                .into_any_element(),
            None => {
                let shell = shell.relative().w(px(if foot.is_some() { crate::attach::WIDE } else { 430. })).max_w(room.width - px(32.)).child(
                    // The short bar that says it can be put away.
                    div().flex_none().pt(px(9.)).flex().justify_center().child(div().w(px(38.)).h(px(4.)).rounded_full().bg(alpha(p.muted, 0.4))),
                );
                let shell = shell.child(list.when(foot.is_some(), |d| d.min_h(px(290.))).max_h(room.height * if foot.is_some() { 0.62 } else { 0.78 })).children(foot);
                let shell = if motion {
                    shell.with_animation(("up", key), Animation::new(Duration::from_millis(300)), |s, t| s.top(px((1. - over(t)) * 260.)).opacity((t * 3.).min(1.))).into_any_element()
                } else {
                    shell.into_any_element()
                };
                div().absolute().inset_0().flex().items_end().justify_center().pb(px(16.)).child(shell).into_any_element()
            }
        };
        let shade = div().absolute().inset_0().bg(rgba(if menu.is_some() { 0x00000059 } else { 0x000000A8 }));
        let shade = if motion { shade.with_animation(("shade", key), Animation::new(Duration::from_millis(200)), |d, t| d.opacity(t)).into_any_element() } else { shade.into_any_element() };
        Some(
            div()
                .id("shade")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_sheet(cx)))
                .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| this.close_sheet(cx)))
                .child(shade)
                .child(body)
                .into_any_element(),
        )
    }

    fn sheet_rows(&mut self, sheet: &Sheet, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let Some(e) = self.engine.clone() else { return vec![] };
        let to = |s: Sheet, cx: &mut Context<Self>| -> Click { Box::new(cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| this.open_sheet(s.clone(), window, cx))) };
        match sheet {
            Sheet::Page => self.card_rows(&e, cx),
            Sheet::News(mine) => self.news_rows(*mine, cx),
            Sheet::Invited(i) => {
                let (url, count) = (i.url.clone(), if i.channel { format!("Channel, {} subscribers", many(i.members)) } else { format!("Group, {} members", many(i.members)) });
                let mut rows = vec![self.title(i.title.clone()), self.small(count)];
                if !i.about.is_empty() {
                    rows.push(div().px(px(12.)).pb(px(8.)).child(i.about.clone()).into_any_element());
                }
                if i.asks {
                    rows.push(self.small("An admin looks at your request before you are let in."));
                }
                rows.push(self.deed("join-now", "plus", if i.asks { "Ask to join" } else { "Join" }, false, cx, move |this, _, _| if let Some(e) = &this.engine { e.join_by_link(url.clone()) }));
                rows.push(self.cancel(cx));
                rows
            }
            Sheet::Remind(chat, id) => {
                let (chat, id) = (*chat, *id);
                vec![
                    self.title("Remind me"),
                    self.small("Telegram sends it to your Saved messages at that time, on every device."),
                    self.moments(cx, move |this, at, _, _| if let Some(e) = &this.engine { e.remind(chat, id, at) }),
                    self.form_field(0, cx),
                    self.go_button("Remind me", cx),
                ]
            }
            Sheet::Day(_) => vec![self.title("Go to a day"), self.form_field(0, cx), self.go_button("Show this day", cx)],
            Sheet::Quick => {
                let all = e.quick_replies();
                let mut rows = vec![self.title("Quick replies")];
                if all.is_empty() {
                    rows.push(self.small("Write down what you send often, and it is one click away here."));
                }
                rows.extend(all.into_iter().enumerate().map(|(i, text)| {
                    let words = text.clone();
                    self.line(("quick-reply", i), "lightning", text, false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.close_sheet(cx);
                            this.draft.update(cx, |d, cx| {
                                d.insert(words.clone(), window, cx);
                                d.focus(window, cx);
                            });
                        }))
                        .into_any_element()
                }));
                rows.push(self.line("quick-edit", "pencil-simple-bold", "Change your quick replies", false).on_click(self.to_card("quick".into(), cx)).into_any_element());
                rows
            }
            Sheet::Message(m) => self.message_menu(m, false, cx),
            Sheet::MessageMore(m) => self.message_menu(m, true, cx),
            Sheet::Delete(chat, ids) => {
                let (chat, ids) = (*chat, ids.clone());
                let may = e.deletable(chat, ids.clone());
                let del = |all: bool| {
                    let ids = ids.clone();
                    move |this: &mut Self, _: &mut Window, _: &mut Context<Self>| {
                        this.x.chosen.clear();
                        if let Some(e) = &this.engine {
                            e.delete_messages(chat, ids.clone(), all);
                        }
                    }
                };
                let mut rows = vec![self.title(if ids.len() == 1 { "Delete this message?".into() } else { format!("Delete {} messages?", ids.len()) })];
                if !may.for_me && !may.for_all {
                    rows.push(self.small("Here you can only delete your own messages."));
                }
                if may.for_me {
                    rows.push(self.deed("delete-me", "trash", "Delete for me", true, cx, del(false)));
                }
                if may.for_all {
                    rows.push(self.deed("delete-all", "trash", "Delete for everyone", true, cx, del(true)));
                }
                rows.push(self.cancel(cx));
                rows
            }
            Sheet::Forward(from, ids) => {
                let find = self.typed(0, cx).trim().to_lowercase();
                let captions = self.messages.iter().any(|m| m.chat_id == *from && ids.contains(&m.id) && !m.text.is_empty() && !matches!(m.body, Body::Text | Body::Emoji));
                let mut rows = vec![self.title(if ids.len() == 1 { "Forward to".into() } else { format!("Forward {} messages to", ids.len()) }), self.form_field(0, cx)];
                rows.extend(e.chats(Filter::All).iter().filter(|c| c.can_send && c.title.to_lowercase().contains(&find)).take(50).map(|c| {
                    self.face_row("forward", c.id, &c.title, c.avatar.as_deref(), self.picked.contains(&c.id)).on_click(self.picking(c.id, cx)).into_any_element()
                }));
                // These stay in sight below the list.
                let mut foot = vec![self.flag_line(0, "eye-slash", "Hide who wrote it", cx)];
                if captions {
                    foot.push(self.flag_line(1, "text-aa", "Without the caption", cx));
                }
                foot.push(self.flag_line(2, "bell-slash", "Send without a sound", cx));
                foot.push(self.go_button(match self.picked.len() { 0 | 1 => "Forward".into(), n => format!("Forward to {n} chats") }, cx));
                let head: Vec<AnyElement> = rows.drain(..2).collect();
                head.into_iter().chain([div().id("forward-list").max_h(px(330.)).overflow_y_scroll().children(rows).into_any_element()]).chain(foot).collect()
            }
            Sheet::Words(text) => vec![
                self.title("In your words"),
                div().px(px(12.)).pb(px(8.)).text_size(self.t(16.)).child(text.clone()).into_any_element(),
                self.deed("copy-words", "copy", "Copy", false, cx, {
                    let text = text.clone();
                    move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                }),
            ],
            Sheet::Chat(id) => self.chat_menu(*id, cx),
            Sheet::Peek(id) => self.peek_rows(&e, *id, cx),
            Sheet::Leave(id) => {
                let Some(c) = e.chat(*id) else { return vec![] };
                let group = matches!(c.kind, ChatKind::Group | ChatKind::Channel);
                let id = *id;
                vec![
                    self.title(if group { format!("Leave {}?", c.title) } else { format!("Delete the chat with {}?", c.title) }),
                    self.deed("leave-yes", "trash", if group { "Leave" } else { "Delete" }, true, cx, move |this, _, cx| {
                        if this.open == Some(id) {
                            this.leave_chat(cx);
                        }
                        if let Some(e) = &this.engine {
                            e.remove_chat(id);
                        }
                    }),
                    self.cancel(cx),
                ]
            }
            Sheet::Save(_) => vec![self.title("Save to contacts"), self.form_field(0, cx), self.form_field(1, cx), self.go_button("Save", cx)],
            Sheet::Block(user, name) => {
                let user = *user;
                vec![
                    self.title(format!("Block {name}?")),
                    self.small("They can't write to you or call you any more. You can undo it in Privacy and security."),
                    self.deed("block-yes", "prohibit", "Block", true, cx, move |this, window, cx| {
                        this.ask(
                            json!({"@type": "setMessageSenderBlockList", "sender_id": {"@type": "messageSenderUser", "user_id": user}, "block_list": {"@type": "blockListMain"}}),
                            window,
                            cx,
                            |this, v, _, cx| this.tell(if v["@type"] == "error" { v["message"].as_str().unwrap_or("That did not work.").to_owned() } else { "Blocked".into() }, cx),
                        );
                    }),
                    self.cancel(cx),
                ]
            }
            Sheet::Report(chat, about, step) => {
                let (chat, about) = (*chat, about.clone());
                match step {
                    None => vec![
                        self.title(if about.is_empty() { "Report this chat?" } else { "Report this message?" }),
                        self.small("It goes to Telegram's moderators, who may ask what is wrong. The other side is not told who reported it."),
                        self.deed("report-yes", "flag", "Report", true, cx, move |this, window, cx| this.report(chat, about.clone(), String::new(), String::new(), window, cx)),
                        self.cancel(cx),
                    ],
                    Some(ReportStep::Choose { title, options }) => {
                        let mut rows = vec![self.title(title.clone())];
                        rows.extend(options.iter().enumerate().map(|(i, o)| {
                            let (option, about) = (o.id.clone(), about.clone());
                            self.line(("option", i), "", o.text.clone(), false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.close_sheet(cx);
                                    this.report(chat, about.clone(), option.clone(), String::new(), window, cx);
                                }))
                                .into_any_element()
                        }));
                        rows
                    }
                    _ => vec![self.title("Tell the moderators more"), self.form_field(0, cx), self.go_button("Send report", cx)],
                }
            }
            Sheet::Call(user, name) => {
                let user = *user;
                let call = |video: bool| {
                    let name = name.clone();
                    move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| this.start_call(user, name.clone(), video, window, cx)
                };
                vec![
                    self.title(format!("Call {name}")),
                    self.deed("voice", "phone-fill", "Voice call", false, cx, call(false)),
                    self.deed("video", "video-camera-fill", "Video call", false, cx, call(true)),
                ]
            }
            Sheet::Link(url) => {
                let (copy, open) = (url.clone(), url.clone());
                vec![
                    self.title("Your call link"),
                    self.small(url.clone()),
                    self.small("Anyone with this link can join. It opens in Telegram's own apps, TeleLink cannot join group calls yet."),
                    self.deed("copy-link", "copy", "Copy the link", false, cx, move |this, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                        this.tell("Copied", cx);
                    }),
                    self.deed("open-link", "globe", "Open it", false, cx, move |_, _, cx| crate::files::open_link(&open, cx)),
                ]
            }
            Sheet::Leaving(url) => {
                let (copy, open) = (url.clone(), url.clone());
                vec![
                    self.title("Open this link?"),
                    self.small(url.clone()),
                    self.small("The button did not say where it leads. Open it only if you know the address."),
                    self.deed("leave", "globe", "Open it", false, cx, move |_, _, cx| crate::files::open_link(&open, cx)),
                    self.deed("copy-address", "copy", "Copy the address", false, cx, move |this, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                        this.tell("Copied", cx);
                    }),
                    self.deed("stay", "x", "Cancel", false, cx, |_, _, _| {}),
                ]
            }
            Sheet::Attach => self.shelf_rows(cx),
            Sheet::Poll => {
                let many = self.flag;
                let mut rows = vec![self.title("New poll")];
                rows.extend((0..self.fields.len()).map(|i| self.form_field(i, cx)));
                rows.push(self.flag_row("poll-many", "Allow several answers", many, cx));
                rows.push(self.go_button("Send poll", cx));
                rows
            }
            Sheet::Contact => {
                let find = self.typed(0, cx).trim().to_lowercase();
                let mut rows = vec![self.title("Send a contact"), self.form_field(0, cx)];
                rows.extend(self.people.iter().filter(|c| c.name.to_lowercase().contains(&find)).take(60).map(|c| {
                    let (user, name) = (c.user_id, c.name.clone());
                    self.face_row("contact", user, &name, c.avatar.as_deref(), false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.close_sheet(cx);
                            let (first, last) = name.split_once(' ').unwrap_or((&name, ""));
                            let (first_name, last_name) = (first.to_owned(), last.to_owned());
                            this.ask(json!({"@type": "getUser", "user_id": user}), window, cx, move |this, v, _, _| {
                                let phone = v["phone_number"].as_str().unwrap_or_default().to_owned();
                                this.give(Outgoing::Contact { phone, first_name, last_name, user_id: user }, SendOptions::default());
                            });
                        }))
                        .into_any_element()
                }));
                rows
            }
            Sheet::Place => vec![
                self.title("Send a location"),
                self.form_field(0, cx),
                self.small("In Google Maps, right-click a place to copy its numbers, or paste the page's address."),
                self.go_button("Send", cx),
            ],
            Sheet::Sticker(s) => self.sticker_menu(s, cx),
            Sheet::Picture(path) => {
                let (copy, save, show) = (path.clone(), path.clone(), path.clone());
                vec![
                    self.deed("copy-picture", "copy", "Copy", false, cx, move |this, _, cx| this.copy_picture(copy.clone(), cx)),
                    self.deed("save-picture", "download-simple", "Save a copy", false, cx, move |this, window, cx| this.save_copy(save.clone(), window, cx)),
                    self.deed("show-picture", "folder", "Show in its folder", false, cx, move |_, _, cx| {
                        crate::files::mark_foreign(&show);
                        cx.reveal_path(&show);
                    }),
                ]
            }
            Sheet::Pack(id) => self.pack_rows(*id, cx),
            Sheet::When => vec![
                self.deed("silent", "bell-slash", "Send without a sound", false, cx, |this, window, cx| this.send_so(SendOptions { silent: true, ..Default::default() }, window, cx)),
                if self.x.later.is_none() && self.draft.read(cx).value().contains('.') {
                    self.deed("bare", "link", "Send without a card for the link", false, cx, |this, window, cx| this.send(SendOptions { bare: true, ..Default::default() }, window, cx))
                } else {
                    div().into_any_element()
                },
                if self.x.later.is_none() && self.chat().is_some_and(|c| c.kind == ChatKind::Person && c.secret.is_none()) {
                    self.line("with-effect", "sparkle", "Send with an effect", false)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.x.effect = 0;
                            if let Some(e) = &this.engine {
                                e.load_message_effects();
                            }
                            this.open_sheet(Sheet::Effects, window, cx);
                        }))
                        .into_any_element()
                } else {
                    div().into_any_element()
                },
                div().px(px(12.)).pt(px(6.)).text_size(self.t(14.)).text_color(p.muted).child("Or at a certain time").into_any_element(),
                self.moments(cx, |this, at, window, cx| this.send_so(SendOptions { at, ..Default::default() }, window, cx)),
                self.form_field(0, cx),
                self.go_button("Send later", cx),
            ],
            Sheet::Files(all) => {
                let person = self.chat().is_some_and(|c| c.kind == ChatKind::Person);
                let photos = all.iter().filter(|f| files::is_photo(f)).count();
                let mut rows = vec![self.title(if all.len() == 1 { "Send this?".into() } else { format!("Send {} files?", all.len()) })];
                rows.push(
                    div()
                        .flex_none()
                        .flex()
                        .flex_wrap()
                        .justify_center()
                        .gap(px(6.))
                        .p(px(6.))
                        .children(all.iter().enumerate().take(9).map(|(i, f)| {
                            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            if files::is_photo(f) {
                                let (wide, tall) = if all.len() == 1 { (300., 180.) } else { (118., 118.) };
                                div()
                                    .relative()
                                    .w(px(wide))
                                    .h(px(tall))
                                    .child(img(f.clone()).w(px(wide)).h(px(tall)).aspect_ratio(wide / tall).rounded(px(18.)).object_fit(if all.len() == 1 { ObjectFit::Contain } else { ObjectFit::Cover }))
                                    .child(
                                        // A pressed button moves by itself, so its place is that of the one around it.
                                        div().absolute().right(px(6.)).bottom(px(6.)).child(self.tap(("edit-picture", i), format!("Edit {name}"))
                                            .size(px(34.))
                                            .rounded_full()
                                            .bg(rgba(0x0000008C))
                                            .hover(|s| s.bg(rgba(0x000000C0)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(icon("pencil-simple-bold", white(), 16.))
                                            .on_click(cx.listener(move |this, _, window, cx| this.edit_picture(i, window, cx)))),
                                    )
                                    .into_any_element()
                            } else {
                                div()
                                    .w(px(118.))
                                    .h(px(118.))
                                    .p(px(10.))
                                    .rounded(px(18.))
                                    .bg(alpha(p.muted, 0.14))
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(7.))
                                    .child(icon("file-fill", p.accent, 32.))
                                    .child(div().w_full().text_center().truncate().text_size(self.snug(12.)).child(name))
                                    .into_any_element()
                            }
                        }))
                        .into_any_element(),
                );
                if all.len() > 9 {
                    rows.push(self.small(format!("and {} more", all.len() - 9)));
                }
                rows.push(self.caption_field(cx));
                rows.extend(self.hint_list(cx));
                let words = self.writing(cx).0;
                if e.too_long_below(&words) {
                    rows.push(self.small("This is too long for a caption. It is sent as its own message right after."));
                }
                if photos > 0 {
                    rows.push(self.flag_row("whole", "Send as files, without making them smaller", self.flag, cx));
                }
                if !self.flag && (photos > 0 || all.iter().any(|f| files::is_film(f))) {
                    rows.push(self.flag_line(0, "eye-slash", "Hide as a spoiler", cx));
                    if !words.trim().is_empty() {
                        rows.push(self.flag_line(1, "text-aa", "Caption above the picture", cx));
                    }
                    if person {
                        // Telegram allows this between two people only.
                        rows.push(div().px(px(12.)).pt(px(6.)).text_size(self.t(14.)).text_color(p.muted).child("How long it can be seen").into_any_element());
                        rows.push(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(7.))
                                .p(px(6.))
                                .children([(0, "Always"), (-1, "Once"), (5, "5 s"), (30, "30 s"), (60, "1 min")].map(|(v, name)| {
                                    self.chip(name, name, self.x.vanish == v).on_click(cx.listener(move |this, _, _, cx| {
                                        this.x.vanish = v;
                                        cx.notify();
                                    }))
                                }))
                                .into_any_element(),
                        );
                    }
                }
                if all.len() > 1 {
                    rows.push(self.flag_line(2, "squares-four", "Keep them together", cx));
                }
                rows.push(self.flag_line(3, "bell-slash", "Send without a sound", cx));
                rows.push(self.go_button("Send", cx));
                rows
            }
            Sheet::Tags(id) => {
                let id = *id;
                let Some(c) = e.chat(id) else { return vec![] };
                let mut rows = vec![self.title(format!("Tags for {}", c.title))];
                rows.extend(self.tags.iter().map(|t| {
                    let (tag, on) = (t.id, c.tags.iter().any(|x| x.id == t.id));
                    self.tag_row(t, on, None)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(e) = &this.engine {
                                e.tag_chats(vec![id], tag, !on);
                            }
                            this.fresh();
                            cx.notify();
                        }))
                        .into_any_element()
                }));
                rows.push(self.form_field(0, cx));
                if self.typed(0, cx).trim().is_empty() {
                    rows.push(self.ideas(Some(id), cx));
                }
                rows.push(self.small(concat!("Only you see your tags. They are kept on this ", pc!(), ".")));
                rows.push(self.go_button(if self.typed(0, cx).trim().is_empty() { "Done" } else { "Add this tag" }, cx));
                rows
            }
            Sheet::TagEdit(id) => {
                let tag = *id;
                let mut rows = vec![self.title(if tag == 0 { "New tag" } else { "Change tag" }), self.form_field(0, cx)];
                rows.push(
                    div()
                        .flex()
                        .justify_between()
                        .px(px(12.))
                        .py(px(8.))
                        .children((0..8u8).map(|i| {
                            self.tap(("ink", i as usize), INK_NAMES[i as usize])
                                .size(px(36.))
                                .rounded_full()
                                .bg(tag_ink(&p, i))
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(self.tint == i, |d| d.child(icon("check-bold", p.solid, 17.)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.tint = i;
                                    cx.notify();
                                }))
                        }))
                        .into_any_element(),
                );
                rows.push(self.go_button("Save", cx));
                if tag != 0 {
                    rows.push(self.deed("tag-gone", "trash", "Delete this tag", true, cx, move |this, _, _| {
                        if let Some(e) = &this.engine {
                            e.remove_tag(tag);
                        }
                        this.fresh();
                    }));
                }
                rows.push(self.section("Chats with this tag"));
                rows.push(self.form_field(1, cx));
                rows.extend(self.pick_chats(&self.typed(1, cx), cx));
                rows
            }
            Sheet::Setting(page, row) => {
                let set = |v: Vec<String>, cx: &mut Context<Self>| -> Click {
                    let (page, id) = (page.clone(), row.id.clone());
                    Box::new(cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| {
                        this.close_sheet(cx);
                        this.set_setting(&page, &id, v.clone(), window, cx);
                    }))
                };
                match &row.kind {
                    RowKind::Choice { options, selected } => {
                        let mut rows = vec![self.title(row.title.clone())];
                        rows.extend(options.iter().enumerate().map(|(i, o)| self.choice(("option", i), "", o.label.clone(), o.value == *selected).on_click(set(vec![o.value.clone()], cx)).into_any_element()));
                        rows
                    }
                    RowKind::Form { fields, submit } => {
                        let mut rows = vec![self.title(row.title.clone())];
                        for (i, f) in fields.iter().enumerate() {
                            // A field that is filled no longer says what it is for.
                            if fields.len() > 1 || !f.value.is_empty() {
                                rows.push(div().px(px(12.)).pt(px(6.)).text_size(self.t(13.)).text_color(p.muted).child(f.label.clone()).into_any_element());
                            }
                            rows.push(self.form_field(i, cx));
                        }
                        rows.push(self.go_button(submit.clone(), cx));
                        rows
                    }
                    RowKind::Action { confirm, danger } => {
                        vec![self.title(confirm.clone()), self.line("yes", "check-bold", "Yes", *danger).on_click(set(vec![], cx)).into_any_element(), self.cancel(cx)]
                    }
                    RowKind::Chats { .. } => {
                        let mut rows = vec![self.title(row.title.clone()), self.form_field(0, cx), self.go_button("Save", cx)];
                        rows.extend(self.pick_chats(&self.typed(0, cx), cx));
                        rows
                    }
                    _ => vec![],
                }
            }
            Sheet::Accounts => self.account_rows(cx),
            Sheet::NewSecret => {
                let find = self.typed(0, cx).trim().to_lowercase();
                let mut rows = vec![self.title("New secret chat"), self.small("With whom?"), self.form_field(0, cx)];
                rows.extend(self.people.iter().filter(|c| c.name.to_lowercase().contains(&find)).map(|c| {
                    self.face_row("secret-with", c.user_id, &c.name, c.avatar.as_deref(), false).on_click(to(Sheet::StartSecret(c.user_id, c.name.clone()), cx)).into_any_element()
                }));
                rows
            }
            Sheet::StartSecret(user, name) => {
                let user = *user;
                vec![
                    self.title(format!("Start a secret chat with {name}?")),
                    self.small(concat!("Messages are encrypted from this ", pc!(), " to their device. Not even Telegram can read them.")),
                    self.small(format!(
                        concat!("They stay on this ", pc!(), " only: they don't show up on your phone, and they are gone if you log out or remove TeleLink. {} has to come online once before you can write."),
                        first_name(name)
                    )),
                    self.deed("secret-yes", "lock-fill", "Start", false, cx, move |this, _, _| {
                        this.close_profile();
                        if let Some(e) = &this.engine {
                            e.start_secret(user);
                        }
                    }),
                    self.cancel(cx),
                ]
            }
            Sheet::EndSecret(id) => {
                let id = *id;
                vec![
                    self.title("End this secret chat?"),
                    self.small("Nobody can write in it any more. You can start a new one whenever you like."),
                    self.deed("end-yes", "lock-open", "End it", true, cx, move |this, _, _| {
                        if let Some(e) = &this.engine {
                            e.close_secret(id);
                        }
                    }),
                    self.cancel(cx),
                ]
            }
            Sheet::Timer(id) => {
                let id = *id;
                let Some(c) = e.chat(id) else { return vec![] };
                let secret = c.secret.is_some();
                let mut rows = vec![
                    self.title("Delete new messages after"),
                    self.small(if secret { "The time starts when a message has been seen." } else { "This is for everybody in the chat, and for new messages only." }),
                ];
                rows.extend((if secret { &SECRET_TIMES[..] } else { &TIMES[..] }).iter().map(|&(s, text)| {
                    self.choice(("time", s as usize), "", text, c.timer == s)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(e) = &this.engine {
                                e.set_timer(id, s);
                            }
                            this.close_sheet(cx);
                        }))
                        .into_any_element()
                }));
                rows
            }
            Sheet::Downloads(id) => {
                let (id, now) = (*id, e.auto_download(*id));
                let mut rows = vec![self.title("Download media by itself"), self.small("Photos, videos and files of this chat. The settings under Data and storage are for all the others.")];
                rows.extend(DOWNLOADS.iter().enumerate().map(|(i, &(what, text))| {
                    self.choice(("download", i), "", text, now == what)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(e) = &this.engine {
                                e.set_auto_download(id, what.into());
                            }
                            this.close_sheet(cx);
                        }))
                        .into_any_element()
                }));
                rows
            }
            Sheet::Key(id) => {
                let name = e.chat(*id).map(|c| first_name(&c.title)).unwrap_or_default();
                let picture = image::RgbaImage::from_fn(216, 216, |x, y| {
                    let c = self.pixels.get((y / 18 * 12 + x / 18) as usize).copied().unwrap_or(0x808080);
                    image::Rgba([(c >> 16) as u8, (c >> 8) as u8, c as u8, 255])
                });
                let ready = !self.pixels.is_empty();
                vec![
                    self.title("Encryption key"),
                    div()
                        .p(px(8.))
                        .flex()
                        .justify_center()
                        .child(if ready { img(self.key_image.get_or_insert_with(|| wall::picture(picture)).clone()).size(px(216.)).rounded(px(20.)).into_any_element() } else { self.dots(p.accent) })
                        .into_any_element(),
                    self.small(format!("If {name} sees the same picture, nobody is reading along. Compare it face to face or in a call.")),
                ]
            }
            Sheet::Wish(id) => self.wish_rows(id, cx),
            Sheet::Alarm(id) => self.alarm_rows(id, cx),
            Sheet::NewContact => vec![self.title("New contact"), self.form_field(0, cx), self.form_field(1, cx), self.form_field(2, cx), self.go_button("Save", cx)],
            Sheet::NewGroup => {
                let mut rows = vec![self.title("New group"), self.form_field(0, cx), self.go_button(if self.picked.is_empty() { "Create".into() } else { format!("Create with {}", self.picked.len()) }, cx), self.section("Who is in it")];
                rows.extend(
                    self.people.iter().map(|c| self.face_row("member", c.user_id, &c.name, c.avatar.as_deref(), self.picked.contains(&c.user_id)).on_click(self.picking(c.user_id, cx)).into_any_element()),
                );
                rows
            }
            Sheet::RemovePicture(id) => {
                let id = *id;
                vec![
                    self.title("Remove this picture?"),
                    self.small("It is taken off your Telegram profile, on all your devices."),
                    self.deed("picture-gone", "trash", "Remove", true, cx, move |this, _, _| {
                        if let Some(e) = &this.engine {
                            e.remove_picture(id);
                        }
                        this.slide = (0, std::time::Instant::now());
                    }),
                    self.cancel(cx),
                ]
            }
            Sheet::NewChat => {
                let find = self.typed(0, cx);
                let all = self.reachable(&find);
                let way = |id: &'static str, picture: &str, name: &'static str| {
                    self.tap(id, name)
                        .flex_1()
                        .py(px(8.))
                        .rounded(px(18.))
                        .hover(|s| s.bg(alpha(p.accent, 0.1)))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.))
                        .text_size(self.snug(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(div().size(px(46.)).rounded_full().bg(alpha(p.accent, 0.16)).flex().items_center().justify_center().child(icon(picture, p.accent, 21.)))
                        .child(name)
                };
                let mut rows = vec![self.title("New chat"), self.form_field(0, cx)];
                if find.trim().is_empty() {
                    rows.push(
                        div()
                            .flex()
                            .px(px(4.))
                            .py(px(6.))
                            .child(way("way-contact", "user", "Contact").on_click(to(Sheet::NewContact, cx)))
                            .child(way("way-group", "users-three", "Group").on_click(to(Sheet::NewGroup, cx)))
                            .child(way("way-channel", "screencast", "Channel").on_click(to(Sheet::NewChannel, cx)))
                            .child(way("way-secret", "lock", "Secret chat").on_click(to(Sheet::NewSecret, cx)))
                            .into_any_element(),
                    );
                }
                rows.extend(all.iter().take(60).map(|(chat, user, name, photo, online)| {
                    let (chat, user) = (*chat, *user);
                    self.face_row("write-to", if chat != 0 { chat } else { user }, name, photo.as_deref(), false)
                        .when(*online, |d| d.child(div().size(px(9.)).rounded_full().bg(rgb(ONLINE))))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.close_sheet(cx);
                            this.write_to(chat, user, window, cx);
                        }))
                        .into_any_element()
                }));
                if !find.trim().is_empty() {
                    let words = find.trim().to_owned();
                    rows.push(
                        self.line("wider", "magnifying-glass", format!("Search all of Telegram for \u{201c}{words}\u{201d}"), false)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.close_sheet(cx);
                                this.tab = crate::window::Tab::Chats;
                                this.search.update(cx, |s, cx| {
                                    s.set_value(words.clone(), window, cx);
                                    s.focus(window, cx);
                                });
                                this.look_outside(window, cx);
                            }))
                            .into_any_element(),
                    );
                }
                rows
            }
            Sheet::NewCall => {
                let find = self.typed(0, cx).trim().to_lowercase();
                let fits: Vec<Person> = self.people.iter().filter(|c| c.name.to_lowercase().contains(&find)).cloned().collect();
                let mut rows = vec![self.title("New call"), self.form_field(0, cx)];
                if fits.is_empty() {
                    rows.push(self.small(if find.is_empty() { "Your Telegram contacts show up here." } else { "Nobody with that name." }));
                }
                rows.extend(fits.iter().map(|c| {
                    let (user, name) = (c.user_id, c.name.clone());
                    let ring = |id: &'static str, picture: &str, label: String, video: bool, cx: &mut Context<Self>| {
                        let name = name.clone();
                        self.soft((id, user as u64), picture, label).on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_sheet(cx);
                            this.start_call(user, name.clone(), video, window, cx);
                        }))
                    };
                    let (voice, video) = (ring("ring", "phone-fill", format!("Call {}", c.name), false, cx), ring("ring-video", "video-camera-fill", format!("Video call {}", c.name), true, cx));
                    self.face_row("to-call", user, &c.name, c.avatar.as_deref(), false)
                        .when(c.online, |d| d.child(div().text_size(self.t(13.)).text_color(p.accent).child("online")))
                        .child(voice)
                        .child(video)
                        .on_click(to(Sheet::Call(user, c.name.clone()), cx))
                        .into_any_element()
                }));
                rows
            }
            Sheet::Reactions(m) => self.reaction_rows(m, cx),
            Sheet::Status => self.status_rows(cx),
            Sheet::Effects => self.effect_rows(cx),
            Sheet::NewChannel => vec![self.title("New channel"), self.form_field(0, cx), self.form_field(1, cx), self.go_button("Create", cx)],
        }
    }

    /// Chats to write in, then people without a chat yet: chat or 0, person or 0, name, picture and whether they are online.
    fn reachable(&self, find: &str) -> Vec<(i64, i64, String, Option<String>, bool)> {
        let find = find.trim().to_lowercase();
        let chats = self.engine.as_ref().map(|e| e.chats(Filter::All)).unwrap_or_default();
        let fits = |name: &str| name.to_lowercase().contains(&find);
        let people = self.people.iter().filter(|c| fits(&c.name) && !chats.iter().any(|x| x.user_id == c.user_id && x.secret.is_none())).map(|c| (0, c.user_id, c.name.clone(), c.avatar.clone(), c.online));
        chats.iter().filter(|c| c.can_send && fits(&c.title)).map(|c| (c.id, c.user_id, c.title.clone(), c.avatar.clone(), c.online)).chain(people).collect()
    }

    fn write_to(&mut self, chat: i64, user: i64, window: &mut Window, cx: &mut Context<Self>) {
        if chat != 0 {
            self.open_chat(chat, window, cx);
        } else if let Some(e) = &self.engine {
            e.open_person(user);
        }
    }

    fn flag_row(&self, id: &'static str, text: &'static str, on: bool, cx: &mut Context<Self>) -> AnyElement {
        self.line(id, "", text, false)
            .child(self.switch(on))
            .on_click(cx.listener(|this, _, _, cx| {
                this.flag = !this.flag;
                cx.notify();
            }))
            .into_any_element()
    }

    pub fn switch(&self, on: bool) -> AnyElement {
        let p = self.p;
        let track = div().relative().flex_none().w(px(44.)).h(px(26.)).rounded_full().bg(if on { p.accent } else { alpha(p.muted, 0.45) });
        let knob = div().absolute().top(px(3.)).size(px(20.)).rounded_full().bg(if on { p.on_accent } else { p.solid });
        let place = move |t: f32| px(if on { 3. + 18. * t } else { 21. - 18. * t });
        track
            .child(if self.motion {
                knob.with_animation(("knob", on as usize), Animation::new(Duration::from_millis(230)), move |k, t| k.left(place(over(t)))).into_any_element()
            } else {
                knob.left(place(1.)).into_any_element()
            })
            .into_any_element()
    }

    /// The order is the one of Telegram. What is needed less often is behind "More".
    fn message_menu(&self, m: &MessageRow, more: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(chat) = self.engine.as_ref().and_then(|e| e.chat(m.chat_id)) else { return vec![] };
        let secret = chat.secret.is_some();
        let mut rows = Vec::new();
        let row = m.clone();
        // Whoever protects a chat, or sends something to be seen once, does not want copies.
        let free = !chat.protected && !m.once;
        let text = !m.text.trim().is_empty();
        let (chat_id, id) = (m.chat_id, m.id);
        if more {
            if let (Body::Gif, true, Some(media)) = (m.body, free, &m.media) {
                let file = media.file;
                rows.push(self.deed("keep-gif", "gif", "Keep with my GIFs", false, cx, move |this, _, cx| {
                    if let Some(e) = &this.engine {
                        e.keep_gif(file, true);
                    }
                    this.tell("Kept with your GIFs", cx);
                }));
            }
            if let (Body::Sticker, Some(media)) = (m.body, &m.media) {
                rows.extend(self.sticker_deeds(media, cx));
            }
            if m.poll.as_ref().is_some_and(|p| !p.closed) && m.outgoing {
                rows.push(self.deed("stop-poll", "hourglass", "Close the poll", false, cx, move |this, _, _| if let Some(e) = &this.engine { e.stop_poll(chat_id, id) }));
            }
            if !secret && free {
                let on = self.engine.as_ref().is_some_and(|e| e.is_starred(chat_id, id));
                rows.push(self.deed("star", if on { "star-fill" } else { "star" }, if on { "Remove the star" } else { "Star" }, false, cx, move |this, _, cx| {
                    if let Some(e) = &this.engine {
                        e.star(chat_id, id, !on);
                    }
                    if !on {
                        this.tell("Starred. Find it under Settings, Starred messages", cx);
                    }
                }));
                let remind = Sheet::Remind(chat_id, id);
                rows.push(self.line("remind", "clock-bold", "Remind me", false).on_click(cx.listener(move |this, _, window, cx| this.open_sheet(remind.clone(), window, cx))).into_any_element());
            }
            if !secret {
                rows.push(self.line("about-message", "info", "About this message", false).on_click(self.to_card(format!("message/{chat_id}/{id}"), cx)).into_any_element());
            }
            return rows;
        }
        if m.outgoing && m.delivery == Delivery::Failed {
            rows.push(self.deed("again", "arrow-counter-clockwise", "Try again", false, cx, move |this, _, _| if let Some(e) = &this.engine { e.send_again(chat_id, id) }));
        }
        if chat.can_send {
            rows.push(self.deed("reply", "arrow-bend-up-left", "Reply", false, cx, {
                let row = row.clone();
                move |this, window, cx| {
                    (this.reply, this.edit, this.quote) = (Some(row.clone()), None, None);
                    this.draft.update(cx, |d, cx| d.focus(window, cx));
                }
            }));
        }
        if m.outgoing && !m.once && matches!(m.body, Body::Text | Body::Emoji | Body::Photo | Body::Video | Body::Gif | Body::File | Body::Audio | Body::Voice) {
            rows.push(self.deed("edit", "pencil-simple-bold", if matches!(m.body, Body::Text | Body::Emoji) { "Edit" } else { "Edit Caption" }, false, cx, {
                let row = row.clone();
                move |this, window, cx| {
                    // What was being written comes back afterwards.
                    if this.edit.is_none() {
                        this.x.begun = this.draft.read(cx).value().to_string();
                    }
                    (this.edit, this.reply, this.quote) = (Some(row.clone()), None, None);
                    let text = this.engine.as_ref().map(|e| e.editable(row.chat_id, row.id)).unwrap_or_default();
                    this.write(text, window, cx);
                    this.draft.update(cx, |d, cx| d.focus(window, cx));
                }
            }));
        }
        if free && text {
            let words = m.text.clone();
            // What is marked in it comes first.
            if let Some((part, place)) = self.x.picked.as_ref().filter(|p| p.message == (m.chat_id, m.id) && !p.words.is_empty()).map(|p| (p.words.clone(), p.place.clone())) {
                let units = |at: usize| m.text.get(..at).map_or(0, |t| t.encode_utf16().count() as u32);
                if chat.can_send && !secret && let Some(q) = telelink_core::quote(m, units(place.start), units(place.end)) {
                    let row = row.clone();
                    rows.push(self.deed("quote", "arrow-bend-up-left", "Quote and reply", false, cx, move |this, window, cx| {
                        (this.reply, this.edit, this.quote) = (Some(row.clone()), None, Some(q.clone()));
                        this.draft.update(cx, |d, cx| d.focus(window, cx));
                    }));
                }
                rows.push(self.deed("copy-marked", "copy", "Copy selected text", false, cx, move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(part.clone()))));
            }
            rows.push(self.deed("copy", "copy", "Copy", false, cx, move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(words.clone()))));
        }
        if !secret && text && m.body != Body::Call {
            rows.push(self.deed("translate", "translate", "Translate", false, cx, move |this, window, cx| {
                let ask = json!({"@type": "translateMessageText", "chat_id": chat_id, "message_id": id, "to_language_code": this.pref("translate"), "tone": ""});
                this.ask(ask, window, cx, |this, v, window, cx| {
                    let said = v["text"].as_str().or(v["message"].as_str()).filter(|s| !s.is_empty()).unwrap_or("Translation needs a real account.").to_owned();
                    this.open_sheet(Sheet::Words(said), window, cx);
                });
            }));
        }
        if !secret && matches!(m.body, Body::Voice | Body::VideoNote) {
            rows.push(self.deed("speech", "text-aa", "Turn into text", false, cx, move |this, window, cx| {
                this.ask(json!({"@type": "recognizeSpeech", "chat_id": chat_id, "message_id": id}), window, cx, move |this, v, window, cx| {
                    if v["@type"] == "error" {
                        return this.tell("Telegram gives accounts without Premium only a few of these a week.", cx);
                    }
                    this.listen(chat_id, id, 15, window, cx);
                });
            }));
        }
        if matches!(chat.kind, ChatKind::Group | ChatKind::Channel) {
            rows.push(self.deed("copy-link-to", "link", "Copy Message Link", false, cx, move |this, _, _| if let Some(e) = &this.engine { e.copy_link(chat_id, id) }));
        }
        let mine = chat.manages || !matches!(chat.kind, ChatKind::Group | ChatKind::Channel);
        if !secret && (mine || chat.kind == ChatKind::Group) {
            let on = m.pinned;
            rows.push(self.deed("pin-message", if on { "push-pin-slash" } else { "push-pin" }, if on { "Unpin" } else { "Pin" }, false, cx, move |this, _, _| {
                if let Some(e) = &this.engine {
                    if on { e.unpin_message(chat_id, id) } else { e.pin_message(chat_id, id) }
                }
            }));
        }
        if free {
            let to = Sheet::Forward(m.chat_id, vec![m.id]);
            rows.push(self.line("forward", "arrow-bend-up-right", "Forward", false).on_click(cx.listener(move |this, _, window, cx| this.open_sheet(to.clone(), window, cx))).into_any_element());
        }
        rows.push(self.deed("choose", "check-circle", "Select", false, cx, move |this, _, _| this.choose(id)));
        rows.extend(self.seen_line(m, cx));
        if !secret {
            let all = Sheet::MessageMore(Box::new(row));
            rows.push(self.line("message-more", "dots-three", "More", false).on_click(cx.listener(move |this, _, window, cx| this.next_menu(all.clone(), window, cx))).into_any_element());
        }
        if !secret && !m.outgoing {
            let report = Sheet::Report(chat_id, vec![id], None);
            rows.push(self.line("report", "flag", "Report", true).on_click(cx.listener(move |this, _, window, cx| this.open_sheet(report.clone(), window, cx))).into_any_element());
        }
        let gone = Sheet::Delete(chat_id, vec![id]);
        rows.push(self.line("delete", "trash", "Delete", true).on_click(cx.listener(move |this, _, window, cx| this.open_sheet(gone.clone(), window, cx))).into_any_element());
        rows
    }

    fn report(&mut self, chat: i64, about: Vec<i64>, option: String, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let request = serde_json::from_str(&report_request(chat, about.clone(), option, text)).unwrap_or_default();
        self.ask(request, window, cx, move |this, v, window, cx| match report_step(v.to_string()) {
            ReportStep::Done => this.tell("Thank you. Telegram's moderators will look at it.", cx),
            ReportStep::Messages => this.tell("Telegram wants to know which message. Open its menu and choose Report.", cx),
            ReportStep::Failed { text } => this.tell(text, cx),
            step => this.open_sheet(Sheet::Report(chat, about, Some(step)), window, cx),
        });
    }

    /// Telegram works on the text for a few seconds and puts it into the message.
    fn listen(&mut self, chat: i64, id: i64, left: u32, window: &mut Window, cx: &mut Context<Self>) {
        if left == 0 {
            return self.tell("Telegram could not make out the words.", cx);
        }
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.ask(json!({"@type": "getMessage", "chat_id": chat, "message_id": id}), window, cx, move |this, v, window, cx| {
                    let note = if v["content"]["voice_note"].is_object() { &v["content"]["voice_note"] } else { &v["content"]["video_note"] };
                    let r = &note["speech_recognition_result"];
                    match r["@type"].as_str() {
                        Some("speechRecognitionResultText") => this.open_sheet(Sheet::Words(r["text"].as_str().unwrap_or_default().into()), window, cx),
                        Some("speechRecognitionResultError") => this.tell("Telegram could not make out the words.", cx),
                        _ => this.listen(chat, id, left - 1, window, cx),
                    }
                });
            });
        })
        .detach();
    }

    fn chat_menu(&self, id: i64, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(e) = self.engine.clone() else { return vec![] };
        let Some(c) = e.chat(id) else { return vec![] };
        let group = matches!(c.kind, ChatKind::Group | ChatKind::Channel);
        let tell = |what: fn(&Engine, &ChatRow)| {
            let c = c.clone();
            move |this: &mut Self, _: &mut Window, _: &mut Context<Self>| {
                if let Some(e) = &this.engine {
                    what(e, &c);
                }
                this.fresh();
            }
        };
        let to = |s: Sheet, cx: &mut Context<Self>| -> Click { Box::new(cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| this.open_sheet(s.clone(), window, cx))) };
        let mut rows = Vec::new();
        if c.unsaved {
            rows.push(self.line("save", "user", "Save to contacts", false).on_click(to(Sheet::Save(id), cx)).into_any_element());
        }
        if c.spam {
            rows.push(self.deed("not-spam", "shield-check", "Not spam", false, cx, tell(|e, c| e.set_spam(c.id, false))));
        } else if c.unsaved && self.on("spam-tags") {
            rows.push(self.deed("is-spam", "warning-circle-bold", "Mark as spam", false, cx, tell(|e, c| e.set_spam(c.id, true))));
        }
        if self.open != Some(id) && !c.locked {
            rows.push(self.line("peek", "eye", "Peek without opening", false).on_click(to(Sheet::Peek(id), cx)).into_any_element());
        }
        rows.push(self.deed("pin", if c.pinned { "push-pin-slash" } else { "push-pin" }, if c.pinned { "Unpin" } else { "Pin" }, false, cx, tell(|e, c| e.pin_chat(c.id, !c.pinned))));
        let tags = if c.tags.is_empty() { "Add tags".into() } else { format!("Tags: {}", c.tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ")) };
        rows.push(self.line("tags", "tag", tags, false).on_click(to(Sheet::Tags(id), cx)).into_any_element());
        rows.push(self.deed("mute", if c.muted { "bell" } else { "bell-slash" }, if c.muted { "Unmute" } else { "Mute" }, false, cx, tell(|e, c| e.mute_chat(c.id, if c.muted { 0 } else { 2_000_000_000 }))));
        if self.on("catch-up") {
            let text = if e.catches(id) { "Leave out of the catch-up message" } else { "Include in the catch-up message" };
            rows.push(self.deed("caught", "lightning", text, false, cx, tell(|e, c| e.set_catches(c.id, !e.catches(c.id)))));
        }
        if c.unread == 0 {
            rows.push(self.deed("unread", "envelope-simple-open", "Mark as unread", false, cx, tell(|e, c| e.mark_unread(c.id, true))));
        }
        rows.push(self.deed("archive", "archive", if c.archived { "Take out of the archive" } else { "Archive" }, false, cx, {
            let on = !c.archived;
            move |this, _, cx| this.archive(id, on, cx)
        }));
        let locked = c.locked;
        rows.push(self.deed("lock-chat", if locked { "lock-open" } else { "lock" }, if locked { "Unlock this chat" } else { "Lock this chat" }, false, cx, move |this, window, cx| this.lock_one(id, !locked, window, cx)));
        rows.push(self.line("leave", "trash", if group { "Leave" } else { "Delete" }, true).on_click(to(Sheet::Leave(id), cx)).into_any_element());
        rows
    }

    pub fn tag_row(&self, t: &Tag, on: bool, detail: Option<String>) -> Tap {
        self.line(("tag", t.id as u64), "", t.name.clone(), false)
            .map(|d| d.child(div().absolute().left(px(12.)).size(px(14.)).rounded_full().bg(tag_ink(&self.p, t.color))).relative().pl(px(40.)))
            .children(detail.map(|t| div().text_size(self.t(14.)).text_color(self.p.muted).child(t)))
            .when(on, |d| d.child(icon("check-circle-fill", self.p.accent, 22.)))
    }

    /// Tags to begin with, for one chat or, without one, for the tags page.
    pub fn ideas(&self, chat: Option<i64>, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        div()
            .flex()
            .flex_wrap()
            .gap(px(7.))
            .p(px(6.))
            .children(IDEAS.iter().enumerate().filter(|(_, n)| !self.tags.iter().any(|t| t.name.eq_ignore_ascii_case(n))).take(4).map(|(i, name)| {
                self.tap(("idea", i), format!("New tag {name}"))
                    .px(px(12.))
                    .py(px(7.))
                    .rounded_full()
                    .bg(alpha(p.accent, 0.14))
                    .hover(|s| s.bg(alpha(p.accent, 0.26)))
                    .text_color(p.accent)
                    .text_size(self.t(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(icon("plus", p.accent, 14.))
                    .child(*name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let Some(e) = this.engine.clone() else { return };
                        let tag = e.save_tag(0, IDEAS[i].into(), i as u8);
                        this.fresh();
                        match chat {
                            Some(id) => e.tag_chats(vec![id], tag, true),
                            None => this.open_sheet(Sheet::TagEdit(tag), window, cx),
                        }
                        cx.notify();
                    }))
            }))
            .into_any_element()
    }

    fn account_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let mut rows = vec![self.title("Accounts")];
        let line = |id: ElementId, name: String, here: bool| {
            self.tap(id, name).flex().items_center().gap(px(13.)).p(px(10.)).rounded(px(20.)).when(here, |d| d.bg(alpha(p.accent, 0.13))).hover(|s| s.bg(alpha(p.accent, 0.18)))
        };
        let words = |name: String, detail: &'static str| {
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().text_size(self.t(16.)).font_weight(FontWeight::SEMIBOLD).child(name))
                .child(div().text_size(self.t(14.)).text_color(p.muted).child(detail))
        };
        for (i, (slot, me, name, photo, unread)) in self.every_account().into_iter().enumerate() {
            let here = slot == self.choices.now;
            let detail = if here { "Open now" } else if unread > 0 { "New messages" } else { "All read" };
            rows.push(arrive(
                self.motion,
                ("account-in", i),
                i as f32 * 0.05,
                line(("account", slot as u64).into(), name.clone(), here)
                    .relative()
                    .child(face(&p, me, &name, photo.as_deref(), 48., false))
                    .child(words(name, detail))
                    .map(|d| if here { d.child(icon("check-circle-fill", p.accent, 24.)) } else if unread > 0 { d.child(self.count(unread, false)) } else { d })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.close_sheet(cx);
                        this.switch_to(slot, window, cx);
                    })),
            ));
        }
        rows.push(match self.free_slot().filter(|_| !self.choices.demo) {
            Some(slot) => line("add-account".into(), "Add account".into(), false)
                .child(div().size(px(48.)).flex_none().rounded_full().bg(alpha(p.accent, 0.15)).flex().items_center().justify_center().child(icon("plus", p.accent, 23.)))
                .child(words("Add account".into(), "All of them stay connected"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_sheet(cx);
                    this.switch_to(slot, window, cx);
                }))
                .into_any_element(),
            None if self.choices.demo => self.small("Leave the sample chats first to add your own accounts."),
            None => self.small("Three accounts is the most Telegram gives an app without Premium."),
        });
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::{moment, timer_name};
    use core::prelude::v1::test;

    #[test]
    fn names_times() {
        assert_eq!([0, 5, 86_400, 2_678_400, 172_800, 7200, 7].map(timer_name), ["Off", "5 seconds", "1 day", "1 month", "2 days", "2 hours", "7 seconds"]);
    }

    #[test]
    fn only_times_to_come() {
        let now = chrono::Local::now();
        let later = now + chrono::Duration::hours(2);
        assert_eq!(moment(&later.format(" %Y-%m-%d %H:%M ").to_string(), now.timestamp()), Some(later.timestamp() / 60 * 60));
        assert_eq!(moment(&(now - chrono::Duration::hours(2)).format("%Y-%m-%d %H:%M").to_string(), now.timestamp()), None);
        assert_eq!(moment("tomorrow", now.timestamp()), None);
    }
}
