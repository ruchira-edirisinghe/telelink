//! What the phone app sees of the assistant: one object that holds the rules, the questions that wait for the
//! user, and the assistant's own thread.

use crate::{mind, own};
use crate::pages::{Act, Around};
use crate::sample::Sample;
use crate::service::{News, Note, Real, Service, Setup, Telegram, WaitView, topic_on_screen};
use serde_json::json;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};
use telelink_core::{Engine, Outgoing, Page, SendOptions};

const RULES: &str = "assistants.bin";
/// People often write several short messages in a row. They get one answer.
const GATHER: Duration = Duration::from_millis(2500);
/// Every turn costs the user money, and two machines could talk to each other for ever.
const AN_HOUR: usize = 40;

#[derive(Clone, Debug, uniffi::Record)]
pub struct WireReply {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

/// Sends a request with the phone's own network code. Nothing if no answer came.
#[uniffi::export(with_foreign)]
pub trait Wire: Send + Sync {
    fn post(&self, url: String, headers: HashMap<String, String>, body: Vec<u8>) -> Option<WireReply>;
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum HelperNote {
    Changed,
    /// Something new waits for the user's yes.
    Waiting,
    Tell { text: String },
}

#[uniffi::export(with_foreign)]
pub trait HelperNews: Send + Sync {
    fn came(&self, note: HelperNote);
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct Account {
    pub slot: u8,
    pub name: String,
}

/// What a changed setting led to.
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum Changed {
    Done,
    /// The account or the switch changed: connect again.
    Again,
    /// The page is about something that is gone.
    Back,
    Decide { id: String },
    Wrong { why: String },
}

#[derive(uniffi::Object)]
pub struct Helper {
    service: Arc<Service>,
    wire: Arc<dyn Wire>,
    news: Arc<dyn HelperNews>,
    engine: Mutex<Option<Arc<Engine>>>,
    session: String,
    demo: bool,
    ended: AtomicBool,
    /// The connection of the thread that works, if there is one.
    link: Mutex<Option<u64>>,
    turns: Mutex<VecDeque<Instant>>,
    me: Weak<Helper>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[uniffi::export]
impl Helper {
    /// `folder` and `key` are those of the chat database, `downloads` is where files may go. Samples begin fresh
    /// every time and leave nothing behind.
    #[uniffi::constructor]
    pub fn new(folder: String, key: String, downloads: String, demo: bool, wire: Arc<dyn Wire>, news: Arc<dyn HelperNews>) -> Arc<Self> {
        let saved = if demo || key.is_empty() { None } else { telelink_core::kept_locked(&folder, RULES, &key) };
        let own = PathBuf::from(&folder);
        let save: Box<dyn Fn(&[u8]) + Send + Sync> = if demo || key.is_empty() { Box::new(|_| {}) } else { Box::new(move |v| {
            let _ = telelink_core::keep_locked(&folder, RULES, &key, v);
        }) };
        let to = news.clone();
        let service = Service::new(Setup {
            saved,
            save,
            note: Box::new(move |n| {
                to.came(match n {
                    Note::Changed | Note::Ring => HelperNote::Changed,
                    Note::Waiting => HelperNote::Waiting,
                    Note::Tell(text) => HelperNote::Tell { text },
                    // Only the assistant in the app is ever asked.
                    Note::Start { .. } => return,
                })
            }),
            home: own.clone(),
            own,
            downloads: downloads.into(),
            phone: true,
            clock: Box::new(|| chrono::Utc::now().timestamp_millis()),
        });
        Arc::new_cyclic(|me| Self {
            service,
            wire,
            news,
            engine: Mutex::default(),
            session: crate::link::random(),
            demo,
            ended: AtomicBool::new(false),
            link: Mutex::default(),
            turns: Mutex::default(),
            me: me.clone(),
        })
    }

    pub fn account(&self) -> u8 {
        self.service.account()
    }

    pub fn is_on(&self) -> bool {
        self.service.is_on()
    }

    /// Whether it could answer now: switched on, with a key or a server.
    pub fn is_ready(&self) -> bool {
        self.service.is_on() && (self.demo || !self.service.key().0.is_empty() || !self.service.server().0.is_empty())
    }

