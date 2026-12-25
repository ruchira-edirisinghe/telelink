//! AI assistants: the settings, the questions they lead to, and the alarms. What they may do is decided in
//! the crate `telelink-mcp`; this is the part the user sees.

use crate::sheet::Sheet;
use crate::sound::Ring;
use crate::store;
use crate::style::*;
use crate::window::TeleLink;
use futures::StreamExt;
use futures::channel::mpsc::{self, UnboundedSender};
use gpui_kit::*;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use telelink_core::*;
use telelink_mcp::{Act, Around, Host, Note, Real, Sample, Service, Setup, Telegram};

/// A click that was meant for what was there a moment ago does not count.
const TOO_SOON: Duration = Duration::from_millis(700);
const RINGS_FOR: u64 = 25_000;

pub struct Assist {
    to: UnboundedSender<Note>,
    service: Option<Arc<Service>>,
    host: Option<Host>,
    /// Questions the user closed without an answer. They stay on the page "Waiting for your yes".
    later: Vec<String>,
    shown: Instant,
    ring: Option<Ring>,
    rang: usize,
    locked: bool,
}

impl Assist {
    pub fn new(window: &mut Window, cx: &mut Context<TeleLink>) -> Self {
        let (to, mut from) = mpsc::unbounded::<Note>();
        cx.spawn_in(window, async move |this, cx| {
            while let Some(n) = from.next().await {
                if this.update_in(cx, |this, window, cx| this.assistant_says(n, window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self { to, service: None, host: None, later: vec![], shown: Instant::now(), ring: None, rang: 0, locked: false }
    }

    pub fn end(&mut self) {
        (self.host, self.ring) = (None, None);
        if let Some(s) = self.service.take() {
            s.set_telegram(None);
        }
    }
}

fn link_file() -> PathBuf {
    store::folder().join("link.json")
}

/// Whether a settings page or row belongs to the assistants.
pub fn is_ours(id: &str) -> bool {
    id == "ai" || id.starts_with("ai-")
}

/// Runs the small program between an assistant and the open app, if that is what was asked for.
pub fn go_between(words: &[String]) -> bool {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["mcp"] => telelink_mcp::proxy(link_file(), None),
        ["mcp", "--desk", d] => telelink_mcp::proxy(link_file(), Some(d.into())),
        ["mcp-events", session] => {
            if let Err(e) = telelink_mcp::events(&link_file(), session) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        _ => return false,
    }
    true
}

impl TeleLink {
    /// The accounts were opened: wake the service up and let assistants in, if the user wants that.
    pub fn assist_begins(&mut self) {
        let demo = self.choices.demo;
        let note = self.assist.to.clone();
        // Sample chats begin with fresh settings every time and leave nothing behind.
        let (saved, save): (_, Box<dyn Fn(&[u8]) + Send + Sync>) = if demo { (None, Box::new(|_| {})) } else { (store::rules(), Box::new(store::rule_keeper())) };
        let service = Service::new(Setup {
            saved,
            save,
            note: Box::new(move |n| drop(note.unbounded_send(n))),
            home: dirs::home_dir().unwrap_or_else(store::folder),
            own: store::folder(),
            downloads: dirs::download_dir().unwrap_or_else(store::folder).join("TeleLink"),
            clock: Box::new(|| chrono::Utc::now().timestamp_millis()),
        });
        service.set_locked(self.assist.locked);
        self.assist.service = Some(service);
        self.assist.later.clear();
        self.assist_switched();
    }

    fn assist_switched(&mut self) {
        let Some(s) = self.assist.service.clone() else { return };
        s.set_telegram(None);
        for (slot, e) in self.every_slot() {
            self.assist_meets(slot, &e);
        }
        if !s.is_on() {
            self.assist.host = None;
        } else if self.assist.host.is_none() {
            match Host::start(s, &link_file()) {
                Ok(h) => self.assist.host = Some(h),
                Err(e) => drop(self.assist.to.unbounded_send(Note::Tell(format!("Assistants cannot connect: {e}")))),
            }
        }
    }

    /// Connects the service with an account, if it is the one the user chose for assistants.
    pub fn assist_meets(&self, slot: u8, e: &Arc<Engine>) {
        let Some(s) = &self.assist.service else { return };
        if s.account() != slot {
            return e.watch_updates(None);
        }
        let t: Arc<dyn Telegram> = if self.choices.demo {
            let to: Weak<Engine> = Arc::downgrade(e);
            Arc::new(Sample::of(e, move |chat, text| {
                if let Some(e) = to.upgrade() {
                    e.send(chat, Outgoing::Text { text: text.into() }, SendOptions::default());
                }
            }))
        } else {
            Arc::new(Real(e.clone()))
        };
        s.set_telegram(Some(t));
        let to = Arc::downgrade(s);
        e.watch_updates(Some(Arc::new(move |v| {
            if let Some(s) = to.upgrade() {
                s.update(v);
            }
        })));
    }

    pub fn assist_locked(&mut self, on: bool) {
        if self.assist.locked != on {
            self.assist.locked = on;
            if let Some(s) = &self.assist.service {
                s.set_locked(on);
            }
            if !on {
                self.next_wish();
            }
        }
    }

    fn assistant_says(&mut self, n: Note, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.assist.service.clone() else { return };
        let away = !window.is_window_active();
        // Behind the lock nobody learns who it is about.
        let covered = self.locked();
        match n {
            Note::Changed => {
                let gone = match &self.sheet {
                    Some(Sheet::Wish(id)) => !s.waiting().iter().any(|w| w.id == *id),
                    Some(Sheet::Alarm(id)) => !s.rings().iter().any(|r| r.id == *id),
                    _ => false,
                };
                if gone {
                    self.close_sheet(cx);
                }
                if s.rings().is_empty() {
                    self.assist.ring = None;
                }
            }
            Note::Waiting => {
                if away && let Some(w) = s.waiting().last() {
                    let to = if covered { "An assistant waits for your yes".into() } else { format!("{} To {}.", w.title, w.to) };
                    crate::alert::show("TeleLink".into(), format!("{to} Open TeleLink to decide."), false);
                }
            }
            Note::Ring => {
                if let Some(r) = s.rings().last() {
                    let (by, why) = if covered { ("Urgent".into(), "Open TeleLink to see it".into()) } else { (format!("Urgent: {}", r.by), r.reason.clone()) };
                    crate::alert::show(by, why, true);
                }
                self.assist.ring = Ring::start(false);
                self.assist.rang += 1;
                let mine = self.assist.rang;
                self.later(RINGS_FOR, cx, move |this, _| {
                    if this.assist.rang == mine {
                        this.assist.ring = None;
                    }
                });
            }
            Note::Tell(text) => {
                if away && !covered {
                    crate::alert::show("TeleLink".into(), text.clone(), false);
                }
                self.tell(text, cx);
            }
        }
        self.next_wish();
        cx.notify();
    }

    /// Closing a question is no answer. It is not asked again by itself.
    pub fn put_off(&mut self) {
        if let Some(Sheet::Wish(id)) = &self.sheet {
            self.assist.later.push(id.clone());
        }
    }

    /// Shows the next alarm or question, unless the user is busy with something else.
    pub fn next_wish(&mut self) {
        let Some(s) = &self.assist.service else { return };
        let free = self.sheet.is_none();
        let next = match s.rings().into_iter().next() {
            Some(r) if free || matches!(self.sheet, Some(Sheet::Wish(_))) => Some(Sheet::Alarm(r.id)),
            _ if !free => None,
            _ => s.waiting().into_iter().find(|w| !self.assist.later.contains(&w.id)).map(|w| Sheet::Wish(w.id)),
        };
        if let Some(n) = next {
            (self.sheet, self.at) = (Some(n), None);
            self.fields.clear();
            self.assist.shown = Instant::now();
        }
    }

    // Settings

    pub fn page_of(&self, e: &Engine, id: &str) -> Page {
        if let Some(s) = self.assist.service.as_ref().filter(|_| is_ours(id)) {
            return self.around(e, |a| s.page(id, a));
        }
        let mut page = e.settings_page(id.into());
        // It needs a program on this PC to connect to, so the phone does not have it.
        if id == "root"
            && let Some(rows) = page.sections.iter_mut().map(|s| &mut s.rows).find(|r| r.iter().any(|r| r.id == "devices"))
        {
            let detail = if self.assist.service.as_ref().is_some_and(|s| s.is_on()) { "On. Your rules decide what they may do" } else { "Let them read and write for you, by your rules" };
            rows.push(Row { id: "ai".into(), title: "AI assistants".into(), detail: detail.into(), icon: "sparkle".into(), tint: 4, kind: RowKind::Link { page: "ai".into() } });
        }
        page
    }

    fn around<T>(&self, e: &Engine, what: impl FnOnce(&Around) -> T) -> T {
        let accounts: Vec<(u8, String)> = self.every_account().into_iter().map(|a| (a.0, a.2)).collect();
        let program = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
        what(&Around { accounts: &accounts, names: &|id| e.chat(id).map(|c| c.title), program: &program })
    }

    /// Changes one row. False if something is wrong with it and the form should stay open.
    pub fn set_setting(&mut self, page: &str, id: &str, values: Vec<String>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        cx.notify();
        let Some(e) = self.engine.clone() else { return true };
        if !is_ours(id) {
            e.set_setting(page.into(), id.into(), values);
            return true;
        }
        let Some(s) = self.assist.service.clone() else { return true };
        match self.around(&e, |a| s.change(id, &values, a)) {
            Ok(Act::Nothing) => {}
            Ok(Act::Switched) => self.assist_switched(),
            Ok(Act::Copy(text)) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.tell("Copied. Paste it into your assistant's settings.", cx);
            }
            Ok(Act::Import) => self.bring_rules(window, cx),
            Ok(Act::Export(text)) => self.save_rules(text, window, cx),
            Ok(Act::Decide(id)) => {
                (self.sheet, self.at, self.assist.shown) = (Some(Sheet::Wish(id)), None, Instant::now());
            }
            Ok(Act::Back) => drop(self.pages.pop()),
            Err(why) => {
                self.tell(why, cx);
                return false;
            }
        }
        true
    }

    fn take_rules(&mut self, text: Result<String, String>, cx: &mut Context<Self>) {
        let Some(s) = &self.assist.service else { return };
        let said = text.and_then(|t| s.import(&t)).unwrap_or_else(|e| format!("Nothing was changed. {e}"));
        self.tell(said, cx);
    }

    /// From telegram-mcp's own place, or from wherever the user says.
    fn bring_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let home = std::env::var_os("TELEGRAM_MCP_HOME").map(PathBuf::from).or_else(|| Some(dirs::home_dir()?.join(".config").join("telegram-mcp")));
        if !self.choices.demo
            && let Some(f) = home.map(|h| h.join("config.json")).filter(|f| f.is_file())
        {
            return self.take_rules(std::fs::read_to_string(f).map_err(|e| e.to_string()), cx);
        }
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Use these settings".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(all))) = asked.await else { return };
            let Some(f) = all.into_iter().next() else { return };
            let small = f.metadata().is_ok_and(|m| m.len() < 4 << 20);
            let text = if small { std::fs::read_to_string(f).map_err(|e| e.to_string()) } else { Err("That file is too large for settings.".into()) };
            let _ = this.update(cx, |this, cx| this.take_rules(text, cx));
        })
        .detach();
    }

    fn save_rules(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let to = cx.prompt_for_new_path(&dirs::document_dir().unwrap_or_else(store::folder), Some("telelink-assistants.json"));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(to))) = to.await else { return };
            let done = std::fs::write(&to, text);
            let _ = this.update(cx, |this, cx| this.tell(done.map_or_else(|e| format!("It could not be saved: {e}"), |()| "Saved".into()), cx));
        })
        .detach();
    }

    // Questions

    fn answer_wish(&mut self, id: &str, yes: bool, always: bool, cx: &mut Context<Self>) {
        if self.assist.shown.elapsed() < TOO_SOON {
            return;
        }
        if let Some(s) = self.assist.service.clone() {
            s.decide(id, yes, always);
        }
        self.close_sheet(cx);
    }

    fn passage(&self, text: String) -> AnyElement {
        div().mx(px(6.)).my(px(4.)).px(px(14.)).py(px(10.)).rounded(px(16.)).bg(alpha(self.p.muted, 0.14)).children(text.split('\n').map(|l| div().min_h(self.t(20.)).child(l.to_owned()))).into_any_element()
    }

    pub fn wish_rows(&self, id: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(w) = self.assist.service.as_ref().and_then(|s| s.waiting().into_iter().find(|w| w.id == id)) else {
            return vec![self.title("This is already decided"), self.cancel(cx)];
        };
        let button = |key: &'static str, picture: &str, text: String, danger: bool, yes: bool, always: bool, cx: &mut Context<Self>| {
            let id = w.id.clone();
            self.line(key, picture, text, danger).on_click(cx.listener(move |this, _, _, cx| this.answer_wish(&id, yes, always, cx))).into_any_element()
        };
        let sends = w.title.starts_with("Send");
        let mut rows = vec![self.title(w.title.clone()), div().px(px(12.)).font_weight(FontWeight::SEMIBOLD).child(w.to.clone()).into_any_element(), self.small(w.detail.clone())];
        if let Some(b) = &w.before {
            rows.extend([self.small("Now"), self.passage(b.clone()), self.small("Then")]);
        }
        rows.push(self.passage(w.text.clone()));
        rows.push(self.small(format!("From {}. You are asked because {}.", w.from, w.why)));
        rows.push(button("wish-yes", "paper-plane-tilt", if sends { "Send" } else { "Yes, do it" }.into(), false, true, false, cx));
        if w.can_always {
            rows.push(button("wish-always", "checks-bold", "Send, and don't ask for this chat again".into(), false, true, true, cx));
        }
        rows.push(button("wish-no", "x", if sends { "Don't send" } else { "No" }.into(), true, false, false, cx));
        rows
    }

    pub fn alarm_rows(&self, id: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(r) = self.assist.service.as_ref().and_then(|s| s.rings().into_iter().find(|r| r.id == id)) else {
            return vec![self.title("This alarm is over"), self.cancel(cx)];
        };
        let seen = |key: &'static str, picture: &str, text: &str, again: Option<i64>, open: bool, cx: &mut Context<Self>| {
            let (id, chat) = (r.id.clone(), r.chat);
            self.line(key, picture, text.to_owned(), false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let Some(s) = this.assist.service.clone().filter(|_| this.assist.shown.elapsed() >= TOO_SOON) else { return };
                    this.assist.ring = None;
                    s.seen(&id, again);
                    this.close_sheet(cx);
                    if open {
                        this.open_chat(chat, window, cx);
                    }
                }))
                .into_any_element()
        };
        let mut rows = vec![self.title(format!("Urgent: {}", r.by))];
        if !r.chat_name.is_empty() {
            rows.push(self.small(r.chat_name.clone()));
        }
        rows.push(self.passage(r.reason.clone()));
        let here = self.assist.service.as_ref().is_some_and(|s| s.account() == self.choices.now);
        if r.chat != 0 && here {
            rows.push(seen("alarm-open", "chat-circle", "Open the chat", None, true, cx));
        }
        rows.push(seen("alarm-seen", "check-bold", "I saw it", None, false, cx));
        rows.push(seen("alarm-15", "timer", "Ring again in 15 minutes", Some(15), false, cx));
        rows.push(seen("alarm-60", "timer", "Ring again in an hour", Some(60), false, cx));
        rows
    }
}
