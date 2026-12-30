//! Carries out what assistants ask for. The window tells it what the user decided, TDLib what happened.

mod asking;
mod incoming;
mod sending;
mod tooling;

use crate::away::Log;
use crate::config::{Config, Found, Kind, Peer, Ref, bare_user};
use crate::text::field;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, mpsc};
use std::time::Duration;
use telelink_core::{Answer, Engine};

pub use incoming::RingView;
pub use sending::WaitView;

/// The account assistants work with.
pub trait Telegram: Send + Sync {
    /// Runs one TDLib request and waits for its answer. Never called on the engine's own thread.
    fn ask(&self, request: Value) -> Value;
}

pub struct Real(pub Arc<Engine>);

struct Back(Mutex<Option<mpsc::Sender<String>>>);

impl Answer for Back {
    fn done(&self, json: String) {
        if let Some(to) = lock(&self.0).take() {
            let _ = to.send(json);
        }
    }
}

impl Telegram for Real {
    fn ask(&self, request: Value) -> Value {
        // A large file takes its time; everything else is quick or stuck.
        let long = request["@type"] == "downloadFile";
        let (to, from) = mpsc::channel();
        self.0.ask(request.to_string(), Arc::new(Back(Mutex::new(Some(to)))));
        match from.recv_timeout(Duration::from_secs(if long { 600 } else { 30 })) {
            Ok(v) => serde_json::from_str(&v).unwrap_or_default(),
            Err(_) => json!({"@type": "error", "message": "Telegram did not answer in time. Try again in a moment."}),
        }
    }
}

/// What the window should do. It may come from any thread.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Changed,
    /// Something new waits for the user's yes.
    Waiting,
    Ring,
    Tell(String),
    /// Start the user's assistant program with this text. It has to connect as this session.
    Start { session: String, text: String },
}

pub struct Setup {
    /// What `save` was given last, or nothing.
    pub saved: Option<Vec<u8>>,
    pub save: Box<dyn Fn(&[u8]) + Send + Sync>,
    pub note: Box<dyn Fn(Note) + Send + Sync>,
    pub home: PathBuf,
    /// The folder with the chat database, which never leaves this PC.
    pub own: PathBuf,
    pub downloads: PathBuf,
    /// The assistant runs in the app itself, next to the one on the user's computer.
    pub phone: bool,
    /// Milliseconds since 1970.
    pub clock: Box<dyn Fn() -> i64 + Send + Sync>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Watch {
    pub id: String,
    pub chat: i64,
    pub label: String,
    #[serde(default)]
    pub from: Option<i64>,
    #[serde(default)]
    pub topic: Option<i64>,
    #[serde(default)]
    pub note: String,
}

/// A moderator asked for quiet in one chat, or in all of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pause {
    pub chat: Option<i64>,
    pub label: String,
    pub at: i64,
    pub until: i64,
    pub by: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Saved {
    pub on: bool,
    pub account: u8,
    pub while_locked: bool,
    /// Never start a program for "/tgmcp".
    pub no_helper: bool,
    /// The user's own key for the assistant in the app, and the model it uses.
    pub key: String,
    pub model: String,
    /// The address of the user's own TeamClaude server, which then answers instead, and the key for it.
    pub server: String,
    pub server_key: String,
    /// The user chose that the other one answers, although there is a server too.
    pub server_rests: bool,
    /// Chats assistants never see.
    pub hidden: Vec<i64>,
    pub config: Config,
    pub log: Log,
    pub pauses: Vec<Pause>,
    pub desks: BTreeMap<String, Vec<Watch>>,
}

/// The topic of a group that is on the screen, so an answer goes there and not to the whole group.
pub fn topic_on_screen(e: &Engine, chat: i64) -> Result<Option<i64>, String> {
    match e.thread(chat) {
        Some(t) if t.comments => Err("Assistants can't answer in comments yet.".into()),
        t => Ok(t.map(|t| t.id)),
    }
}

/// What a session is told.
pub(crate) struct News {
    pub text: String,
    /// The same for a program that does the reading and sending itself. Never taken from the text, because names
    /// and messages in it could look like anything.
    pub job: Option<Job>,
}

/// A chat that waits for an answer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Job {
    pub chat: i64,
    pub topic: Option<i64>,
    /// What the user said, if they were the one who asked.
    pub wish: Option<String>,
}

