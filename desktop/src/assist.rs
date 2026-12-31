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
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use telelink_core::*;
use telelink_mcp::{Act, Around, Host, Inside, Note, Real, Sample, Service, Setup, Telegram};

/// A click that was meant for what was there a moment ago does not count.
const TOO_SOON: Duration = Duration::from_millis(700);
const RINGS_FOR: u64 = 25_000;
const HELPS_FOR: Duration = Duration::from_secs(240);
pub const WISH: &str = "/tgmcp";

pub struct Assist {
    to: UnboundedSender<Note>,
    service: Option<Arc<Service>>,
    host: Option<Host>,
    /// Answers through the user's own server, if there is one.
    inside: Option<Arc<Inside>>,
    /// What an assistant said behind the lock.
    untold: Option<String>,
    /// Questions the user closed without an answer. They stay on the page "Waiting for your yes".
    later: Vec<String>,
    shown: Instant,
    ring: Option<Ring>,
    rang: usize,
    locked: bool,
    /// Since when the message field glows.
    pub glows: std::cell::Cell<Option<Instant>>,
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
        Self { to, service: None, host: None, inside: None, untold: None, later: vec![], shown: Instant::now(), ring: None, rang: 0, locked: false, glows: Default::default() }
    }

    pub fn end(&mut self) {
        (self.host, self.ring, self.untold) = (None, None, None);
        if let Some(i) = self.inside.take() {
            i.end();
        }
        if let Some(s) = self.service.take() {
            s.set_telegram(None);
        }
    }
}

fn link_file() -> PathBuf {
    store::folder().join("link.json")
}

/// The words after "/tgmcp", or nothing if the text is an ordinary message.
pub fn wish_in(text: &str) -> Option<String> {
    let rest = text.trim_start().strip_prefix(WISH)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim().to_owned())
}

/// The assistant program on this computer that can be started for one wish. Only full paths are looked at, so
/// nothing in the current folder is ever run.
fn helper() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let own = dirs::home_dir().map(|h| h.join(".local").join("bin"));
    // Programs started from the Dock do not get the shell's path.
    let usual = ["/opt/homebrew/bin", "/usr/local/bin"].iter().filter(|_| !cfg!(windows)).map(PathBuf::from);
    own.into_iter().chain(std::env::split_paths(&path)).chain(usual).filter(|f| f.is_absolute()).find_map(|f| names.iter().map(|n| f.join(n)).find(|f| f.is_file()))
}

/// Starts it with nothing but TeleLink's own tools, in an empty folder, and waits for what it says at the end.
fn run_helper(program: &Path, session: &str, text: &str) -> Result<String, String> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    let place = store::folder().join("helper");
    std::fs::create_dir_all(&place).map_err(|e| e.to_string())?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let tools = place.join(format!("{session}.json"));
    let list = serde_json::json!({"mcpServers": {"telelink": {"command": me.to_string_lossy(), "args": ["mcp", "--session", session]}}});
    std::fs::write(&tools, list.to_string()).map_err(|e| e.to_string())?;
    let mut run = Command::new(program);
    run.args(["-p", "--output-format", "text", "--no-session-persistence", "--strict-mcp-config", "--mcp-config"])
        .arg(&tools)
        .args(["--tools", "", "--allowedTools", "mcp__telelink"])
        .current_dir(&place)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        // No black window.
        std::os::windows::process::CommandExt::creation_flags(&mut run, 0x0800_0000);
    }
    let done = (|| {
        let mut child = run.spawn().map_err(|e| format!("it could not be started ({e})"))?;
        if let Some(mut to) = child.stdin.take() {
            to.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        }
        let from = child.stdout.take();
        let said = std::thread::spawn(move || {
            let mut said = Vec::new();
            if let Some(from) = from {
                let _ = from.take(64 * 1024).read_to_end(&mut said);
            }
            String::from_utf8_lossy(&said).into_owned()
        });
        let until = Instant::now() + HELPS_FOR;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return said.join().map_err(|_| "it stopped".to_owned()),
                Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(150)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("it took too long.".into());
                }
            }
        }
    })();
    let _ = std::fs::remove_file(tools);
    done
}

/// Whether a settings page or row belongs to the assistants.
pub fn is_ours(id: &str) -> bool {
    id == "ai" || id.starts_with("ai-")
}