    /// The user's own server, if there is one. Requests may go there and to Anthropic, nowhere else.
    pub fn server(&self) -> String {
        self.service.server().0
    }

    /// Connects it with the account it works for, or with none.
    pub fn meets(&self, engine: Option<Arc<Engine>>) {
        if let Some(old) = lock(&self.engine).take() {
            old.watch_updates(None);
        }
        let Some(e) = engine else { return self.service.set_telegram(None) };
        let t: Arc<dyn Telegram> = if self.demo {
            let to = Arc::downgrade(&e);
            Arc::new(Sample::of(&e, move |chat, text| {
                if let Some(e) = to.upgrade() {
                    e.send(chat, Outgoing::Text { text: text.into() }, SendOptions::default());
                }
            }))
        } else {
            Arc::new(Real(e.clone()))
        };
        self.service.set_telegram(Some(t));
        let to = Arc::downgrade(&self.service);
        e.watch_updates(Some(Arc::new(move |v| {
            if let Some(s) = to.upgrade() {
                s.update(v);
            }
        })));
        *lock(&self.engine) = Some(e);
        self.wake();
    }

    pub fn page(&self, id: String, accounts: Vec<Account>) -> Page {
        self.around(accounts, |a| self.service.page(&id, a))
    }

    pub fn change(&self, id: String, values: Vec<String>, accounts: Vec<Account>) -> Changed {
        let done = self.around(accounts, |a| self.service.change(&id, &values, a));
        self.wake();
        match done {
            Ok(Act::Switched) => Changed::Again,
            Ok(Act::Back) => Changed::Back,
            Ok(Act::Decide(id)) => Changed::Decide { id },
            Ok(_) => Changed::Done,
            Err(why) => Changed::Wrong { why },
        }
    }

    /// What waits for the user's yes.
    pub fn waiting(&self) -> Vec<WaitView> {
        self.service.waiting()
    }

    pub fn decide(&self, id: String, yes: bool, always: bool) {
        self.service.decide(&id, yes, always);
    }

    /// One answer in this chat, the way the user says.
    pub fn ask(&self, chat: i64, words: String) {
        self.wake();
        match self.topic(chat) {
            Ok(topic) => self.service.wish(chat, topic, &words),
            Err(text) => self.news.came(HelperNote::Tell { text }),
        }
    }

    /// From now on it answers in this chat by itself, for two hours at most.
    pub fn keep_answering(&self, chat: i64, words: String) {
        self.wake();
        let topic = match self.topic(chat) {
            Ok(t) => t,
            Err(text) => return self.news.came(HelperNote::Tell { text }),
        };
        let me = self.me.clone();
        // It asks Telegram about the chat first.
        std::thread::spawn(move || {
            if let Some(me) = me.upgrade() {
                me.service.hand(chat, topic, &words);
            }
        });
    }

    pub fn stop_answering(&self, chat: i64) {
        let me = self.me.clone();
        std::thread::spawn(move || {
            if let Some(me) = me.upgrade() {
                me.service.let_go(chat);
            }
        });
    }

    pub fn answers(&self, chat: i64) -> bool {
        self.service.answers(chat)
    }

    pub fn at_work(&self, chat: i64) -> bool {
        self.service.at_work(chat)
    }

    pub fn set_locked(&self, on: bool) {
        self.service.set_locked(on);
    }

    /// The app is done with it.
    pub fn end(&self) {
        self.ended.store(true, Ordering::Relaxed);
        self.meets(None);
        self.wake();
    }
}

impl Helper {
    fn around<T>(&self, accounts: Vec<Account>, what: impl FnOnce(&Around) -> T) -> T {
        let engine = lock(&self.engine).clone();
        let accounts: Vec<(u8, String)> = accounts.into_iter().map(|a| (a.slot, a.name)).collect();
        what(&Around { accounts: &accounts, names: &|id| engine.as_ref()?.chat(id).map(|c| c.title), program: "" })
    }

    fn topic(&self, chat: i64) -> Result<Option<i64>, String> {
        let engine = lock(&self.engine).clone();
        engine.map_or(Ok(None), |e| topic_on_screen(&e, chat))
    }