#[derive(Default)]
pub(crate) struct Session {
    pub label: String,
    pub desk: Option<String>,
    /// Which connection speaks for it, or none.
    pub link: Option<u64>,
    pub left: i64,
    pub watches: Vec<Watch>,
    pub news: VecDeque<News>,
    pub lost: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Sent {
    pub chat: i64,
    pub message: i64,
    pub session: String,
    pub to: String,
    pub text: String,
    pub is_text: bool,
    pub at: i64,
}

/// A chat a session answers in for a while.
#[derive(Clone, Debug)]
pub(crate) struct Handed {
    pub session: String,
    pub until: i64,
    /// Only in this topic of the group.
    pub topic: Option<i64>,
}

#[derive(Default)]
pub(crate) struct Live {
    pub saved: Saved,
    pub sessions: BTreeMap<String, Session>,
    /// Sessions that take chats handed over with /reply, the latest last.
    pub takers: Vec<String>,
    pub handed: HashMap<i64, Handed>,
    /// Chats somebody may send one message to, because the user asked for it.
    pub asked: HashMap<i64, asking::Ask>,
    pub waits: Vec<sending::Wait>,
    pub recent: VecDeque<Sent>,
    /// Chats a message of ours is on its way to, and how many.
    pub sending: HashMap<i64, u32>,
    /// What became of messages, by chat and their number while they were on their way.
    pub outcomes: HashMap<(i64, i64), Result<i64, String>>,
    pub ours: HashSet<(i64, i64)>,
    /// When each message of the last minute went out.
    pub pace: VecDeque<i64>,
    pub rings: Vec<incoming::Ring>,
    pub rang: HashMap<String, i64>,
    pub held: HashMap<i64, incoming::Held>,
    /// When the user last wrote in a chat, was last seen reading, and last wrote anywhere.
    pub wrote: HashMap<i64, i64>,
    pub read_at: i64,
    pub wrote_at: i64,
    pub me: i64,
    pub count: u64,
}

pub struct Service {
    pub(crate) setup: Setup,
    telegram: Mutex<Option<Arc<dyn Telegram>>>,
    live: Mutex<Live>,
    bell: Condvar,
    locked: AtomicBool,
    helper: AtomicBool,
    updates: Mutex<mpsc::Sender<Value>>,
}

pub(crate) struct Reply {
    pub text: String,
    pub bad: bool,
}

pub(crate) type Said = Result<String, String>;

pub(crate) struct Target {
    pub peer: Peer,
    pub label: String,
    pub topic: Option<i64>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Telegram's own number for a message. TDLib keeps it shifted, to make room for messages still on their way.
pub(crate) fn short(id: i64) -> i64 {
    if id & 0xF_FFFF == 0 { id >> 20 } else { id }
}

pub(crate) fn long(id: i64) -> i64 {
    if id < 1 << 31 { id << 20 } else { id }
}

/// Telegram's service chat, which gets the login codes.
const SERVICE_CHAT: i64 = 777_000;

impl Service {
    pub fn new(setup: Setup) -> Arc<Self> {
        // Settings that cannot be read leave everything off.
        let saved: Saved = setup.saved.as_deref().and_then(|s| serde_json::from_slice(s).ok()).unwrap_or_default();
        let sessions = saved.desks.iter().map(|(d, w)| (desk_session(d), Session { label: format!("desk {d}"), desk: Some(d.clone()), watches: w.clone(), ..Default::default() }));
        let live = Live { sessions: sessions.collect(), saved, ..Default::default() };
        let (to, from) = mpsc::channel();
        let me = Arc::new(Self { setup, telegram: Mutex::default(), live: Mutex::new(live), bell: Condvar::new(), locked: AtomicBool::new(false), helper: AtomicBool::new(false), updates: Mutex::new(to) });
        let weak = Arc::downgrade(&me);
        std::thread::Builder::new()
            .name("telelink-assistants".into())
            .spawn(move || {
                loop {
                    let next = from.recv_timeout(Duration::from_secs(1));
                    let Some(me) = weak.upgrade() else { return };
                    match next {
                        Ok(v) => me.route(&v),
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(_) => return,
                    }
                    me.tick();
                }
            })
            .expect("the system can start a thread");
        me
    }

    /// The account to work with, when it is there.
    pub fn set_telegram(&self, t: Option<Arc<dyn Telegram>>) {
        *lock(&self.telegram) = t;
        lock(&self.live).me = 0;
    }

    pub fn account(&self) -> u8 {
        self.live().saved.account
    }

    /// The user's own key for the assistant in the app, and the model they chose.
    #[cfg(feature = "phone")]
    pub(crate) fn key(&self) -> (String, String) {
        let l = self.live();
        (l.saved.key.clone(), l.saved.model.clone())
    }