/// Runs the small program between an assistant and the open app, if that is what was asked for.
pub fn go_between(words: &[String]) -> bool {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["mcp"] => telelink_mcp::proxy(link_file(), None, None),
        ["mcp", "--desk", d] => telelink_mcp::proxy(link_file(), Some(d.into()), None),
        ["mcp", "--session", s] => telelink_mcp::proxy(link_file(), None, Some(s.into())),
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
            phone: false,
            clock: Box::new(|| chrono::Utc::now().timestamp_millis()),
        });
        service.set_locked(self.assist.locked);
        service.set_helper(helper().is_some());
        let note = self.assist.to.clone();
        self.assist.inside = Some(Inside::new(service.clone(), Arc::new(crate::wire::Curl), "Your own server", false, move |said| {
            drop(note.unbounded_send(said.map_or(Note::Changed, Note::Tell)));
        }));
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
        self.assist_wakes();
        if !s.is_on() {
            self.assist.host = None;
        } else if self.assist.host.is_none() {
            match Host::start(s, &link_file()) {
                Ok(h) => self.assist.host = Some(h),
                Err(e) => drop(self.assist.to.unbounded_send(Note::Tell(format!("Assistants cannot connect: {e}")))),
            }
        }
    }

    /// The assistant with the user's own server starts or rests, as the settings say.
    fn assist_wakes(&self) {
        if let Some(i) = &self.assist.inside {
            i.wake();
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

    pub fn assist_locked(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.assist.locked != on {
            self.assist.locked = on;
            if let Some(s) = &self.assist.service {
                s.set_locked(on);
            }
            if !on {
                if let Some(text) = self.assist.untold.take() {
                    self.tell(text, cx);
                }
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
            Note::Start { session, text } => self.start_helper(session, text, cx),
            // It may name a chat or say what is in it.
            Note::Tell(text) if covered => self.assist.untold = Some(text),
            Note::Tell(text) => {
                if away {
                    crate::alert::show("TeleLink".into(), text.clone(), false);
                }
                self.tell(text, cx);
            }
        }
        self.next_wish();
        cx.notify();
    }

    /// "/tgmcp" and what follows it in the message field.
    pub fn ask_assistant(&mut self, words: String, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(s), Some(chat)) = (self.assist.service.clone(), self.open) else { return };
        if !s.is_on() {
            self.tell("Switch on AI assistants first. Then an assistant can answer here for you.", cx);
            self.tab = crate::window::Tab::Settings;
            self.pages.clear();
            return self.go("ai".into());
        }
        if s.account() != self.choices.now {
            return self.tell("Your assistants work with your other account. You can change that in Settings, AI assistants.", cx);
        }
        let topic = match self.engine.as_ref().map_or(Ok(None), |e| telelink_mcp::topic_on_screen(e, chat)) {
            Ok(t) => t,
            Err(why) => return self.tell(why, cx),
        };
        s.wish(chat, topic, &words);
        self.draft.update(cx, |d, cx| d.set_value("", window, cx));
        cx.notify();
    }

    /// Whether the message field holds a wish for an assistant, and whether one can take it.
    pub fn wishing(&self, cx: &App) -> Option<bool> {
        wish_in(&self.draft.read(cx).value())?;
        Some(self.assist.service.as_ref().is_some_and(|s| s.is_on()))
    }

    /// Whether an assistant writes in this chat right now, and whether one answers here by itself.
    pub fn helped(&self, chat: i64) -> (bool, bool) {
        let s = self.assist.service.as_ref().filter(|s| s.account() == self.choices.now);
        s.map_or((false, false), |s| (s.at_work(chat), s.answers(chat)))
    }

    /// The user answers in this chat again.
    pub fn answer_myself(&mut self, chat: i64) {
        if let Some(s) = self.assist.service.clone() {
            // It tells the assistant, and Telegram may be slow.
            std::thread::spawn(move || s.let_go(chat));
        }
    }

    fn start_helper(&mut self, session: String, text: String, cx: &mut Context<Self>) {
        let (Some(program), Some(s)) = (helper(), self.assist.service.clone()) else { return };
        self.tell("Your assistant is on it. You can go on.", cx);
        let note = self.assist.to.clone();
        std::thread::spawn(move || {
            let said = run_helper(&program, &session, &text);
            // If its message went out, or waits for a yes, there is nothing to add.
            if s.wish_over(&session) {
                let said = said.unwrap_or_else(|e| e);
                let short: String = said.trim().chars().take(300).collect();
                let _ = note.unbounded_send(Note::Tell(if short.is_empty() { "Your assistant sent nothing.".into() } else { format!("Your assistant sent nothing: {short}") }));
            }
        });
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
            && let Some(rows) = page.sections.iter_mut().map(|s| &mut s.rows).find(|r| r.iter().any(|r| r.id == "data"))
        {
            let detail = if self.assist.service.as_ref().is_some_and(|s| s.is_on()) { "state:on" } else { "state:off" };
            rows.push(Row { id: "ai".into(), title: "AI assistants".into(), detail: detail.into(), icon: "sparkle".into(), tint: 8, kind: RowKind::Link { page: "ai".into() } });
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
        match id {
            "settings-save" => self.save_settings(e.settings_file(), window, cx),
            "settings-load" => self.load_settings(window, cx),
            "settings-save-ai" => {
                let part = self.assist.service.as_ref().map(|s| s.pack()).unwrap_or_default();
                let [password, again] = [0, 1].map(|i| values.get(i).cloned().unwrap_or_default());
                let done = e.settings_file_with(part, password, again);
                if !done.good {
                    self.tell(done.said, cx);
                    return false;
                }
                self.save_settings(done.said, window, cx);
            }
            "settings-open-ai" => return self.open_assistants(&e, values.first().cloned().unwrap_or_default(), cx),
            "settings-drop-ai" => e.forget_assistants(),
            _ => {}
        }
        if !is_ours(id) {
            e.set_setting(page.into(), id.into(), values);
            return true;
        }
        let Some(s) = self.assist.service.clone() else { return true };
        let done = self.around(&e, |a| s.change(id, &values, a));
        self.assist_wakes();
        match done {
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

    /// The assistants from a settings file. Says whether the password was right.
    fn open_assistants(&mut self, e: &Engine, password: String, cx: &mut Context<Self>) -> bool {
        let Some(s) = self.assist.service.clone() else { return true };
        let done = e.open_assistants(password).ok_or("This is not the password of that file.".to_owned()).and_then(|part| s.unpack(&part));
        let good = done.is_ok();
        if good {
            e.forget_assistants();
            self.assist_switched();
        }
        self.tell(done.unwrap_or_else(|why| why), cx);
        good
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

#[cfg(test)]
mod tests {
    use super::wish_in;
    use core::prelude::v1::test;

    #[test]
    fn tells_wishes_from_messages() {
        assert_eq!(wish_in("/tgmcp say I'm late ").as_deref(), Some("say I'm late"));
        assert_eq!(wish_in("/tgmcp").as_deref(), Some(""));
        assert!(wish_in("/tgmcpx hi").is_none() && wish_in("use /tgmcp").is_none() && wish_in("").is_none());
    }
}