    /// Starts its thread, or lets it end.
    fn wake(&self) {
        let mut link = lock(&self.link);
        let on = self.is_ready() && !self.ended.load(Ordering::Relaxed);
        match (*link, on) {
            (Some(l), false) => {
                self.service.leave(&self.session, l);
                *link = None;
            }
            (None, true) => {
                let Ok(l) = self.service.join(&self.session, "Claude on this phone", None) else { return };
                *link = Some(l);
                self.service.call(&self.session, "telegram_answer_reply", &json!({}));
                let me = self.me.clone();
                let _ = std::thread::Builder::new().name("telelink-helper".into()).spawn(move || listen(&me, l));
            }
            _ => {}
        }
    }

    /// Whether another turn fits in this hour.
    fn may(&self) -> bool {
        let mut t = lock(&self.turns);
        while t.front().is_some_and(|x| x.elapsed() > Duration::from_secs(3600)) {
            t.pop_front();
        }
        if t.len() >= AN_HOUR {
            return false;
        }
        t.push_back(Instant::now());
        true
    }

    fn turn(&self, all: &[News]) {
        let news = &all.iter().map(|n| n.text.as_str()).collect::<Vec<_>>().join("\n\n");
        if !self.may() {
            return self.news.came(HelperNote::Tell { text: format!("Your assistant answered {AN_HOUR} times in an hour, so it takes a break.") });
        }
        let jobs: Vec<_> = all.iter().filter_map(|n| n.job.clone()).collect();
        let said = if self.demo { self.pretend(news) } else {
            let (key, model) = self.service.key();
            let now = chrono::Local::now().format("%A, %-d %B %Y, %H:%M").to_string();
            if self.service.server().0.is_empty() {
                mind::work(&self.service, &self.session, &key, &model, self.wire.clone(), &format!("It is {now}.\n\n{news}"))
            } else {
                own::work(&self.service, &self.session, &*self.wire, &now, &jobs)
            }
        };
        // The user asked for one message and none went out, or something broke.
        let empty = self.service.wishes_over(&self.session, &jobs.iter().map(|j| j.chat).collect::<Vec<_>>());
        let text = match said {
            Err(why) => format!("Your assistant sent nothing. {why}"),
            Ok(said) if empty => {
                let short: String = said.trim().chars().take(300).collect();
                if short.is_empty() { "Your assistant sent nothing.".into() } else { format!("Your assistant sent nothing: {short}") }
            }
            // It keeps answering in a chat, and this time it did not. The user waits for the other side otherwise.
            Ok(why) if !why.is_empty() && !self.service.server().0.is_empty() => format!("Your assistant sent nothing: {}", why.chars().take(300).collect::<String>()),
            Ok(_) => return self.news.came(HelperNote::Changed),
        };
        self.news.came(HelperNote::Tell { text });
    }

    /// The sample chats have no model. It says so, in the way a real answer comes.
    fn pretend(&self, news: &str) -> Result<String, String> {
        std::thread::sleep(Duration::from_millis(900));
        if let Some(chat) = news.split("(chat ").nth(1).or_else(|| news.split(", chat ").nth(1)).and_then(|t| t.split([')', ',']).next()?.parse::<i64>().ok()) {
            self.service.call(&self.session, "telegram_send_message", &json!({"to": chat, "text": "Your assistant would answer here."}));
        }
        Ok(String::new())
    }
}

/// Waits for news as long as it is connected. Nothing wakes the phone in between.
fn listen(me: &Weak<Helper>, link: u64) {
    loop {
        let Some(h) = me.upgrade() else { return };
        let (mut all, _) = h.service.news(&h.session, Duration::from_secs(600), 25);
        if !h.service.speaks(&h.session, link) {
            return;
        }
        if all.is_empty() {
            continue;
        }
        if all.iter().all(|n| n.text.starts_with("New message")) {
            std::thread::sleep(if h.demo { Duration::from_millis(300) } else { GATHER });
            all.extend(h.service.news(&h.session, Duration::ZERO, 25).0);
        }
        // Only that it should stop: there is nothing to do.
        all.retain(|n| !n.text.starts_with("The user typed /reply stop") && !n.text.starts_with("The user stopped you"));
        if !all.is_empty() {
            h.turn(&all);
        }
    }
}