    /// Only phones have a use for one: programs on a computer bring their own.
    pub(crate) fn has_key(&self) -> bool {
        cfg!(feature = "phone") && !self.live().saved.key.is_empty()
    }

    pub(crate) fn model(&self) -> String {
        self.live().saved.model.clone()
    }

    /// Whether something else than the user's server could answer: their API key, or the program on this computer.
    pub(crate) fn has_other(&self, saved: &Saved) -> bool {
        if self.setup.phone { !saved.key.is_empty() } else { self.has_helper() && !saved.no_helper }
    }

    /// The user's own server and the key for it. Empty if there is none, or if the user chose that the other answers.
    pub(crate) fn server(&self) -> (String, String) {
        let l = self.live();
        if l.saved.server_rests && self.has_other(&l.saved) {
            return Default::default();
        }
        (l.saved.server.clone(), l.saved.server_key.clone())
    }

    pub(crate) fn guides(&self) -> Vec<String> {
        self.live().saved.config.guides.clone()
    }

    /// Whether an assistant answers in this chat by itself: it watches it, or the user handed it over.
    pub fn answers(&self, chat: i64) -> bool {
        let l = self.live();
        let there = |s: &Session| s.link.is_some();
        l.saved.on
            && (l.handed.get(&chat).is_some_and(|h| h.until > self.now() && l.sessions.get(&h.session).is_some_and(there))
                || l.sessions.values().any(|s| there(s) && s.watches.iter().any(|w| w.chat == chat)))
    }

    /// Whether an assistant is writing the one answer the user asked for.
    pub fn at_work(&self, chat: i64) -> bool {
        // Whoever took it and is still silent after a while has given up.
        self.live().asked.get(&chat).is_some_and(|a| a.until - self.now() > asking::HOLDS - 4 * 60_000)
    }

    /// Nobody answers in this chat by itself any more.
    pub fn let_go(&self, chat: i64) {
        let mut l = self.live();
        let who: Vec<String> = l.sessions.iter().filter(|(_, s)| s.watches.iter().any(|w| w.chat == chat)).map(|(id, _)| id.clone()).collect();
        for id in &who {
            if let Some(s) = l.sessions.get_mut(id) {
                s.watches.retain(|w| w.chat != chat);
            }
            self.tell_session(&mut l, id, format!("The user stopped you in chat {chat}. Do not answer there any more."));
        }
        if !who.is_empty() {
            self.keep(&mut l);
        }
        drop(l);
        self.hand(chat, None, "stop");
        self.note(Note::Changed);
    }

    pub fn is_on(&self) -> bool {
        self.live().saved.on
    }

    /// The app lock is closed: whoever sits at the PC now may not be the user.
    pub fn set_locked(&self, on: bool) {
        self.locked.store(on, Ordering::Relaxed);
    }

    /// One of TDLib's updates. Quick, because it runs on the engine's thread.
    pub fn update(&self, v: &Value) {
        let chat = |m: &Value| m["chat_id"].as_i64().unwrap_or(0);
        match v["@type"].as_str().unwrap_or_default() {
            "updateMessageSendSucceeded" => self.outcome(chat(&v["message"]), v, Ok(v["message"]["id"].as_i64().unwrap_or(0))),
            "updateMessageSendFailed" => {
                let why = v["error"]["message"].as_str().unwrap_or("unknown reason");
                return self.outcome(chat(&v["message"]), v, Err(format!("Telegram did not take the message: {why}")));
            }
            "updateNewMessage" | "updateChatReadInbox" => {}
            _ => return,
        }
        let _ = lock(&self.updates).send(v.clone());
    }

    fn outcome(&self, chat: i64, v: &Value, what: Result<i64, String>) {
        let mut l = self.live();
        // Only for messages of ours; nobody waits for the others.
        if l.sending.contains_key(&chat) {
            l.outcomes.insert((chat, v["old_message_id"].as_i64().unwrap_or(0)), what);
            self.bell.notify_all();
        }
    }

    pub(crate) fn live(&self) -> MutexGuard<'_, Live> {
        lock(&self.live)
    }

    pub(crate) fn now(&self) -> i64 {
        (self.setup.clock)()
    }

    fn note(&self, n: Note) {
        (self.setup.note)(n);
    }

    pub(crate) fn keep(&self, l: &mut Live) {
        l.saved.desks = l.sessions.values().filter_map(|s| Some((s.desk.clone()?, s.watches.clone()))).filter(|(_, w)| !w.is_empty()).collect();
        if let Ok(v) = serde_json::to_vec(&l.saved) {
            (self.setup.save)(&v);
        }
    }

    fn config(&self) -> Config {
        self.live().saved.config.clone()
    }

