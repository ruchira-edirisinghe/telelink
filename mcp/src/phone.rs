//! What the phone app sees of the assistant: one object that holds the rules, the questions that wait for the
//! user, and the assistant in the app.

use crate::inside::Inside;
use crate::pages::{Act, Around};
use crate::sample::Sample;
use crate::service::{Note, Real, Service, Setup, Telegram, WaitView, topic_on_screen};
use crate::wire::Wire;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use telelink_core::{Engine, Outgoing, Page, SendOptions};

const RULES: &str = "assistants.bin";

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

/// What became of the assistants from a settings file.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Brought {
    pub good: bool,
    pub said: String,
}

#[derive(uniffi::Object)]
pub struct Helper {
    service: Arc<Service>,
    inside: Arc<Inside>,
    news: Arc<dyn HelperNews>,
    engine: Mutex<Option<Arc<Engine>>>,
    demo: bool,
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
        let to = news.clone();
        let inside = Inside::new(service.clone(), wire, "Claude on this phone", demo, move |said| {
            to.came(said.map_or(HelperNote::Changed, |text| HelperNote::Tell { text }));
        });
        Arc::new(Self { service, inside, news, engine: Mutex::default(), demo })
    }

    pub fn account(&self) -> u8 {
        self.service.account()
    }

    pub fn is_on(&self) -> bool {
        self.service.is_on()
    }

    /// Whether it could answer now: switched on, with a key or a server.
    pub fn is_ready(&self) -> bool {
        self.inside.is_ready()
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
        self.inside.wake();
    }

    pub fn page(&self, id: String, accounts: Vec<Account>) -> Page {
        self.around(accounts, |a| self.service.page(&id, a))
    }

    pub fn change(&self, id: String, values: Vec<String>, accounts: Vec<Account>) -> Changed {
        let done = self.around(accounts, |a| self.service.change(&id, &values, a));
        self.inside.wake();
        match done {
            Ok(Act::Switched) => Changed::Again,
            Ok(Act::Back) => Changed::Back,
            Ok(Act::Decide(id)) => Changed::Decide { id },
            Ok(_) => Changed::Done,
            Err(why) => Changed::Wrong { why },
        }
    }

    /// How it is connected and its rules, for another device. It holds keys, so it only leaves this one locked.
    pub fn pack(&self) -> String {
        self.service.pack()
    }

    /// Takes that over. It is off then.
    pub fn unpack(&self, text: String) -> Brought {
        let done = self.service.unpack(&text);
        self.inside.wake();
        Brought { good: done.is_ok(), said: done.unwrap_or_else(|e| e) }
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
        self.inside.wake();
        match self.topic(chat) {
            Ok(topic) => self.service.wish(chat, topic, &words),
            Err(text) => self.news.came(HelperNote::Tell { text }),
        }
    }

    /// From now on it answers in this chat by itself, for two hours at most.
    pub fn keep_answering(&self, chat: i64, words: String) {
        self.inside.wake();
        let topic = match self.topic(chat) {
            Ok(t) => t,
            Err(text) => return self.news.came(HelperNote::Tell { text }),
        };
        let s = self.service.clone();
        // It asks Telegram about the chat first.
        std::thread::spawn(move || s.hand(chat, topic, &words));
    }

    pub fn stop_answering(&self, chat: i64) {
        let s = self.service.clone();
        std::thread::spawn(move || s.let_go(chat));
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
        self.meets(None);
        self.inside.end();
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
}
