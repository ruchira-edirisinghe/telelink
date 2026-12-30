//! The assistant that lives in the app itself: a thread that waits for wishes and handed over chats, and lets
//! Claude answer them. On the phone with the user's key or server, on a computer with their server.

#[cfg(feature = "phone")]
use crate::mind;
use crate::own;
use crate::service::{Job, News, Service};
use crate::wire::Wire;
use serde_json::json;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

/// People often write several short messages in a row. They get one answer.
const GATHER: Duration = Duration::from_millis(2500);
/// Every turn costs the user money, and two machines could talk to each other for ever.
const AN_HOUR: usize = 40;

pub struct Inside {
    service: Arc<Service>,
    wire: Arc<dyn Wire>,
    /// Something for the user to read, or only that something changed.
    tell: Box<dyn Fn(Option<String>) + Send + Sync>,
    label: &'static str,
    session: String,
    /// The sample chats of the phone, which ask nobody.
    demo: bool,
    ended: AtomicBool,
    /// The connection of the thread that works, if there is one.
    link: Mutex<Option<u64>>,
    turns: Mutex<VecDeque<Instant>>,
    me: Weak<Inside>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Inside {
    pub fn new(service: Arc<Service>, wire: Arc<dyn Wire>, label: &'static str, demo: bool, tell: impl Fn(Option<String>) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            service,
            wire,
            tell: Box::new(tell),
            label,
            session: crate::link::random(),
            demo,
            ended: AtomicBool::new(false),
            link: Mutex::default(),
            turns: Mutex::default(),
            me: me.clone(),
        })
    }

    /// Whether it could answer now: switched on, with a key or a server.
    pub fn is_ready(&self) -> bool {
        self.service.is_on() && (self.demo || self.service.has_key() || !self.service.server().0.is_empty())
    }

    /// Starts its thread, or lets it end. To be called whenever a setting has changed.
    pub fn wake(&self) {
        let mut link = lock(&self.link);
        let on = self.is_ready() && !self.ended.load(Ordering::Relaxed);
        match (*link, on) {
            (Some(l), false) => {
                self.service.leave(&self.session, l);
                *link = None;
            }
            (None, true) => {
                let Ok(l) = self.service.join(&self.session, self.label, None) else { return };
                *link = Some(l);
                self.service.stand_by(&self.session);
                let me = self.me.clone();
                let _ = std::thread::Builder::new().name("telelink-helper".into()).spawn(move || listen(&me, l));
            }
            _ => {}
        }
    }

    /// The app is done with it.
    pub fn end(&self) {
        self.ended.store(true, Ordering::Relaxed);
        self.wake();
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
        let jobs: Vec<Job> = all.iter().filter_map(|n| n.job.clone()).collect();
        if !self.may() {
            return (self.tell)(Some(format!("Your assistant answered {AN_HOUR} times in an hour, so it takes a break.")));
        }
        let served = !self.service.server().0.is_empty();
        let said = if self.demo { self.pretend(&jobs) } else { self.think(all, &jobs) };
        // The user asked for one message and none went out, or something broke.
        let empty = self.service.wishes_over(&self.session, &jobs.iter().map(|j| j.chat).collect::<Vec<_>>());
        let short = |said: &str| said.trim().chars().take(300).collect::<String>();
        (self.tell)(match said {
            Err(why) => Some(format!("Your assistant sent nothing. {why}")),
            Ok(said) if empty && short(&said).is_empty() => Some("Your assistant sent nothing.".into()),
            // It keeps answering in a chat, and this time it did not. The user waits for the other side otherwise.
            Ok(said) if empty || served && !said.is_empty() => Some(format!("Your assistant sent nothing: {}", short(&said))),
            Ok(_) => None,
        });
    }

    fn think(&self, all: &[News], jobs: &[Job]) -> Result<String, String> {
        let now = chrono::Local::now().format("%A, %-d %B %Y, %H:%M").to_string();
        #[cfg(feature = "phone")]
        if self.service.server().0.is_empty() {
            let (key, model) = self.service.key();
            let news = all.iter().map(|n| n.text.as_str()).collect::<Vec<_>>().join("\n\n");
            return mind::work(&self.service, &self.session, &key, &model, self.wire.clone(), &format!("It is {now}.\n\n{news}"));
        }
        let _ = all;
        own::work(&self.service, &self.session, &*self.wire, &now, jobs)
    }

    /// The sample chats have no model. It says so, in the way a real answer comes.
    fn pretend(&self, jobs: &[Job]) -> Result<String, String> {
        std::thread::sleep(Duration::from_millis(900));
        if let Some(j) = jobs.first() {
            self.service.call(&self.session, "telegram_send_message", &json!({"to": j.chat, "text": "Your assistant would answer here."}));
        }
        Ok(String::new())
    }
}

/// Waits for news as long as it is connected. Nothing wakes the device in between.
fn listen(me: &Weak<Inside>, link: u64) {
    loop {
        let Some(h) = me.upgrade() else { return };
        let (mut all, _) = h.service.news_for(&h.session, Some(link), Duration::from_secs(600), 25);
        if !h.service.speaks(&h.session, link) {
            return;
        }
        if all.is_empty() {
            continue;
        }
        if all.iter().all(|n| n.text.starts_with("New message")) {
            std::thread::sleep(if h.demo { Duration::from_millis(300) } else { GATHER });
            all.extend(h.service.news_for(&h.session, Some(link), Duration::ZERO, 25).0);
        }
        // Only that it should stop: there is nothing to do.
        all.retain(|n| !n.text.starts_with("The user typed /reply stop") && !n.text.starts_with("The user stopped you"));
        if !all.is_empty() {
            h.turn(&all);
        }
    }
}