    fn td(&self, request: Value) -> Result<Value, String> {
        let Some(t) = lock(&self.telegram).clone() else {
            return Err("TeleLink is not logged in to Telegram. The user has to log in first.".into());
        };
        let v = t.ask(request);
        if v["@type"] == "error" {
            return Err(field(v["message"].as_str().unwrap_or("Telegram refused this.")));
        }
        Ok(v)
    }

    pub(crate) fn me(&self) -> i64 {
        let known = self.live().me;
        if known != 0 {
            return known;
        }
        let id = self.td(json!({"@type": "getMe"})).map_or(0, |v| v["id"].as_i64().unwrap_or(0));
        self.live().me = id;
        id
    }

    fn peer(&self, id: i64) -> Result<Peer, String> {
        let chat = match self.td(json!({"@type": "getChat", "chat_id": id})) {
            // Somebody there is no chat with yet.
            Err(_) if id > 0 => self.td(json!({"@type": "createPrivateChat", "user_id": id, "force": false}))?,
            other => other?,
        };
        self.peer_of(&chat)
    }

    fn peer_of(&self, chat: &Value) -> Result<Peer, String> {
        let id = chat["id"].as_i64().ok_or("Telegram does not know this chat.")?;
        let mut p = Peer { id, name: chat["title"].as_str().unwrap_or_default().into(), ..Default::default() };
        let user = |v: &Value| v["usernames"]["editable_username"].as_str().or_else(|| v["usernames"]["active_usernames"][0].as_str()).filter(|u| !u.is_empty()).map(String::from);
        match chat["type"]["@type"].as_str().unwrap_or_default() {
            kind @ ("chatTypePrivate" | "chatTypeSecret") => {
                p.secret = kind == "chatTypeSecret";
                let u = self.td(json!({"@type": "getUser", "user_id": chat["type"]["user_id"]}))?;
                p.username = user(&u);
                p.support = u["is_support"] == true;
                p.kind = if u["type"]["@type"] == "userTypeBot" { Kind::Bot } else { Kind::User };
                p.me = !p.secret && id == self.me();
                if p.me {
                    p.name = "Saved Messages".into();
                }
            }
            "chatTypeSupergroup" => {
                p.supergroup = chat["type"]["supergroup_id"].as_i64().unwrap_or(0);
                let g = self.td(json!({"@type": "getSupergroup", "supergroup_id": p.supergroup}))?;
                p.username = user(&g);
                p.forum = g["is_forum"] == true;
                p.kind = if chat["type"]["is_channel"] == true { Kind::Channel } else { Kind::Group };
            }
            _ => p.kind = Kind::Group,
        }
        Ok(p)
    }

    /// Encrypted chats, login codes and what the user hid are none of an assistant's business.
    fn hidden(&self, p: &Peer) -> bool {
        p.secret || p.id == SERVICE_CHAT || self.live().saved.hidden.contains(&p.id)
    }

    fn target(&self, r: &Ref) -> Result<Target, String> {
        let c = self.config();
        let mut topic = None;
        let peer = match c.find(r) {
            Found::Me => self.peer(self.me())?,
            Found::Id(id) => self.peer(id)?,
            Found::Username(u) => {
                let chat = self.td(json!({"@type": "searchPublicChat", "username": u})).map_err(|_| format!("Nobody has the username @{}.", field(&u)))?;
                self.peer_of(&chat)?
            }
            Found::Saved(name, e) => {
                let p = self.peer(e.id)?;
                // A username can change hands. The saved number cannot, but then the name may mean somebody else now.
                if let (Some(was), now) = (&e.username, &p.username)
                    && now.as_deref().map(bare_user) != Some(bare_user(was))
                {
                    let now = now.as_deref().map_or("no username".into(), |n| format!("@{}", field(n)));
                    return Err(format!("\"{}\" was saved for @{}, but that chat has {now} now. Ask the user whether it is still the right one, then save it again.", field(name), field(was)));
                }
                topic = e.topic_id;
                p
            }
            Found::Unknown(near) => {
                let q = match r {
                    Ref::Name(n) => field(n),
                    Ref::Id(n) => n.to_string(),
                };
                let more = if near.is_empty() { "Find the chat with telegram_search_chats, or ask the user.".into() } else { format!("Did the user mean one of these? {}", near.join(", ")) };
                return Err(format!("No chat is saved as \"{q}\". {more}"));
            }
        };
        if self.hidden(&peer) {
            return Err("The user does not let assistants see this chat.".into());
        }
        let label = c.name_of(peer.id).map_or_else(|| field(&peer.name), |n| format!("{} [{}]", field(&peer.name), field(n)));
        Ok(Target { peer, label, topic })
    }

    fn new_id(l: &mut Live, kind: &str) -> String {
        l.count += 1;
        let mut raw = [0; 4];
        let _ = getrandom::fill(&mut raw);
        format!("{kind}{}{:06x}", l.count, u32::from_le_bytes(raw) & 0xFF_FFFF)
    }

    // Sessions

    /// A connection begins to speak for a session. A desk belongs to whoever came last.
    pub(crate) fn join(&self, session: &str, label: &str, desk: Option<&str>) -> Result<u64, String> {
        let mut l = self.live();
        if !l.saved.on {
            return Err(OFF.into());
        }
        if let Some(d) = desk
            && !l.saved.config.desks.contains_key(d)
        {
            return Err(format!("There is no desk called \"{}\" in TeleLink's settings.", field(d)));
        }
        if l.sessions.len() >= 64 && !l.sessions.contains_key(session) {
            return Err("Too many assistants are connected.".into());
        }
        l.count += 1;
        let link = l.count;
        let s = l.sessions.entry(session.into()).or_default();
        s.label = field(label);
        s.desk = desk.map(Into::into);
        s.link = Some(link);
        drop(l);
        self.note(Note::Changed);
        Ok(link)
    }

    pub(crate) fn leave(&self, session: &str, link: u64) {
        let now = self.now();
        if let Some(s) = self.live().sessions.get_mut(session).filter(|s| s.link == Some(link)) {
            (s.link, s.left) = (None, now);
        }
        self.bell.notify_all();
        self.note(Note::Changed);
    }

    pub(crate) fn speaks(&self, session: &str, link: u64) -> bool {
        self.live().sessions.get(session).is_some_and(|s| s.link == Some(link))
    }

    fn tell_session(&self, l: &mut Live, session: &str, text: String) {
        self.tell_job(l, session, text, None);
    }

    fn tell_job(&self, l: &mut Live, session: &str, text: String, job: Option<Job>) {
        if let Some(s) = l.sessions.get_mut(session) {
            s.news.push_back(News { text, job });
            if s.news.len() > 300 {
                s.news.pop_front();
                s.lost += 1;
            }
            self.bell.notify_all();
        }
    }

    /// Takes a session's news, waiting for the first of them if there are none.
    pub(crate) fn news(&self, session: &str, wait: Duration, most: usize) -> (Vec<News>, usize) {
        let link = self.live().sessions.get(session).and_then(|s| s.link);
        self.news_for(session, link, wait, most)
    }

    /// The same for one connection. When another one speaks for the session meanwhile, the news are for that one.
    pub(crate) fn news_for(&self, session: &str, link: Option<u64>, wait: Duration, most: usize) -> (Vec<News>, usize) {
        let l = self.live();
        let nothing = |l: &mut Live| l.sessions.get(session).is_some_and(|s| s.news.is_empty() && s.link.is_some() && s.link == link);
        let (mut l, _) = self.bell.wait_timeout_while(l, wait, nothing).unwrap_or_else(|e| e.into_inner());
        let Some(s) = l.sessions.get_mut(session).filter(|s| s.link == link) else { return (vec![], 0) };
        let n = s.news.len().min(most);
        (s.news.drain(..n).collect(), std::mem::take(&mut s.lost))
    }

    pub(crate) fn instructions(&self) -> String {
        let c = self.config();
        let mut out = crate::tools::INSTRUCTIONS.to_owned();
        if !c.guides.is_empty() {
            out += "\n\nThe user's own guides:";
            c.guides.iter().for_each(|g| out += &format!("\n- {g}"));
        }
        out
    }

    /// Called about once a second.
    pub(crate) fn tick(&self) {
        let now = self.now();
        self.tick_waits(now);
        self.tick_rings(now);
        self.tick_held(now);
        let mut l = self.live();
        l.sessions.retain(|_, s| s.link.is_some() || s.desk.is_some() || now - s.left < 10 * 60_000);
        l.handed.retain(|_, h| h.until > now);
        l.asked.retain(|_, a| a.until > now);
        let before = l.saved.pauses.len();
        l.saved.pauses.retain(|p| p.until > now);
        if l.saved.pauses.len() != before {
            self.keep(&mut l);
            drop(l);
            self.note(Note::Changed);
        }
    }
}

pub(crate) const OFF: &str = "The user has not switched on AI assistants in TeleLink (Settings, AI assistants).";

pub(crate) fn desk_session(name: &str) -> String {
    format!("desk:{name}")
}
