mod bots;
pub mod carry;
pub(crate) mod doing;
mod lively;
mod media;
mod more;
mod search;
mod setup;
mod stickers;

use crate::apikey::ApiKey;
use crate::demo;
use crate::look::{self, Theme};
use crate::model::*;
use crate::outgoing::{self, dressed, formatted};
use crate::parse::{self, int, kind, text};
use crate::spam;
use crate::settings::{self, Cache, Do, Page, Prefs};
use crate::supervisor::{Action, Network, Reconnect, Supervisor, slept};
use crate::tdjson::{TdJson, Transport};
use crate::updates::{self, Update, UpdateStep};
use crate::vault;
use crate::wallpaper::{self, Wallpaper};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::thread::ThreadId;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, uniffi::Record)]
pub struct Config {
    /// Sample chats, no account and no network.
    pub demo: bool,
    pub api_id: i32,
    pub api_hash: String,
    /// The folder for the encrypted chat database.
    pub data_dir: String,
    /// Which of the user's accounts this is, from 0. Looks and habits are shared between them; chats,
    /// tags and the wallpapers of single chats are not.
    pub account: u8,
    /// The database password, base64. It comes from the system's own key store.
    pub key: String,
    pub tdlib_path: String,
    pub device: String,
    pub system: String,
    pub version: String,
}

#[uniffi::export(with_foreign)]
pub trait Listener: Send + Sync {
    /// Runs on the engine's thread. Read a new snapshot; do not block here.
    fn changed(&self, change: Change);
}

/// Gets the answer to one `Engine::ask`, as TDLib's JSON. Errors have the type "error".
#[uniffi::export(with_foreign)]
pub trait Answer: Send + Sync {
    fn done(&self, json: String);
}

/// 144 colours as 0xRRGGBB, or none when there is no key yet.
#[uniffi::export(with_foreign)]
pub trait Pixels: Send + Sync {
    fn done(&self, colors: Vec<u32>);
}

#[uniffi::export(with_foreign)]
pub trait Found: Send + Sync {
    /// Everything found so far, not only what is new.
    fn found(&self, findings: Findings);
}

pub use setup::Setup;

type Then = Box<dyn FnOnce(&Inner, &Value) + Send>;

#[derive(uniffi::Object)]
pub struct Engine {
    inner: Arc<Inner>,
}

struct Td {
    client: i32,
    /// How often TDLib was started again. It numbers its files anew each time.
    run: i64,
    prefer_ipv6: bool,
    /// Set while the old client is closing, so its late updates are ignored.
    restarting: bool,
}

struct Inner {
    config: Config,
    listener: Arc<dyn Listener>,
    transport: Option<Box<dyn Transport>>,
    /// Can change until somebody is logged in.
    api: Mutex<ApiKey>,
    td: Mutex<Td>,
    state: Mutex<State>,
    supervisor: Mutex<Supervisor>,
    /// File id to the chat whose picture it is.
    photos: Mutex<HashMap<i64, i64>>,
    /// Pictures that notifications wait for: the file, the chat, the message, and who wrote it.
    due: Mutex<Vec<(i64, i64, i64, Value)>>,
    /// File id to the chat that shows it, or 0 for the sticker panel.
    shown_in: Mutex<HashMap<i64, i64>>,
    index: Mutex<search::Index>,
    /// The search the user sees now; answers to earlier ones are ignored.
    hunting: Mutex<Option<Arc<search::Hunt>>>,
    leaving: Mutex<doing::Leaving>,
    waiting: Mutex<HashMap<u64, Then>>,
    cache: Mutex<Cache>,
    prefs: Arc<Mutex<Prefs>>,
    front: AtomicBool,
    sample: Mutex<demo::Server>,
    network: Mutex<Network>,
    slow: AtomicBool,
    /// What the app looked like when it last asked.
    dark: AtomicBool,
    stop: AtomicBool,
    started: Instant,
    next_id: AtomicI64,
    /// Hears everything TDLib tells, before the app does.
    tap: Mutex<Option<UpdateTap>>,
    /// News that can wait until the current rush of updates is over.
    soon: Mutex<Vec<Change>>,
    art: Mutex<lively::Art>,
    thread: OnceLock<ThreadId>,
    /// The first loading after a login, while it runs.
    job: Mutex<Option<setup::Job>>,
}

/// While TDLib is busy, for example right after a start, the apps hear about it this often.
/// How many chats can stay on top. Telegram itself has room for five, or ten with Premium.
const PINNED_MOST: usize = 8;
/// How many pictures notifications may wait for.
const MOST_DUE: usize = 50;
const CALM: Duration = Duration::from_millis(100);

/// These only say that something should be read again, so ten of them mean no more than one.
fn can_wait(c: &Change) -> bool {
    use Change::*;
    matches!(c, Link | Chats | Messages { .. } | Calls | Stickers | Folders | Settings | Shared | Wallpapers | Pictures)
}

pub type UpdateTap = Arc<dyn Fn(&Value) + Send + Sync>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not take the whole app down with it.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[uniffi::export]
impl Engine {
    #[uniffi::constructor]
    pub fn new(config: Config, listener: Arc<dyn Listener>) -> Arc<Self> {
        if config.demo {
            return Self::with(config, listener, None);
        }
        match TdJson::load(&config.tdlib_path) {
            Ok(td) => Self::with(config, listener, Some(Box::new(td))),
            Err(e) => {
                let engine = Self::with(config, listener, None);
                lock(&engine.inner.state).login =
                    Some(Login::Unsupported { reason: format!("TDLib could not be loaded: {e}") });
                engine
            }
        }
    }

    pub fn login(&self) -> Login {
        lock(&self.inner.state).login.clone().unwrap_or(Login::Starting)
    }

    pub fn link(&self) -> Link {
        lock(&self.inner.state).link.unwrap_or(Link::Connecting)
    }

    /// True once connecting has taken longer than usual, or there is no network.
    pub fn link_is_slow(&self) -> bool {
        !self.inner.config.demo && lock(&self.inner.supervisor).slow(self.inner.now())
    }

    pub fn chats(&self, filter: Filter) -> Vec<ChatRow> {
        if filter == Filter::CatchUp {
            let rules = settings::catch_rules(&lock(&self.inner.prefs));
            return self.inner.shown(lock(&self.inner.state).catching(&rules));
        }
        self.inner.shown(lock(&self.inner.state).list(filter))
    }

    pub fn chat(&self, id: i64) -> Option<ChatRow> {
        let row = lock(&self.inner.state).row(id)?;
        self.inner.shown(vec![row]).pop()
    }

    /// The user's own word on whether a chat is spam. Nothing is reported to Telegram.
    pub fn set_spam(&self, chat_id: i64, on: bool) {
        let (all, marked) = {
            let mut s = lock(&self.inner.state);
            s.spam.insert(chat_id, on);
            (serde_json::to_string(&s.spam), s.chats.get(&chat_id).is_some_and(|c| c.marked))
        };
        self.set_pref(tag_slot(&self.inner.config, "spam"), all.unwrap_or_default());
        if marked && !on {
            self.inner.ask("send", json!({"@type": "markChatAsNotSpam", "chat_id": chat_id}));
        }
        self.inner.emit(Change::Chats);
    }

    /// Saves someone there is already a chat with. The user's own number is not shared.
    pub fn save_contact(&self, user_id: i64, first_name: String, last_name: String) {
        if self.inner.config.demo {
            let mut s = lock(&self.inner.state);
            s.contacts.push(user_id);
            if let Some(u) = s.users.get_mut(&user_id) {
                u.contact = true;
                u.name = format!("{first_name} {last_name}").trim().into();
            }
            let name = s.users.get(&user_id).map(|u| u.name.clone()).unwrap_or_default();
            s.chats.values_mut().filter(|c| c.user_id == user_id).for_each(|c| c.title = name.clone());
            drop(s);
            return self.inner.emit(Change::Chats);
        }
        self.inner.call(json!({
            "@type": "addContact", "user_id": user_id, "share_phone_number": false,
            "contact": {"@type": "importedContact", "phone_number": "", "first_name": first_name, "last_name": last_name}
        }), |me, v| {
            if kind(v) == "error" {
                return me.emit(Change::Problem { text: explain(v["message"].as_str().unwrap_or_default()) });
            }
            me.load_contacts();
        });
    }

    pub fn catch_up(&self) -> CatchUp {
        let rules = settings::catch_rules(&lock(&self.inner.prefs));
        lock(&self.inner.state).catch_up(&rules)
    }

    /// True if unread messages of this chat belong in the catch-up message.
    pub fn catches(&self, chat_id: i64) -> bool {
        let rules = settings::catch_rules(&lock(&self.inner.prefs));
        self.chat(chat_id).is_some_and(|c| rules.take(&c))
    }

    /// Puts one chat into the catch-up message or leaves it out, whatever the rules say about its kind.
    pub fn set_catches(&self, chat_id: i64, on: bool) {
        let Some(row) = self.chat(chat_id) else { return };
        let mut rules = settings::catch_rules(&lock(&self.inner.prefs));
        rules.never.retain(|c| *c != chat_id);
        rules.always.retain(|c| *c != chat_id);
        // Listed by itself only when its kind is treated the other way.
        if rules.take(&row) != on {
            if on { rules.always.push(chat_id) } else { rules.never.push(chat_id) }
        }
        let text = |l: &[i64]| l.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        self.set_pref("catch-never".into(), text(&rules.never));
        self.set_pref("catch-always".into(), text(&rules.always));
    }

    pub fn messages(&self, chat_id: i64) -> Vec<MessageRow> {
        lock(&self.inner.state).history(chat_id)
    }

    pub fn calls(&self) -> Vec<CallRow> {
        lock(&self.inner.state).calls.clone()
    }

    pub fn reconnects(&self) -> Vec<Reconnect> {
        lock(&self.inner.supervisor).log().to_vec()
    }

    pub fn my_name(&self) -> String {
        let s = lock(&self.inner.state);
        s.users.get(&s.me).map(|u| u.name.clone()).unwrap_or_default()
    }

    pub fn my_id(&self) -> i64 {
        lock(&self.inner.state).me
    }

    /// The account's contacts by name, whether or not there is a chat with them.
    pub fn contacts(&self) -> Vec<Person> {
        let s = lock(&self.inner.state);
        let mut all: Vec<_> = s
            .contacts
            .iter()
            .filter(|id| s.users.contains_key(id))
            .map(|id| s.person(*id))
            .collect();
        all.sort_by_key(|p| p.name.to_lowercase());
        all
    }

    /// Opens the chat with a person, making it first when there is none. `Change::Opened` follows.
    pub fn open_person(&self, user_id: i64) {
        if self.inner.config.demo {
            return self.inner.emit(Change::Opened { chat_id: user_id });
        }
        self.inner.call(json!({"@type": "createPrivateChat", "user_id": user_id, "force": false}), opened);
    }

    /// Starts an end-to-end encrypted chat with a person. It works once they have been online.
    pub fn start_secret(&self, user_id: i64) {
        if self.inner.config.demo {
            let id = demo::secret(&mut lock(&self.inner.state), user_id);
            self.inner.emit(Change::Chats);
            return self.inner.emit(Change::Opened { chat_id: id });
        }
        self.inner.call(json!({"@type": "createNewSecretChat", "user_id": user_id}), opened);
    }

    /// Ends an encrypted chat for both sides. Nothing can be sent in it after that.
    pub fn close_secret(&self, chat_id: i64) {
        let id = lock(&self.inner.state).chats.get(&chat_id).map_or(0, |c| c.secret);
        if id != 0 {
            self.inner.ask("send", json!({"@type": "closeSecretChat", "secret_chat_id": id}));
        }
    }

    /// The picture both sides compare to be sure nobody is in between: 12 by 12 pixels, one of four colours each.
    pub fn secret_picture(&self, chat_id: i64, answer: Arc<dyn Pixels>) {
        let id = lock(&self.inner.state).chats.get(&chat_id).map_or(0, |c| c.secret);
        if self.inner.config.demo {
            return answer.done((0..144u32).map(|i| SECRET_COLORS[(i * i * 7 / 5 % 11 % 4) as usize]).collect());
        }
        self.inner.call(json!({"@type": "getSecretChat", "secret_chat_id": id}), move |_, v| {
            let hash = parse::bytes(&v["key_hash"]);
            answer.done(secret_pixels(&hash));
        });
    }

    /// New messages delete themselves this many seconds later; 0 turns it off.
    pub fn set_timer(&self, chat_id: i64, seconds: i32) {
        if self.inner.config.demo {
            if let Some(c) = lock(&self.inner.state).chats.get_mut(&chat_id) {
                c.timer = seconds;
            }
            return self.inner.emit(Change::Chats);
        }
        self.inner.ask("send", json!({"@type": "setChatMessageAutoDeleteTime", "chat_id": chat_id, "message_auto_delete_time": seconds}));
    }

    /// Tells the sender that a voice message, round video or view-once picture was opened, which starts its timer.
    pub fn open_content(&self, chat_id: i64, message_id: i64) {
        self.inner.send(json!({"@type": "openMessageContent", "chat_id": chat_id, "message_id": message_id}));
    }

    pub fn new_group(&self, title: String, user_ids: Vec<i64>) {
        self.inner.call(json!({
            "@type": "createNewBasicGroupChat", "user_ids": user_ids, "title": title, "message_auto_delete_time": 0
        }), opened);
    }

    pub fn new_channel(&self, title: String, about: String) {
        self.inner.call(json!({
            "@type": "createNewSupergroupChat", "title": title, "is_forum": false, "is_channel": true,
            "description": about, "message_auto_delete_time": 0, "for_import": false
        }), opened);
    }

    pub fn add_contact(&self, phone: String, first_name: String, last_name: String) {
        let contact = json!({"@type": "importedContact", "phone_number": phone, "first_name": first_name, "last_name": last_name});
        self.inner.call(json!({"@type": "importContacts", "contacts": [contact]}), |me, v| {
            match int(&v["user_ids"][0]) {
                0 => me.emit(Change::Problem { text: "That number is not on Telegram.".into() }),
                id => {
                    me.load_contacts();
                    me.call(json!({"@type": "createPrivateChat", "user_id": id, "force": false}), opened);
                }
            }
        });
    }

    pub fn set_foreground(&self, on: bool) {
        let now = self.inner.now();
        self.inner.front.store(on, Ordering::Relaxed);
        {
            let mut s = lock(&self.inner.supervisor);
            if on { s.foreground(now) } else { s.background() }
        }
        // Telegram requires the online status to be true only while the app is in use.
        self.inner.option("online", json!({"@type": "optionValueBoolean", "value": on}));
    }

    pub fn set_network(&self, network: Network) {
        *lock(&self.inner.network) = network;
        // What helped in the last network may be what stops everything in this one.
        if std::mem::take(&mut lock(&self.inner.td).prefer_ipv6) {
            self.inner.choose_addresses();
        }
        let action = lock(&self.inner.supervisor).network(self.inner.now(), network);
        if network == Network::None {
            self.inner.send(json!({"@type": "setNetworkType", "type": {"@type": "networkTypeNone"}}));
        }
        self.inner.act(action);
        self.inner.emit(Change::Link);
    }

    pub fn send_phone(&self, number: String) {
        self.inner.ask(
            "login",
            json!({"@type": "setAuthenticationPhoneNumber", "phone_number": number, "settings": null}),
        );
    }

    pub fn send_code(&self, code: String) {
        self.inner.ask("login", json!({"@type": "checkAuthenticationCode", "code": code}));
    }

    pub fn send_password(&self, password: String) {
        self.inner.ask("login", json!({"@type": "checkAuthenticationPassword", "password": password}));
    }

    pub fn log_out(&self) {
        self.inner.send(json!({"@type": "logOut"}));
    }

    pub fn open_chat(&self, chat_id: i64) {
        if self.inner.config.demo {
            if let Some(c) = lock(&self.inner.state).chats.get_mut(&chat_id) {
                c.unread = 0;
            }
            self.inner.emit(Change::Chats);
            return;
        }
        let wall = {
            let mut s = lock(&self.inner.state);
            s.open = Some(chat_id);
            s.rejoin(chat_id);
            s.chat_walls.get(&chat_id).map(|w| w.file)
        };
        self.want_files(wall.into_iter().collect());
        self.inner.send(json!({"@type": "openChat", "chat_id": chat_id}));
        if lock(&self.inner.state).row(chat_id).is_some_and(|c| c.kind == ChatKind::Channel) {
            self.inner.load_ad(chat_id);
        }
        self.inner.load_commands(chat_id);
        self.inner.load_admins(chat_id);
        self.inner.load_pins(chat_id);
        // What is already on the device comes first, then whatever the server has.
        for only_local in [true, false] {
            self.inner.history(chat_id, 0, only_local);
        }
    }

    /// Fetches the newest messages without telling anybody that the chat was opened.
    pub fn peek(&self, chat_id: i64) {
        if !self.inner.config.demo {
            for only_local in [true, false] {
                self.inner.history(chat_id, 0, only_local);
            }
        }
    }

    pub fn load_older(&self, chat_id: i64) {
        let first = lock(&self.inner.state).messages.get(&chat_id).and_then(|m| m.keys().next().copied());
        if let Some(first) = first {
            self.inner.history(chat_id, first, false);
        }
    }

    pub fn close_chat(&self, chat_id: i64) {
        {
            let mut s = lock(&self.inner.state);
            if s.open == Some(chat_id) {
                s.open = None;
            }
            // Next time the whole chat is shown again.
            if s.threads.remove(&chat_id).is_some() {
                s.messages.remove(&chat_id);
            }
        }
        self.inner.send(json!({"@type": "closeChat", "chat_id": chat_id}));
    }

    pub fn mark_read(&self, chat_id: i64, message_ids: Vec<i64>) {
        self.inner.send(json!({
            "@type": "viewMessages", "chat_id": chat_id, "message_ids": message_ids,
            "source": {"@type": "messageSourceChatHistory"}, "force_read": false
        }));
    }

    pub fn send_text(&self, chat_id: i64, text: String) {
        self.send(chat_id, Outgoing::Text { text }, SendOptions::default());
    }

    pub fn send(&self, chat_id: i64, what: Outgoing, mut how: SendOptions) {
        self.inner.unquoted(chat_id, &mut how);
        // An own message belongs at the end of the chat, so that is shown again.
        self.go_to_newest(chat_id);
        let what = match what {
            Outgoing::Text { text } if text.trim().is_empty() => return,
            Outgoing::Text { text } => Outgoing::Text { text: text.trim().to_owned() },
            other => other,
        };
        if self.inner.config.demo {
            Inner::demo_send(&self.inner, chat_id, &what, &how);
            return;
        }
        let thread = self.inner.topic(chat_id);
        for (what, how) in outgoing::fitting(what, &how, self.inner.caption_room()) {
            self.inner.ask("send", outgoing::request(chat_id, &thread, &what, &how));
            self.inner.leaves(chat_id, &what);
        }
    }

    /// Changes a message's text or the caption of a picture or file.
    /// `emoji` are the custom emoji added now; those the message already had stay.
    pub fn edit_text(&self, chat_id: i64, message_id: i64, text: String, emoji: Vec<CustomEmoji>) {
        if self.inner.config.demo {
            self.inner.demo_edit(chat_id, message_id, |m| (m.text, m.edited, m.spans) = (text, true, vec![]));
            return;
        }
        let text = dressed(&text, &self.inner.old_emoji(chat_id, message_id).into_iter().chain(emoji).collect::<Vec<_>>());
        let of = lock(&self.inner.state).messages.get(&chat_id).and_then(|l| l.get(&message_id)).map(|m| (m.body, m.above));
        if let Some((_, above)) = of.filter(|m| m.0 != Body::Text) {
            return self.inner.ask("send", json!({
                "@type": "editMessageCaption", "chat_id": chat_id, "message_id": message_id, "caption": text, "show_caption_above_media": above
            }));
        }
        self.inner.ask("send", json!({
            "@type": "editMessageText", "chat_id": chat_id, "message_id": message_id,
            "input_message_content": {"@type": "inputMessageText", "text": text, "clear_draft": false}
        }));
    }

    /// Whether these messages can be deleted only for the user, and whether for everyone. In large groups, channels
    /// and secret chats Telegram knows no "only for me".
    pub fn deletable(&self, chat_id: i64, message_ids: Vec<i64>) -> Deletable {
        let s = lock(&self.inner.state);
        let (Some(c), Some(row)) = (s.chats.get(&chat_id), s.row(chat_id)) else { return Deletable { for_me: true, for_all: false } };
        let own = s.messages.get(&chat_id).is_some_and(|l| message_ids.iter().all(|id| l.get(id).is_some_and(|m| m.outgoing)));
        match row.kind {
            _ if c.secret != 0 => Deletable { for_me: false, for_all: true },
            ChatKind::Saved => Deletable { for_me: true, for_all: false },
            ChatKind::Person | ChatKind::Bot => Deletable { for_me: true, for_all: true },
            _ => Deletable { for_me: c.supergroup == 0, for_all: own || row.manages },
        }
    }

    pub fn delete_messages(&self, chat_id: i64, message_ids: Vec<i64>, for_everyone: bool) {
        if self.inner.config.demo {
            if let Some(list) = lock(&self.inner.state).messages.get_mut(&chat_id) {
                list.retain(|id, _| !message_ids.contains(id));
            }
            return self.inner.emit(Change::Messages { chat_id });
        }
        self.inner.ask("send", json!({
            "@type": "deleteMessages", "chat_id": chat_id, "message_ids": message_ids, "revoke": for_everyone
        }));
    }

    pub fn forward(&self, from_chat: i64, mut message_ids: Vec<i64>, to_chat: i64, how: ForwardOptions) {
        // Telegram wants them in the order they were written.
        message_ids.sort_unstable();
        if self.inner.config.demo {
            return self.inner.demo_forward(from_chat, &message_ids, to_chat, &how);
        }
        // A caption can only be left out of a copy, and a copy never names the sender.
        // It takes a hundred at a time.
        for part in message_ids.chunks(100) {
            self.inner.ask("send", json!({
                "@type": "forwardMessages", "chat_id": to_chat, "from_chat_id": from_chat, "message_ids": part,
                "options": {"@type": "messageSendOptions", "disable_notification": how.silent},
                "send_copy": how.hide_sender || how.hide_caption, "remove_caption": how.hide_caption
            }));
        }
    }

    /// `key` is an emoji or the number of a custom one. A big reaction plays over the whole screen, for the other side too.
    pub fn react(&self, chat_id: i64, message_id: i64, key: String, on: bool, big: bool) {
        if on {
            self.inner.play(chat_id, message_id, &key, big);
        }
        if self.inner.config.demo {
            self.inner.demo_edit(chat_id, message_id, |m| {
                m.reactions.retain(|r| !r.mine);
                if on {
                    let emoji = if key.parse::<i64>().is_ok() { "💟".into() } else { key.clone() };
                    m.reactions.push(Reaction { key, emoji, count: 1, mine: true, paid: false });
                }
            });
            return;
        }
        let reaction = parse::reaction(&key);
        self.inner.ask("send", if on {
            json!({"@type": "addMessageReaction", "chat_id": chat_id, "message_id": message_id,
                "reaction_type": reaction, "is_big": big, "update_recent_reactions": true})
        } else {
            json!({"@type": "removeMessageReaction", "chat_id": chat_id, "message_id": message_id, "reaction_type": reaction})
        });
    }

    pub fn pin_message(&self, chat_id: i64, message_id: i64) {
        if self.inner.config.demo {
            return self.inner.demo_edit(chat_id, message_id, |m| m.pinned = true);
        }
        self.inner.ask("send", json!({
            "@type": "pinChatMessage", "chat_id": chat_id, "message_id": message_id,
            "disable_notification": true, "only_for_self": false
        }));
    }

    pub fn vote(&self, chat_id: i64, message_id: i64, options: Vec<i32>) {
        if self.inner.config.demo {
            self.inner.demo_edit(chat_id, message_id, |m| {
                for (i, o) in m.poll.iter_mut().flat_map(|p| p.options.iter_mut()).enumerate() {
                    o.chosen = options.contains(&(i as i32));
                }
            });
            return;
        }
        self.inner.ask("send", json!({
            "@type": "setPollAnswer", "chat_id": chat_id, "message_id": message_id, "option_ids": options
        }));
    }

    /// Tells the other side that the user is typing. The apps call it at most every few seconds.
    pub fn typing(&self, chat_id: i64) {
        self.doing(chat_id, Some(Act::Type));
    }

    /// Starts a download the user asked for.
    pub fn download(&self, file: i64) {
        self.inner.download(file, 32);
    }

    pub fn cancel_download(&self, file: i64) {
        self.inner.send(json!({"@type": "cancelDownloadFile", "file_id": file, "only_if_pending": false}));
    }

    /// Starts a shared media page, or continues the same one with older messages.
    pub fn load_shared(&self, chat_id: i64, what: Shared, more: bool) {
        let from = {
            let mut s = lock(&self.inner.state);
            if !more || s.shared_of != Some((chat_id, what)) {
                s.shared.clear();
                s.shared_of = Some((chat_id, what));
            }
            s.shared.keys().next().copied().unwrap_or(0)
        };
        if self.inner.config.demo {
            let mut s = lock(&self.inner.state);
            let fits = |m: &MessageRow| match what {
                Shared::PhotosAndVideos => matches!(m.body, Body::Photo | Body::Video),
                Shared::Files => m.body == Body::File,
                Shared::Voice => matches!(m.body, Body::Voice | Body::VideoNote),
                Shared::Music => m.body == Body::Audio,
                Shared::Links => m.link.is_some(),
                Shared::Gifs => m.body == Body::Gif,
            };
            let found = s.messages.get(&chat_id).into_iter().flat_map(|l| l.iter());
            s.shared = found.filter(|(_, m)| fits(m)).map(|(id, m)| (*id, m.clone())).collect();
            drop(s);
            return self.inner.emit(Change::Shared);
        }
        let filter = match what {
            Shared::PhotosAndVideos => "searchMessagesFilterPhotoAndVideo",
            Shared::Files => "searchMessagesFilterDocument",
            Shared::Voice => "searchMessagesFilterVoiceAndVideoNote",
            Shared::Music => "searchMessagesFilterAudio",
            Shared::Links => "searchMessagesFilterUrl",
            Shared::Gifs => "searchMessagesFilterAnimation",
        };
        self.inner.call(json!({
            "@type": "searchChatMessages", "chat_id": chat_id, "query": "", "from_message_id": from, "offset": 0,
            "limit": 60, "filter": {"@type": filter}
        }), move |me, v| {
            me.absorb(v, chat_id);
            let mut thumbs = Vec::new();
            {
                let mut s = lock(&me.state);
                if s.shared_of != Some((chat_id, what)) {
                    return;
                }
                for m in v["messages"].as_array().into_iter().flatten() {
                    let row = message(&s, m);
                    if let Some(media) = &row.media {
                        // Photos are shown in a grid, so the smallest size is not enough.
                        let id = if row.body == Body::Photo { media.file } else { media.thumb_file };
                        if id != 0 && s.files.get(&id).is_some_and(|f| f.path.is_none() && !f.active) {
                            thumbs.push(id);
                        }
                    }
                    s.shared.insert(row.id, row);
                }
            }
            for id in thumbs {
                me.download(id, 12);
            }
            me.emit(Change::Shared);
        });
    }

    pub fn shared(&self) -> Vec<MessageRow> {
        lock(&self.inner.state).shared()
    }

    pub fn close_shared(&self) {
        let mut s = lock(&self.inner.state);
        s.shared.clear();
        s.shared_of = None;
    }

    pub fn tags(&self) -> Vec<Tag> {
        lock(&self.inner.state).tags.clone()
    }

    /// Changes a tag, or makes a new one when `id` is 0. Returns its number. A name that is
    /// already there gives that tag back instead of a second one.
    pub fn save_tag(&self, id: i32, name: String, color: u8) -> i32 {
        let name = name.trim().to_owned();
        let id = {
            let mut s = lock(&self.inner.state);
            let twin = s.tags.iter().find(|t| t.id != id && t.name.to_lowercase() == name.to_lowercase()).map(|t| t.id);
            if name.is_empty() {
                return id;
            }
            if let Some(twin) = twin {
                return twin;
            }
            match s.tags.iter_mut().find(|t| t.id == id) {
                Some(t) => {
                    (t.name, t.color) = (name, color);
                    id
                }
                None => {
                    let id = s.tags.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                    s.tags.push(Tag { id, name, color });
                    id
                }
            }
        };
        self.keep_tags();
        id
    }

    /// Takes a tag away everywhere. The chats themselves stay as they are.
    pub fn remove_tag(&self, id: i32) {
        {
            let mut s = lock(&self.inner.state);
            s.tags.retain(|t| t.id != id);
            s.tagged.values_mut().for_each(|on| on.retain(|t| *t != id));
        }
        self.keep_tags();
    }

    pub fn tag_chats(&self, chat_ids: Vec<i64>, tag: i32, on: bool) {
        {
            let mut s = lock(&self.inner.state);
            for id in chat_ids {
                let tags = s.tagged.entry(id).or_default();
                tags.retain(|t| *t != tag);
                if on {
                    tags.push(tag);
                }
            }
        }
        self.keep_tags();
    }

    pub fn folders(&self) -> Vec<Folder> {
        lock(&self.inner.state).folders.clone()
    }

    /// Loads the archive or a folder; the main list loads by itself.
    pub fn load_list(&self, filter: Filter) {
        let list = match filter {
            Filter::Archived => json!({"@type": "chatListArchive"}),
            Filter::Folder { id } => json!({"@type": "chatListFolder", "chat_folder_id": id}),
            _ => return,
        };
        self.inner.send(json!({"@type": "loadChats", "chat_list": list, "limit": 100}));
    }

    /// Keeps a chat on top. Telegram remembers the first five; the next ones, up to eight in all, are kept on this device.
    pub fn pin_chat(&self, chat_id: i64, on: bool) {
        let here = {
            let mut s = lock(&self.inner.state);
            if !on && s.pinned.contains(&chat_id) {
                s.pinned.retain(|c| *c != chat_id);
                true
            } else {
                false
            }
        };
        if here {
            return self.inner.keep_pinned();
        }
        if self.inner.config.demo {
            if !on {
                if let Some(c) = lock(&self.inner.state).chats.get_mut(&chat_id) {
                    c.pinned = false;
                }
                return self.inner.keep_pinned();
            }
            return self.inner.pin_here(chat_id, "");
        }
        self.inner.call(json!({
            "@type": "toggleChatIsPinned", "chat_list": {"@type": "chatListMain"}, "chat_id": chat_id, "is_pinned": on
        }), move |me, v| {
            if kind(v) == "error" {
                let why = v["message"].as_str().unwrap_or_default();
                if on { me.pin_here(chat_id, why) } else { me.emit(Change::Problem { text: explain(why) }) }
            }
        });
    }

    pub fn mute_chat(&self, chat_id: i64, seconds: i32) {
        self.inner.ask("send", json!({
            "@type": "setChatNotificationSettings", "chat_id": chat_id,
            "notification_settings": {
                "@type": "chatNotificationSettings", "use_default_mute_for": false, "mute_for": seconds,
                "use_default_sound": true, "use_default_show_preview": true, "use_default_mute_stories": true,
                "use_default_story_sound": true, "use_default_show_story_poster": true,
                "use_default_disable_pinned_message_notifications": true,
                "use_default_disable_mention_notifications": true
            }
        }));
    }

    pub fn archive_chat(&self, chat_id: i64, on: bool) {
        if self.inner.config.demo {
            if let Some(c) = lock(&self.inner.state).chats.get_mut(&chat_id) {
                (c.order, c.archive_order) = if on { (0, c.time) } else { (c.time, 0) };
                c.pinned = false;
            }
            return self.inner.emit(Change::Chats);
        }
        let list = if on { "chatListArchive" } else { "chatListMain" };
        self.inner.ask("send", json!({"@type": "addChatToList", "chat_id": chat_id, "chat_list": {"@type": list}}));
    }

    pub fn mark_unread(&self, chat_id: i64, on: bool) {
        self.inner.ask("send", json!({
            "@type": "toggleChatIsMarkedAsUnread", "chat_id": chat_id, "is_marked_as_unread": on
        }));
    }

    /// Leaves a group or channel, or deletes a private chat for this account only.
    pub fn remove_chat(&self, chat_id: i64) {
        let kind = lock(&self.inner.state).row(chat_id).map(|c| c.kind);
        if matches!(kind, Some(ChatKind::Group | ChatKind::Channel)) {
            self.inner.ask("send", json!({"@type": "leaveChat", "chat_id": chat_id}));
        } else {
            self.inner.ask("send", json!({
                "@type": "deleteChatHistory", "chat_id": chat_id, "remove_from_chat_list": true, "revoke": false
            }));
        }
    }

    pub fn ad(&self, chat_id: i64) -> Option<Ad> {
        lock(&self.inner.state).ads.get(&chat_id).cloned()
    }

    pub fn open_ad(&self, chat_id: i64) {
        if let Some(ad) = self.ad(chat_id) {
            self.inner.send(json!({
                "@type": "clickChatSponsoredMessage", "chat_id": chat_id, "message_id": ad.message_id,
                "is_media_click": false, "from_fullscreen": false
            }));
        }
    }

    pub fn stickers(&self) -> StickerShelf {
        lock(&self.inner.state).shelf()
    }

    pub fn load_stickers(&self) {
        self.inner.load_stickers();
    }

    pub fn load_sticker_set(&self, id: i64) {
        self.inner.call(json!({"@type": "getStickerSet", "set_id": id.to_string()}), move |me, v| {
            if kind(v) == "error" {
                return me.emit(Change::Problem { text: explain(&text(&v["message"])) });
            }
            me.absorb(v, 0);
            let pack = stickers::pack(v);
            {
                let mut s = lock(&me.state);
                if let Some(set) = s.stickers.sets.iter_mut().find(|s| s.id == id) {
                    set.stickers = pack.stickers.clone();
                }
                s.sticker_packs.insert(id, pack);
            }
            me.emit(Change::Stickers);
        });
    }

    /// Fetches small pictures that are on screen now.
    pub fn want_files(&self, files: Vec<i64>) {
        for file in files {
            let have = lock(&self.inner.state).files.get(&file).is_some_and(|f| f.path.is_some() || f.active);
            if file != 0 && !have {
                self.inner.download(file, 8);
            }
        }
    }

    /// The account's Telegram wallpapers, once `load_wallpapers` has fetched them.
    pub fn wallpapers(&self) -> Vec<Wallpaper> {
        let s = lock(&self.inner.state);
        s.walls.iter().map(|w| located(&s, w)).collect()
    }

    /// Whether media of this chat downloads by itself: "always", "never", or "" for the rules of its kind.
    pub fn auto_download(&self, chat_id: i64) -> String {
        let prefs = lock(&self.inner.prefs);
        let has = |name: &str| settings::chat_ids(&settings::pref(&prefs, name)).contains(&chat_id);
        if has("get-never") { "never" } else if has("get-always") { "always" } else { "" }.into()
    }

    pub fn set_auto_download(&self, chat_id: i64, what: String) {
        for (name, on) in [("get-never", what == "never"), ("get-always", what == "always")] {
            let mut all = settings::chat_ids(&settings::pref(&lock(&self.inner.prefs), name));
            all.retain(|c| *c != chat_id);
            if on {
                all.push(chat_id);
            }
            self.set_pref(name.into(), all.iter().map(i64::to_string).collect::<Vec<_>>().join(","));
        }
        self.inner.complete(chat_id);
    }

    pub fn load_wallpapers(&self) {
        self.inner.load_wallpapers();
    }

    /// The wallpaper to draw: the place's own, then the one the chat has in Telegram, then the one for all chats.
    /// `place` is "" for all chats, "home" for the first screen (which may have none), or a chat's number.
    pub fn wallpaper(&self, place: String) -> Wallpaper {
        self.inner.wallpaper(&place)
    }

    /// The colours in use. `dark` is what the user or the system wants; some of Telegram's looks are always light or
    /// always dark and say so in their own `dark`.
    pub fn theme(&self, dark: bool) -> Theme {
        let id = self.pref("theme".into());
        let mut sent = lock(&self.inner.state).themes.clone();
        let kept = lock(&self.inner.prefs).get("theme-sent").and_then(|v| serde_json::from_str::<Value>(v).ok());
        sent.extend(kept.map(|mut v| {
            // The numbers of its files were those of an earlier start.
            for s in ["light_settings", "dark_settings"] {
                v[s]["background"]["document"]["document"]["id"] = json!(-1);
                v[s]["background"]["document"]["thumbnail"] = Value::Null;
            }
            v
        }));
        let mut t = look::theme(&id, dark, &sent);
        t.wallpaper = self.inner.on_disk(t.wallpaper);
        t
    }

    /// All themes, Telegram's first.
    pub fn themes(&self, dark: bool) -> Vec<Theme> {
        let sent = lock(&self.inner.state).themes.clone();
        look::themes(dark, &sent)
    }

    /// A theme brings its own background, so the one for all chats follows it again.
    pub fn set_theme(&self, id: String) {
        if let Some(name) = id.strip_prefix("sent:") {
            let found = lock(&self.inner.state).themes.iter().find(|v| v["name"] == name).cloned();
            if let Some(v) = found {
                self.want_files(["light_settings", "dark_settings"].iter().map(|s| int(&v[*s]["background"]["document"]["document"]["id"])).collect());
                // It has to be known at the next start, before Telegram answers.
                self.inner.keep_pref("theme-sent".into(), v.to_string());
            }
        }
        // Whoever picks a dark theme by day wants to see it.
        if let Some(dark) = look::fixed(&id).filter(|d| *d != self.inner.dark.load(Ordering::Relaxed)) {
            self.inner.keep_pref("mode".into(), if dark { "dark" } else { "light" }.into());
        }
        self.inner.keep_prefs(Prefs::from([("theme".into(), id), (carry::WANTED.into(), String::new())]));
        self.set_pref(wallpaper::slot(""), "theme".into());
    }

    /// Settings whose name or explanation has these words, best first.
    pub fn search_settings(&self, words: String) -> Vec<settings::SettingHit> {
        settings::search(&words, &lock(&self.inner.state), &lock(&self.inner.prefs))
    }

    /// The id picked for exactly this place, or "" when it follows the others.
    pub fn picked_wallpaper(&self, place: String) -> String {
        wallpaper::picked(&lock(&self.inner.prefs), &self.inner.place(&place)).unwrap_or_default()
    }

    /// An empty id goes back to following the others.
    pub fn set_wallpaper(&self, place: String, id: String) {
        if id.starts_with("tg:") {
            let found = lock(&self.inner.state).walls.iter().find(|w| w.id == id).cloned();
            if let Some(w) = found {
                self.want_files(vec![w.file]);
                // Colours and pattern settings have to be known at the next start, before Telegram answers.
                self.set_pref(format!("wall/{id}"), serde_json::to_string(&w).unwrap_or_default());
            }
        }
        self.set_pref(wallpaper::slot(&self.inner.place(&place)), id);
    }

    pub fn settings_page(&self, id: String) -> Page {
        if id == "api" {
            return settings::api_page(lock(&self.inner.api).id);
        }
        let mut page = settings::page(&id, &lock(&self.inner.state), &lock(&self.inner.cache), &lock(&self.inner.prefs));
        if self.inner.config.demo {
            page.loading = false;
        }
        page
    }

    /// Fetches what a page shows. `Change::Settings` says when it is there.
    pub fn open_settings(&self, id: String) {
        self.inner.fetch_page(&id);
    }

    /// `page` is the page the row is on, so its values can be read again afterwards.
    pub fn set_setting(&self, page: String, row: String, values: Vec<String>) {
        let what = settings::change(&row, &values, &lock(&self.inner.state), &lock(&self.inner.cache), &lock(&self.inner.prefs));
        match what {
            Do::Pref(name, value) if name == "theme" => self.set_theme(value),
            Do::Pref(name, value) => self.set_pref(name, value),
            Do::LogOut => self.log_out(),
            Do::TryCall => self.inner.try_call(),
            Do::Look => self.look_for_update(),
            Do::GetUpdate => self.inner.emit(Change::GetUpdate),
            Do::News(mine) => self.inner.emit(Change::News { mine }),
            Do::Ask(requests) => {
                for request in requests {
                    let page = page.clone();
                    self.inner.call(request, move |me, v| {
                        if kind(v) == "error" {
                            me.emit(Change::Problem { text: explain(&text(&v["message"])) });
                        }
                        me.fetch_page(&page);
                    });
                }
            }
            Do::Go(page) => self.inner.emit(Change::Go { page }),
            Do::Say(text) => self.inner.emit(Change::Problem { text }),
            Do::Nothing => {}
        }
    }

    /// Whether it is time to look for a newer version. The app asks this now and then.
    pub fn update_due(&self) -> bool {
        !self.inner.config.demo && lock(&self.inner.state).looking != Looking::Now && updates::due(&lock(&self.inner.prefs), demo::now())
    }

    pub fn look_for_update(&self) {
        lock(&self.inner.state).looking = Looking::Now;
        self.inner.emit(Change::Settings);
        self.inner.emit(Change::LookForUpdate);
    }

    /// What GitHub said, or nothing if it could not be asked. The file for this device ends with `ending`.
    pub fn update_answer(&self, answer: String, ending: String) {
        let me = &self.inner;
        // Also after a failure it is only tried again tomorrow, or when the user wants it.
        me.keep_pref("update-looked".into(), demo::now().to_string());
        let found = updates::read(&answer, &ending);
        lock(&me.state).looking = if found.is_some() { Looking::No } else { Looking::Failed };
        if let Some(updates::Release { version, file, size, digest, notes }) = found {
            if self.pref("update-version".into()) != version && !matches!(updates::step(), UpdateStep::Loading { .. }) {
                // What was loaded before is older now.
                updates::go_to(UpdateStep::Idle);
            }
            me.keep_pref("update-size".into(), size.to_string());
            me.keep_pref("update-digest".into(), digest);
            me.keep_pref("update-notes".into(), serde_json::to_string(&notes).unwrap_or_default());
            me.keep_pref("update-version".into(), version.clone());
            me.keep_pref("update-file".into(), file);
            if updates::known(&lock(&me.prefs)).is_some() && self.pref("update-told".into()) != version {
                me.keep_pref("update-told".into(), version.clone());
                me.emit(Change::Update { version });
            }
        }
        me.emit(Change::Settings);
    }

    /// The newer version, once one was found.
    pub fn update(&self) -> Option<Update> {
        updates::known(&lock(&self.inner.prefs))
    }

    pub fn update_step(&self) -> UpdateStep {
        updates::step()
    }

    /// The app loads the file and says here how far it is.
    pub fn set_update_step(&self, step: UpdateStep) {
        if updates::go_to(step) {
            self.inner.emit(Change::Settings);
        }
    }

    /// Whether this version is new to the user and what changed has not been shown yet.
    pub fn news_waits(&self) -> bool {
        let seen = self.pref("news-seen".into());
        // Versions before 0.2.2 did not write down which one was there.
        let before = !matches!(seen.as_str(), "" | "0") || !matches!(self.pref("update-looked".into()).as_str(), "" | "0");
        !self.inner.config.demo && self.login() == Login::Ready && before && seen != updates::MINE
    }

    pub fn news_shown(&self) {
        self.inner.keep_pref("news-seen".into(), updates::MINE.into());
    }

    /// The same, until the user put the card about it away.
    pub fn update_card(&self) -> Option<Update> {
        self.update().filter(|u| self.pref("update-hidden".into()) != u.version)
    }

    pub fn hide_update_card(&self) {
        if let Some(u) = self.update() {
            self.set_pref("update-hidden".into(), u.version);
        }
    }

    pub fn pref(&self, name: String) -> String {
        settings::pref(&lock(&self.inner.prefs), &name)
    }

    /// Whether the app is dark now. `system` is what the device says, `hour` its local hour.
    pub fn is_dark(&self, system: bool, hour: u32) -> bool {
        let dark = settings::dark(&lock(&self.inner.prefs), system, hour);
        self.inner.dark.store(dark, Ordering::Relaxed);
        dark
    }

    pub fn set_pref(&self, name: String, value: String) {
        if name == "markdown" {
            self.inner.option("always_parse_markdown", json!({"@type": "optionValueBoolean", "value": value == "1"}));
        }
        self.inner.keep_pref(name, value);
        self.inner.emit(Change::Settings);
    }

    pub fn live_call(&self) -> Option<LiveCall> {
        lock(&self.inner.state).call.clone()
    }

    pub fn start_call(&self, user_id: i64, video: bool, protocol: CallProtocol) {
        self.inner.ask("call", json!({
            "@type": "createCall", "user_id": user_id, "is_video": video, "protocol": protocol_json(&protocol)
        }));
    }

    pub fn accept_call(&self, call_id: i32, protocol: CallProtocol) {
        if call_id < 0 {
            // Long enough to look at the call and its notification.
            self.inner.set_try_call(call_id, CallStage::Securing);
            return self.inner.after(8, move |me| me.set_try_call(call_id, CallStage::Ended { reason: "It works. That was only a test.".into() }));
        }
        self.inner.ask("call", json!({"@type": "acceptCall", "call_id": call_id, "protocol": protocol_json(&protocol)}));
    }

    pub fn end_call(&self, call_id: i32, seconds: i32, lost: bool) {
        if call_id < 0 {
            return self.inner.set_try_call(call_id, CallStage::Ended { reason: "Call ended".into() });
        }
        let video = lock(&self.inner.state).call.as_ref().is_some_and(|c| c.video);
        self.inner.send(json!({
            "@type": "discardCall", "call_id": call_id, "is_disconnected": lost, "invite_link": "",
            "duration": seconds, "is_video": video, "connection_id": "0"
        }));
    }

    pub fn send_call_signal(&self, call_id: i32, data: Vec<u8>) {
        self.inner.send(json!({"@type": "sendCallSignalingData", "call_id": call_id, "data": parse::base64(&data)}));
    }

    /// Runs any TDLib request, for screens that need something only once.
    pub fn ask(&self, request: String, answer: Arc<dyn Answer>) {
        match serde_json::from_str::<Value>(&request) {
            Ok(v) if v.is_object() => self.inner.call(v, move |_, v| answer.done(v.to_string())),
            _ => answer.done(json!({"@type": "error", "code": 400, "message": "The request is not a JSON object"}).to_string()),
        }
    }

    pub fn send_email(&self, address: String) {
        self.inner.ask("login", json!({"@type": "setAuthenticationEmailAddress", "email_address": address}));
    }

    pub fn send_email_code(&self, code: String) {
        self.inner.ask("login", json!({
            "@type": "checkAuthenticationEmailCode", "code": {"@type": "emailAddressAuthenticationCode", "code": code}
        }));
    }

    pub fn resend_code(&self) {
        self.inner.ask("login", json!({"@type": "resendAuthenticationCode", "reason": null}));
    }

    /// Logs in by scanning a code with a phone that is already logged in.
    pub fn use_qr(&self) {
        self.inner.ask("login", json!({"@type": "requestQrCodeAuthentication", "other_user_ids": []}));
    }

    /// Starts the login again with other API details. A login that is finished keeps the ones it was made with.
    pub fn change_api(&self, api: ApiKey) {
        if self.inner.config.demo || self.login() == Login::Ready {
            return;
        }
        *lock(&self.inner.api) = api;
        lock(&self.inner.state).login = Some(Login::Starting);
        self.inner.emit(Change::Login);
        // Only a new client asks for the details again.
        lock(&self.inner.td).restarting = true;
        self.inner.send(json!({"@type": "close"}));
    }

    /// Call before the app exits, so the database is closed properly.
    pub fn shut_down(&self) {
        self.inner.send(json!({"@type": "close"}));
        self.inner.stop.store(true, Ordering::Relaxed);
    }
}

impl Engine {
    fn keep_tags(&self) {
        let (tags, tagged) = {
            let mut s = lock(&self.inner.state);
            s.tagged.retain(|_, on| !on.is_empty());
            (serde_json::to_string(&s.tags), serde_json::to_string(&s.tagged))
        };
        self.set_pref(tag_slot(&self.inner.config, "tagged"), tagged.unwrap_or_default());
        self.set_pref(tag_slot(&self.inner.config, "tags"), tags.unwrap_or_default());
        self.inner.emit(Change::Chats);
    }

    /// Hands every update over as it comes, on the engine's own thread, so `to` has to be quick.
    pub fn watch_updates(&self, to: Option<UpdateTap>) {
        *lock(&self.inner.tap) = to;
    }

    /// Lets the waiting for a connection run so many times faster, for tests.
    #[doc(hidden)]
    pub fn hurry(&self, pace: u64) {
        lock(&self.inner.supervisor).pace = pace.max(1);
    }

    pub fn with(config: Config, listener: Arc<dyn Listener>, transport: Option<Box<dyn Transport>>) -> Arc<Self> {
        let client = transport.as_ref().map_or(0, |t| t.new_client());
        let mut state = if config.demo { demo::state(config.account) } else { State::default() };
        let prefs = shared_prefs(&config);
        let saved = |name: &str| lock(&prefs).get(&tag_slot(&config, name)).cloned();
        if let Some(tags) = saved("tags").and_then(|v| serde_json::from_str(&v).ok()) {
            state.tags = tags;
            state.tagged = saved("tagged").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
        }
        if let Some(spam) = saved("spam").and_then(|v| serde_json::from_str(&v).ok()) {
            state.spam = spam;
        }
        state.pinned = saved("pinned").map(|v| settings::chat_ids(&v)).unwrap_or_default();
        state.locked = saved("locked").map(|v| settings::chat_ids(&v)).unwrap_or_default();
        state.stars = saved("stars").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
        let mut sample = demo::Server::default();
        if config.demo && !config.data_dir.is_empty() {
            // Without them the letters of the names stand there.
            let _ = demo::pictures(&mut state, &mut sample, &config.data_dir);
        }
        let api = Mutex::new(ApiKey { id: config.api_id, hash: config.api_hash.clone() });
        let inner = Arc::new(Inner {
            api,
            config,
            listener,
            transport,
            td: Mutex::new(Td { client, run: 0, prefer_ipv6: false, restarting: false }),
            state: Mutex::new(state),
            supervisor: Mutex::default(),
            photos: Mutex::default(),
            due: Mutex::default(),
            shown_in: Mutex::default(),
            index: Mutex::default(),
            hunting: Mutex::default(),
            leaving: Mutex::default(),
            waiting: Mutex::default(),
            cache: Mutex::default(),
            prefs,
            front: AtomicBool::new(false),
            sample: Mutex::new(sample),
            network: Mutex::new(Network::Other),
            slow: AtomicBool::new(false),
            dark: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            started: Instant::now(),
            next_id: AtomicI64::new(1 << 40),
            tap: Mutex::default(),
            soon: Mutex::default(),
            art: Mutex::default(),
            thread: OnceLock::new(),
            job: Mutex::default(),
        });
        if inner.transport.is_some() {
            // A new client stays silent until it gets its first request.
            inner.send(json!({"@type": "getOption", "name": "version"}));
            let run = inner.clone();
            std::thread::Builder::new()
                .name("telelink-engine".into())
                .spawn(move || run.run())
                .expect("the system can start a thread");
        }
        Arc::new(Self { inner })
    }
}

/// Whether this network has a way to the newer addresses. Nothing is sent for it.
fn has_ipv6() -> bool {
    std::net::UdpSocket::bind("[::]:0").and_then(|s| s.connect("[2001:67c:4e8:f002::a]:443")).is_ok()
}

impl Inner {
    /// Secret chats know no quotes, and with one the message would not go out.
    fn unquoted(&self, chat_id: i64, how: &mut SendOptions) {
        if how.quote.is_some() && lock(&self.state).chats.get(&chat_id).is_some_and(|c| c.secret != 0) {
            how.quote = None;
        }
    }

    fn now(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    fn emit(&self, change: Change) {
        // Whatever the user does is answered at once. Only the engine's own thread saves up its news.
        if self.thread.get() == Some(&std::thread::current().id()) {
            if can_wait(&change) {
                let mut soon = lock(&self.soon);
                if !soon.contains(&change) {
                    soon.push(change);
                }
                return;
            }
            self.tell_all();
        }
        self.listener.changed(change);
    }

    fn tell_all(&self) {
        let all = std::mem::take(&mut *lock(&self.soon));
        all.into_iter().for_each(|c| self.listener.changed(c));
    }

    fn keep_pref(&self, name: String, value: String) {
        self.keep_prefs(Prefs::from([(name, value)]));
    }

    fn keep_prefs(&self, new: Prefs) {
        let c = &self.config;
        let saved = {
            let mut prefs = lock(&self.prefs);
            prefs.extend(new);
            // Still held, so two accounts never write the file at the same time. Tests have no folder or key.
            if c.data_dir.is_empty() || c.key.is_empty() { Ok(()) } else { vault::save(&c.data_dir, &c.key, &prefs) }
        };
        if let Err(e) = saved {
            self.emit(Change::Problem { text: format!("The setting could not be saved: {e}") });
        }
    }

    fn send(&self, mut request: Value) {
        if let Some(t) = &self.transport {
            let (client, run) = { let td = lock(&self.td); (td.client, td.run) };
            if run > 0 {
                // A number from before the restart means nothing to TDLib now, or worse, another file.
                each_file(&mut request, &|id| if id >> 32 == run { id & 0xFFFF_FFFF } else { 0 });
            }
            t.send(client, &request);
        }
    }

    /// Sends a request whose error should reach the user.
    /// Pins a chat on this device, after Telegram had no place for it.
    fn pin_here(&self, chat_id: i64, why: &str) {
        let full = why.is_empty() || why.to_lowercase().contains("maximum number of pinned") || why == "PINNED_DIALOGS_TOO_MUCH";
        let text = {
            let mut s = lock(&self.state);
            let Some(c) = s.chats.get(&chat_id) else { return };
            let archived = c.order == 0 && c.archive_order != 0;
            let count = s.pinned.len() + s.chats.values().filter(|c| c.pinned && c.order != 0).count();
            if !full {
                Some(explain(why))
            } else if archived {
                Some("Take this chat out of the archive first.".into())
            } else if count >= PINNED_MOST {
                Some(format!("You can pin up to {PINNED_MOST} chats. Unpin one first."))
            } else {
                s.pinned.push(chat_id);
                None
            }
        };
        match text {
            Some(text) => self.emit(Change::Problem { text }),
            None => self.keep_pinned(),
        }
    }

    fn keep_pinned(&self) {
        let all = lock(&self.state).pinned.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        self.keep_pref(tag_slot(&self.config, "pinned"), all);
        self.emit(Change::Chats);
    }

    fn ask(&self, about: &str, mut request: Value) {
        request["@extra"] = json!({"about": about});
        self.send(request);
    }

    /// Sends a request and runs `then` with its answer, on the engine's thread.
    fn call(&self, mut request: Value, then: impl FnOnce(&Inner, &Value) + Send + 'static) {
        if self.config.demo {
            let v = lock(&self.sample).answer(&request);
            return then(self, &v);
        }
        if self.transport.is_none() {
            return then(self, &json!({"@type": "error", "code": 500, "message": "TDLib is not running"}));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) as u64;
        request["@extra"] = json!({"id": id});
        lock(&self.waiting).insert(id, Box::new(then));
        self.send(request);
    }

    fn fetch_page(&self, page: &str) {
        for (name, mut request) in settings::needs(page) {
            for key in ["user_id", "creator_user_id"] {
                if request[key] == 0 {
                    request[key] = json!(lock(&self.state).me);
                }
            }
            self.call(request, move |me, v| {
                me.fetch_faces(v);
                // A page that failed to load shows its defaults instead of loading for ever.
                lock(&me.cache).insert(name, v.clone());
                me.emit(Change::Settings);
            });
        }
        self.emit(Change::Settings);
    }

    fn download(&self, file: i64, priority: i32) {
        self.send(json!({
            "@type": "downloadFile", "file_id": file, "priority": priority, "offset": 0, "limit": 0, "synchronous": false
        }));
    }

    /// Without the spam tags when the user does not want them.
    fn shown(&self, mut rows: Vec<ChatRow>) -> Vec<ChatRow> {
        if settings::pref(&lock(&self.prefs), "spam-tags") != "1" {
            rows.iter_mut().for_each(|r| r.spam = false);
        }
        rows
    }

    fn load_contacts(&self) {
        self.call(json!({"@type": "getContacts"}), |me, v| {
            let ids = v["user_ids"].as_array().into_iter().flatten().map(int).collect();
            lock(&me.state).contacts = ids;
            me.emit(Change::Chats);
        });
    }

    fn load_wallpapers(&self) {
        for dark in [false, true] {
            self.call(json!({"@type": "getInstalledBackgrounds", "for_dark_theme": dark}), |me, v| {
                me.absorb(v, WALLPAPER);
                let mut wanted = Vec::new();
                {
                    let used: Vec<_> = lock(&me.prefs).iter().filter(|(k, _)| k.starts_with("wallpaper")).map(|(_, v)| v.clone()).collect();
                    let mut s = lock(&me.state);
                    for w in v["backgrounds"].as_array().into_iter().flatten().filter_map(wallpaper::parse) {
                        if used.contains(&w.id) {
                            wanted.push(w.file);
                        }
                        match s.walls.iter_mut().find(|old| old.id == w.id) {
                            Some(old) => *old = w,
                            None => s.walls.push(w),
                        }
                    }
                    wanted.retain(|f| s.files.get(f).is_some_and(|f| f.path.is_none() && !f.active));
                }
                wanted.into_iter().for_each(|f| me.download(f, 16));
                me.emit(Change::Wallpapers);
            });
        }
    }

    /// Two accounts can be in the same chat and give it different wallpapers.
    fn place(&self, place: &str) -> String {
        match self.config.account {
            n if n > 0 && place.parse::<i64>().is_ok() => format!("a{n}/{place}"),
            _ => place.into(),
        }
    }

    fn wallpaper(&self, place: &str) -> Wallpaper {
        let (own, all) = {
            let prefs = lock(&self.prefs);
            (wallpaper::picked(&prefs, &self.place(place)), settings::pref(&prefs, "wallpaper"))
        };
        let from_chat = || lock(&self.state).chat_walls.get(&place.parse().ok()?).cloned();
        let w = match own {
            Some(id) => self.known_wallpaper(id),
            None if place == "home" => return Wallpaper::default(),
            None => from_chat().unwrap_or_else(|| self.known_wallpaper(all)),
        };
        self.on_disk(w)
    }

    /// Finds the picture of one of Telegram's wallpapers on this device.
    fn on_disk(&self, mut w: Wallpaper) -> Wallpaper {
        if w.id.starts_with("tg:") {
            w = located(&lock(&self.state), &w);
            w.path = wallpaper::keep(&self.config.data_dir, &w, w.path.as_deref());
        }
        w
    }

    fn known_wallpaper(&self, id: String) -> Wallpaper {
        if let Some(path) = id.strip_prefix("file:") {
            return Wallpaper { path: Some(path.into()), id, ..Default::default() };
        }
        if let Some(w) = lock(&self.state).walls.iter().find(|w| w.id == id) {
            return w.clone();
        }
        let saved = lock(&self.prefs).get(&format!("wall/{id}")).and_then(|v| serde_json::from_str::<Wallpaper>(v).ok());
        // The file numbers were those of an earlier start.
        saved.map_or(Wallpaper { id, ..Default::default() }, |w| Wallpaper { file: 0, thumb_file: 0, ..w })
    }

    /// What another Telegram app set for one chat.
    fn chat_wallpaper(&self, chat_id: i64, v: &Value) {
        let w = wallpaper::parse(&v["background"]);
        self.absorb(v, WALLPAPER);
        let file = w.as_ref().map_or(0, |w| w.file);
        let (open, have) = {
            let mut s = lock(&self.state);
            match w {
                Some(w) => s.chat_walls.insert(chat_id, w),
                None => s.chat_walls.remove(&chat_id),
            };
            (s.open == Some(chat_id), s.files.get(&file).is_none_or(|f| f.path.is_some() || f.active))
        };
        if open && !have {
            self.download(file, 16);
        }
    }

    fn load_stickers(&self) {
        self.call(json!({"@type": "getRecentStickers", "is_attached": false}), |me, v| {
            me.absorb(v, 0);
            lock(&me.state).stickers.recent = sticker_list(v);
            me.emit(Change::Stickers);
        });
        self.call(json!({"@type": "getFavoriteStickers"}), |me, v| {
            me.absorb(v, 0);
            lock(&me.state).stickers.favourites = sticker_list(v);
            me.emit(Change::Stickers);
        });
        let sets = json!({"@type": "getInstalledStickerSets", "sticker_type": {"@type": "stickerTypeRegular"}});
        self.call(sets, |me, v| {
            if kind(v) == "error" {
                return;
            }
            {
                let mut s = lock(&me.state);
                let mut old = std::mem::take(&mut s.stickers.sets);
                s.stickers.sets = v["sets"].as_array().into_iter().flatten().map(|v| {
                    let id = int(&v["id"]);
                    let known = old.iter_mut().find(|o| o.id == id).map(|o| std::mem::take(&mut o.stickers));
                    StickerSet { stickers: known.unwrap_or_default(), installed: true, ..stickers::pack(v) }
                }).collect();
            }
            me.emit(Change::Stickers);
        });
    }

    /// Telegram's terms require channels to show their sponsored message.
    fn load_ad(&self, chat_id: i64) {
        self.call(json!({"@type": "getChatSponsoredMessages", "chat_id": chat_id}), move |me, v| {
            let Some(ad) = v["messages"].as_array().and_then(|a| a.first()) else { return };
            let row = Ad {
                message_id: int(&ad["message_id"]),
                title: text(&ad["title"]),
                text: parse::summary(&parse::content(&ad["content"])),
                button: text(&ad["button_text"]),
                url: crate::safe_link(text(&ad["sponsor"]["url"])).unwrap_or_default(),
            };
            lock(&me.state).ads.insert(chat_id, row);
            me.emit(Change::Messages { chat_id });
        });
    }

    /// Remembers every file mentioned in `v` and where it is shown.
    fn absorb(&self, v: &Value, chat_id: i64) {
        let mut found = Vec::new();
        files_in(v, &mut found);
        let mut s = lock(&self.state);
        let mut shown = lock(&self.shown_in);
        for (id, file) in found {
            s.files.insert(id, file);
            shown.insert(id, chat_id);
        }
    }

    /// Who runs a group, for the small word next to their names.
    fn load_admins(&self, chat_id: i64) {
        if lock(&self.state).chats.get(&chat_id).is_none_or(|c| c.kind != Some(ChatKind::Group)) {
            return;
        }
        self.call(json!({"@type": "getChatAdministrators", "chat_id": chat_id}), move |me, v| {
            let Some(all) = v["administrators"].as_array() else { return };
            let roles = all.iter().map(|a| {
                let own = text(&a["custom_title"]);
                (int(&a["user_id"]), if !own.is_empty() { own } else if a["is_owner"] == true { "owner".into() } else { "admin".into() })
            });
            lock(&me.state).admins.insert(chat_id, roles.collect());
            me.emit(Change::Messages { chat_id });
        });
    }

    /// Downloads what the open chat shows, and looks up the messages it quotes.
    fn complete(&self, chat_id: i64) {
        let (mut files, mut quotes) = (Vec::new(), Vec::new());
        {
            let prefs = lock(&self.prefs).clone();
            let mobile = *lock(&self.network) == Network::Mobile;
            let s = lock(&self.state);
            if s.open != Some(chat_id) {
                return;
            }
            let Some(scope) = s.chats.get(&chat_id).map(|c| s.kind(c)) else { return };
            let may = |what: &str, size: i64| settings::downloads(&prefs, scope, chat_id, what, size, mobile);
            if scope == ChatKind::Group {
                let senders: std::collections::HashSet<i64> = s.messages.get(&chat_id).into_iter().flat_map(|m| m.values()).filter(|m| !m.outgoing).map(|m| m.sender_id).collect();
                files.extend(senders.iter().filter_map(|u| s.users.get(u)).map(|u| u.photo_file).filter(|f| *f != 0 && s.files.get(f).is_some_and(|f| f.path.is_none() && !f.active)));
            }
            let missing = |id: i64| id != 0 && s.files.get(&id).is_some_and(|f| f.path.is_none() && !f.active);
            for m in s.messages.get(&chat_id).into_iter().flat_map(|m| m.values()) {
                if let Some(media) = &m.media {
                    if missing(media.thumb_file) {
                        files.push(media.thumb_file);
                    }
                    let size = s.files.get(&media.file).map_or(media.size, |f| f.size);
                    let wanted = match m.body {
                        Body::Photo => may("photos", 0),
                        Body::Voice | Body::Sticker | Body::Emoji => true,
                        Body::Video | Body::VideoNote | Body::Gif => may("videos", size),
                        _ => may("files", size),
                    };
                    if wanted && missing(media.file) {
                        files.push(media.file);
                    }
                }
                if let Some(r) = m.reply.as_ref().filter(|r| r.text.is_empty() && r.message_id != 0) {
                    quotes.push(r.message_id);
                }
            }
        }
        for id in files {
            if let Some(f) = lock(&self.state).files.get_mut(&id) {
                f.active = true;
            }
            self.download(id, 16);
        }
        quotes.sort_unstable();
        quotes.dedup();
        for id in quotes {
            self.call(json!({"@type": "getMessage", "chat_id": chat_id, "message_id": id}), move |me, v| {
                let mut s = lock(&me.state);
                let (who, said) = if kind(v) == "error" {
                    (String::new(), "Deleted message".to_owned())
                } else {
                    (sender(&s, v), parse::summary(&parse::content(&v["content"])))
                };
                for m in s.messages.get_mut(&chat_id).into_iter().flat_map(|m| m.values_mut()) {
                    if let Some(r) = m.reply.as_mut().filter(|r| r.message_id == id) {
                        (r.sender, r.text) = (who.clone(), said.clone());
                    }
                }
                drop(s);
                me.emit(Change::Messages { chat_id });
            });
        }
    }

    fn on_call(&self, v: &Value) {
        let stage = parse::live_call(&v["state"]);
        let user_id = int(&v["user_id"]);
        {
            let mut s = lock(&self.state);
            let stage = match stage {
                CallStage::Waiting { .. } if v["is_outgoing"] != true => CallStage::Incoming,
                other => other,
            };
            s.call = Some(LiveCall {
                id: int(&v["id"]) as i32,
                user_id,
                name: s.users.get(&user_id).map(|u| u.name.clone()).unwrap_or_default(),
                avatar: s.chats.get(&user_id).and_then(|c| c.avatar.clone()),
                outgoing: v["is_outgoing"] == true,
                video: v["is_video"] == true,
                stage,
                emoji: v["state"]["emojis"].as_array().into_iter().flatten().map(text).collect(),
            });
        }
        self.emit(Change::Call);
    }

    fn on_notifications(&self, v: &Value) {
        let chat_id = int(&v["chat_id"]);
        if kind(&v["type"]) == "notificationGroupTypeCalls" {
            return;
        }
        if int(&v["total_count"]) == 0 {
            return self.emit(Change::Unnotify { chat_id });
        }
        for n in v["added_notifications"].as_array().into_iter().flatten() {
            let m = &n["type"]["message"];
            if kind(&n["type"]) != "notificationTypeNewMessage" || m["is_outgoing"] == true {
                continue;
            }
            let mut missing = [0; 2];
            let change = {
                let s = lock(&self.state);
                let Some(chat) = s.row(chat_id) else { continue };
                // A locked chat does not show who is in it.
                let (photo, face) = if chat.locked { (None, None) } else { faces(&s, chat_id, &m["sender_id"], &mut missing) };
                Change::Notify {
                    who: sender_id(&m["sender_id"]),
                    photo,
                    face,
                    chat_id,
                    message_id: int(&m["id"]),
                    title: chat.title,
                    sender: if chat.kind == ChatKind::Group { sender(&s, m) } else { String::new() },
                    text: if n["type"]["show_preview"] == true && !chat.locked {
                        covered(&safe(m))
                    } else {
                        "New message".into()
                    },
                    silent: n["is_silent"] == true || int(&v["notification_sound_id"]) == 0,
                }
            };
            self.emit(change);
            // It does not wait for a picture. That is added when it is here.
            for file in missing.into_iter().filter(|f| *f != 0) {
                {
                    let mut due = lock(&self.due);
                    due.push((file, chat_id, int(&m["id"]), m["sender_id"].clone()));
                    // Pictures that never come must not pile up.
                    let old = due.len().saturating_sub(MOST_DUE);
                    due.drain(..old);
                }
                self.fetch(file, 20);
            }
        }
    }

    /// Hands a picture that has just arrived to the notifications that came without it.
    fn pictured(&self, file: i64) {
        let ready: Vec<_> = {
            let mut due = lock(&self.due);
            if !due.iter().any(|d| d.0 == file) || lock(&self.state).files.get(&file).is_none_or(|f| f.path.is_none()) {
                return;
            }
            due.extract_if(.., |d| d.0 == file).collect()
        };
        for (_, chat_id, message_id, who) in ready {
            let (photo, face) = {
                let s = lock(&self.state);
                if s.locked.contains(&chat_id) {
                    continue;
                }
                faces(&s, chat_id, &who, &mut [0; 2])
            };
            self.emit(Change::NotifyPhoto { chat_id, message_id, photo, face });
        }
    }

    fn option(&self, name: &str, value: Value) {
        self.send(json!({"@type": "setOption", "name": name, "value": value}));
    }

    /// Runs something later without holding the engine alive.
    fn after(self: &Arc<Self>, seconds: u64, what: impl FnOnce(&Arc<Self>) + Send + 'static) {
        let me = Arc::downgrade(self);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds));
            if let Some(me) = me.upgrade() {
                what(&me);
            }
        });
    }

    /// Rings this device only, to see that calls get through.
    fn try_call(self: &Arc<Self>) {
        // TDLib never uses negative numbers for calls.
        let id = -1 - self.next_id.fetch_add(1, Ordering::Relaxed) as i32;
        self.after(5, move |me| {
            {
                let mut s = lock(&me.state);
                if s.call.as_ref().is_some_and(|c| !matches!(c.stage, CallStage::Ended { .. })) {
                    return;
                }
                s.call = Some(LiveCall {
                    id, user_id: 0, name: "Test call".into(), avatar: None, outgoing: false, video: false,
                    stage: CallStage::Incoming, emoji: vec![],
                });
            }
            me.emit(Change::Call);
            me.after(30, move |me| {
                if lock(&me.state).call.as_ref().is_some_and(|c| c.id == id && c.stage == CallStage::Incoming) {
                    me.set_try_call(id, CallStage::Ended { reason: "Not answered".into() });
                }
            });
        });
    }

    fn set_try_call(&self, id: i32, stage: CallStage) {
        {
            let mut s = lock(&self.state);
            match s.call.as_mut().filter(|c| c.id == id && !matches!(c.stage, CallStage::Ended { .. })) {
                Some(c) => c.stage = stage,
                None => return,
            }
        }
        self.emit(Change::Call);
    }

    fn history(&self, chat_id: i64, from: i64, only_local: bool) {
        let extra = json!({"about": "history", "chat": chat_id, "from": from, "local": only_local});
        self.read(chat_id, from, 0, only_local, extra);
    }

    /// Asks for a part of what the chat shows: all of it, one topic or the comments under a post.
    fn read(&self, chat_id: i64, from: i64, offset: i64, only_local: bool, mut extra: Value) {
        let thread = lock(&self.state).threads.get(&chat_id).cloned();
        let mut r = json!({"@type": "getChatHistory", "chat_id": chat_id, "from_message_id": from, "offset": offset, "limit": 50});
        match thread {
            None => r["only_local"] = json!(only_local),
            // These have no local part of their own, and one answer is enough.
            Some(_) if only_local => return,
            Some(t) => {
                extra["thread"] = json!(t.id);
                if t.comments {
                    (r["@type"], r["message_id"]) = (json!("getMessageThreadHistory"), json!(t.id));
                } else {
                    (r["@type"], r["forum_topic_id"]) = (json!("getForumTopicHistory"), json!(t.id));
                }
            }
        }
        r["@extra"] = extra;
        self.send(r);
    }

    fn load_chats(&self) {
        self.send(json!({
            "@type": "loadChats", "chat_list": {"@type": "chatListMain"}, "limit": 100,
            "@extra": {"about": "chats"}
        }));
    }

    /// Telegram tells nothing about archived chats unless it is asked for them.
    fn load_archive(&self) {
        self.send(json!({
            "@type": "loadChats", "chat_list": {"@type": "chatListArchive"}, "limit": 100,
            "@extra": {"about": "archive"}
        }));
    }

    fn run(&self) {
        let _ = self.thread.set(std::thread::current().id());
        let mut since = None;
        let mut clock = SystemTime::now();
        while !self.stop.load(Ordering::Relaxed) {
            let wait = if since.is_some() { 0.015 } else { 0.25 };
            let update = self.transport.as_ref().and_then(|t| t.receive(wait));
            if let Some(update) = &update {
                self.handle(update);
            }
            if !lock(&self.soon).is_empty() && (update.is_none() || since.get_or_insert_with(Instant::now).elapsed() >= CALM) {
                since = None;
                self.tell_all();
            }
            // The usual clock stands still while a computer sleeps, this one does not.
            let slept = clock.elapsed().is_ok_and(|t| slept(t.as_millis() as u64, cfg!(target_os = "android")));
            clock = SystemTime::now();
            let (action, slow) = {
                let now = self.now();
                let mut s = lock(&self.supervisor);
                (if slept { s.woke(now) } else { s.tick(now) }, s.slow(now))
            };
            if self.slow.swap(slow, Ordering::Relaxed) != slow {
                self.emit(Change::Link);
            }
            self.act(action);
            self.setup_step();
            self.fetch_art();
        }
    }

    /// With this on, TDLib tries nothing but the newer addresses. It also remembers it after the program has ended.
    fn choose_addresses(&self) {
        let v6 = lock(&self.td).prefer_ipv6;
        self.option("prefer_ipv6", json!({"@type": "optionValueBoolean", "value": v6}));
    }

    fn act(&self, action: Option<Action>) {
        let Some(action) = action else { return };
        match action {
            Action::Reopen => {}
            Action::SwitchIp => {
                {
                    let mut td = lock(&self.td);
                    td.prefer_ipv6 = !td.prefer_ipv6 && has_ipv6();
                }
                self.choose_addresses();
            }
            Action::Restart => {
                lock(&self.td).restarting = true;
                self.send(json!({"@type": "close"}));
                return;
            }
        }
        // TDLib reopens every connection on this call, even when the type has not changed.
        self.send(json!({"@type": "setNetworkType", "type": {"@type": "networkTypeOther"}}));
    }

    fn handle(&self, v: &Value) {
        let (client, run) = { let td = lock(&self.td); (td.client, td.run) };
        if v["@client_id"].as_i64().is_some_and(|c| c != client as i64) {
            return;
        }
        if run == 0 {
            return self.take(v);
        }
        let mut v = v.clone();
        each_file(&mut v, &|id| if id > 0 { run << 32 | id } else { id });
        self.take(&v);
    }

    /// Everything TDLib says, with file numbers that are never used twice.
    fn take(&self, v: &Value) {
        if let Some(id) = v["@extra"]["id"].as_u64() {
            let then = lock(&self.waiting).remove(&id);
            if let Some(then) = then {
                then(self, v);
            }
            return;
        }
        let tap = lock(&self.tap).clone();
        if let Some(tap) = tap {
            tap(v);
        }
        if kind(v) == "updateMessageSendFailed" {
            self.send_failed(v);
        }
        let change = match kind(v) {
            "updateAuthorizationState" => return self.on_login(&v["authorization_state"]),
            "updateConnectionState" => return self.on_link(&v["state"]),
            "error" => return self.on_error(v),
            "messages" => self.on_history(v),
            "foundMessages" => self.on_calls(v),
            "updateFile" => {
                let change = self.on_file(&v["file"]);
                if v["file"]["remote"]["is_uploading_active"] == true {
                    self.still_leaving();
                }
                self.arrived(int(&v["file"]["id"]));
                self.pictured(int(&v["file"]["id"]));
                change
            }
            "updateCall" => return self.on_call(&v["call"]),
            "updateNewCallSignalingData" => Some(Change::CallSignal {
                call_id: int(&v["call_id"]) as i32,
                data: parse::bytes(&v["data"]),
            }),
            "updateEmojiChatThemes" => {
                self.absorb(v, WALLPAPER);
                lock(&self.state).themes = v["chat_themes"].as_array().cloned().unwrap_or_default();
                self.wanted_theme();
                Some(Change::Wallpapers)
            }
            "updateNotificationGroup" => return self.on_notifications(v),
            "updateInstalledStickerSets" | "updateRecentStickers" | "updateFavoriteStickers" => {
                // Before the panel was opened once there is nothing to refresh.
                let (loaded, all) = { let s = lock(&self.state); (s.stickers != StickerShelf::default(), !s.all_stickers.is_empty()) };
                if loaded {
                    self.load_stickers();
                }
                if all && kind(v) == "updateInstalledStickerSets" {
                    self.load_all_stickers();
                }
                return;
            }
            "updateSavedAnimations" => {
                let loaded = !lock(&self.state).gifs.saved.is_empty();
                if loaded {
                    self.load_gifs();
                }
                return;
            }
            "updateAnimatedEmojiMessageClicked" => {
                self.absorb(v, 0);
                self.when_here(parse::sticker(&v["sticker"]), int(&v["chat_id"]), int(&v["message_id"]), String::new(), false);
                None
            }
            "updateAccentColors" => {
                let own = |c: &Value| (int(&c["id"]) as i32, int(&c["built_in_accent_color_id"]) as i32);
                lock(&self.state).accents = v["colors"].as_array().into_iter().flatten().map(own).collect();
                None
            }
            "updateAvailableMessageEffects" => {
                self.effects_known(v);
                None
            }
            "updateMessageUnreadReactions" => {
                self.reacted(v);
                self.on_update(v)
            }
            "updateDefaultReactionType" => {
                lock(&self.cache).insert("reaction".into(), v["reaction_type"].clone());
                Some(Change::Settings)
            }
            "updateDeleteMessages" if v["is_permanent"] == true => {
                for id in v["message_ids"].as_array().into_iter().flatten() {
                    lock(&self.index).forget(int(&v["chat_id"]), int(id));
                }
                self.on_update(v)
            }
            "updateNewMessage" | "updateMessageContent" => {
                let of = if v["message"].is_null() { v } else { &v["message"] };
                let chat_id = int(&of["chat_id"]);
                self.absorb(v, chat_id);
                let change = self.on_update(v);
                self.complete(chat_id);
                if v["message"].is_object() {
                    self.greet(chat_id, int(&of["id"]));
                }
                change
            }
            "updateUserFullInfo" | "updateBasicGroupFullInfo" | "updateSupergroupFullInfo" => return self.on_full_info(v),
            "updateNewChat" => self.on_chat(&v["chat"]),
            "ok" if v["@extra"]["about"] == "chats" => {
                self.load_chats();
                None
            }
            "ok" if v["@extra"]["about"] == "archive" => {
                self.load_archive();
                None
            }
            "updateChatAction" => {
                let change = self.on_update(v);
                self.busy_faces(int(&v["chat_id"]));
                change
            }
            _ => self.on_update(v),
        };
        if let Some(change) = change {
            self.emit(change);
        }
    }

    fn on_login(&self, v: &Value) {
        let login = match kind(v) {
            "authorizationStateWaitTdlibParameters" => {
                // Without these TDLib does not report notifications at all.
                for (name, n) in [("notification_group_count_max", 20), ("notification_group_size_max", 10)] {
                    self.option(name, json!({"@type": "optionValueInteger", "value": n}));
                }
                self.choose_addresses();
                let (c, api) = (&self.config, lock(&self.api).clone());
                self.ask("login", json!({
                    "@type": "setTdlibParameters", "use_test_dc": false,
                    "database_directory": if c.account == 0 { c.data_dir.clone() } else { format!("{}-{}", c.data_dir, c.account + 1) }, "files_directory": "", "database_encryption_key": c.key,
                    "use_file_database": true, "use_chat_info_database": true, "use_message_database": true,
                    "use_secret_chats": true, "api_id": api.id, "api_hash": api.hash,
                    "system_language_code": "en", "device_model": c.device, "system_version": c.system,
                    "application_version": c.version
                }));
                // Restarting the engine must not send the user back to a loading screen.
                if lock(&self.state).login == Some(Login::Ready) {
                    return;
                }
                Login::Starting
            }
            "authorizationStateWaitPhoneNumber" => Login::Phone,
            "authorizationStateWaitCode" => Login::Code { sent_to: code_place(&v["code_info"]["type"]).into() },
            "authorizationStateWaitPassword" => Login::Password { hint: text(&v["password_hint"]) },
            "authorizationStateReady" => {
                if lock(&self.td).run > 0 {
                    self.renew();
                }
                self.send(json!({"@type": "getMe", "@extra": {"about": "me"}}));
                self.setup_begin();
                self.load_chats();
                self.load_contacts();
                self.call(json!({"@type": "getCountryCode"}), |me, v| lock(&me.state).home = text(&v["text"]));
                let markdown = settings::pref(&lock(&self.prefs), "markdown") == "1";
                self.option("always_parse_markdown", json!({"@type": "optionValueBoolean", "value": markdown}));
                self.send(json!({"@type": "searchCallMessages", "offset": "", "limit": 50, "only_missed": false}));
                if lock(&self.prefs).iter().any(|(k, v)| k.starts_with("wallpaper") && v.starts_with("tg:")) {
                    self.load_wallpapers();
                }
                Login::Ready
            }
            "authorizationStateClosed" => return self.on_closed(),
            "authorizationStateLoggingOut" => {
                *lock(&self.index) = Default::default();
                self.setup_forget();
                Login::LoggedOut
            }
            "authorizationStateClosing" => return,
            "authorizationStateWaitRegistration" => Login::Unsupported {
                reason: "This number has no Telegram account yet. Create one in the official app first.".into(),
            },
            "authorizationStateWaitPremiumPurchase" => Login::Unsupported {
                reason: "Telegram only sends a code to this number through its official app.".into(),
            },
            "authorizationStateWaitEmailAddress" => Login::Email,
            "authorizationStateWaitEmailCode" => {
                Login::EmailCode { sent_to: text(&v["code_info"]["email_address_pattern"]) }
            }
            "authorizationStateWaitOtherDeviceConfirmation" => Login::Qr { link: text(&v["link"]) },
            _ => return,
        };
        lock(&self.state).login = Some(login);
        self.emit(Change::Login);
    }

    fn on_closed(&self) {
        let Some(t) = &self.transport else { return };
        if self.stop.load(Ordering::Relaxed) {
            return;
        }
        let restart = {
            let mut td = lock(&self.td);
            let was = std::mem::take(&mut td.restarting);
            td.client = t.new_client();
            td.run += was as i64;
            was
        };
        if !restart {
            // Logged out: nothing of the old account may stay in memory.
            *lock(&self.state) = State::default();
            lock(&self.photos).clear();
            lock(&self.shown_in).clear();
            lock(&self.cache).clear();
            self.emit(Change::Chats);
        } else {
            self.forget_files();
        }
        // The old client will never answer these.
        let lost = std::mem::take(&mut *lock(&self.waiting));
        for then in lost.into_values() {
            then(self, &json!({"@type": "error", "code": 500, "message": "The connection was restarted"}));
        }
        self.send(json!({"@type": "getOption", "name": "version"}));
        let front = self.front.load(Ordering::Relaxed);
        self.option("online", json!({"@type": "optionValueBoolean", "value": front}));
    }

    /// After a restart nothing can be fetched or sent under the old file numbers. What is on this device stays in sight.
    fn forget_files(&self) {
        let mut s = lock(&self.state);
        let open = s.open;
        // Other chats are read again when they are opened.
        s.messages.retain(|chat, _| Some(*chat) == open);
        s.apart.retain(|chat| Some(*chat) == open);
        s.stickers.sets.iter_mut().for_each(|p| p.stickers.clear());
        s.emoji_sets.iter_mut().for_each(|p| p.stickers.clear());
        s.sticker_packs.clear();
        s.sticker_search = Default::default();
        (s.gifs.found, s.gifs.words) = (vec![], String::new());
        drop(s);
        self.forget_art();
    }

    /// Asks once more for what was in sight when the engine restarted, now under its new file numbers.
    fn renew(&self) {
        let (open, ids, whole, stickers, all, emoji, gifs, walls, pictures) = {
            let s = lock(&self.state);
            let ids: Vec<i64> = s.open.and_then(|c| s.messages.get(&c)).into_iter().flat_map(|m| m.keys().copied()).collect();
            let whole = s.open.is_some_and(|c| !s.apart.contains(&c));
            (s.open, ids, whole, s.stickers != StickerShelf::default(), !s.all_stickers.is_empty(), !s.emoji_sets.is_empty(), !s.gifs.saved.is_empty(), !s.walls.is_empty(), (!s.pictures.1.is_empty()).then_some(s.pictures.0))
        };
        if let Some(chat_id) = open {
            self.send(json!({"@type": "openChat", "chat_id": chat_id}));
            for some in ids.chunks(100) {
                self.call(json!({"@type": "getMessages", "chat_id": chat_id, "message_ids": some}), move |me, v| {
                    me.take_history(v, chat_id);
                    me.complete(chat_id);
                    me.emit(Change::Messages { chat_id });
                });
            }
            if whole {
                self.history(chat_id, 0, false);
            }
            self.load_pins(chat_id);
        }
        if stickers {
            self.load_stickers();
        }
        if all {
            self.load_all_stickers();
        }
        if emoji {
            self.load_emoji_shelf();
        }
        if gifs {
            self.load_gifs();
        }
        if walls {
            self.load_wallpapers();
        }
        if let Some(chat_id) = pictures {
            self.load_pictures(chat_id);
        }
        self.emit(Change::Stickers);
    }

    fn on_link(&self, v: &Value) {
        let link = match kind(v) {
            "connectionStateReady" => Link::Ready,
            "connectionStateUpdating" => Link::Updating,
            "connectionStateWaitingForNetwork" => Link::Offline,
            _ => Link::Connecting,
        };
        let open = {
            let mut s = lock(&self.state);
            let back = link == Link::Ready && s.link.replace(link).is_some_and(|l| l != Link::Ready);
            s.link = Some(link);
            s.open.filter(|_| back)
        };
        // What came in while there was no connection may have left a gap in the chat on the screen.
        if let Some(chat_id) = open.filter(|_| !self.config.demo) {
            self.history(chat_id, 0, false);
        }
        lock(&self.supervisor).link(self.now(), link);
        self.emit(Change::Link);
    }

    fn on_error(&self, v: &Value) {
        let about = v["@extra"]["about"].as_str().unwrap_or_default();
        if about == "chats" {
            // This is how TDLib says that there are no more.
            self.load_archive();
            return self.setup_chats_done();
        }
        if !matches!(about, "login" | "send" | "call") {
            return;
        }
        self.emit(Change::Problem { text: explain(&text(&v["message"])) });
    }

    fn on_chat(&self, v: &Value) -> Option<Change> {
        let id = int(&v["id"]);
        if v["background"].is_object() {
            self.chat_wallpaper(id, &v["background"]);
        }
        let t = &v["type"];
        let photo = int(&v["photo"]["small"]["id"]);
        {
            let mut s = lock(&self.state);
            let (preview, time) = last(&s, &v["last_message"]);
            let own = last_own(&v["last_message"]);
            let c = s.chats.entry(id).or_default();
            c.title = text(&v["title"]);
            c.kind = Some(match kind(t) {
                "chatTypeBasicGroup" => ChatKind::Group,
                "chatTypeSupergroup" if t["is_channel"] == true => ChatKind::Channel,
                "chatTypeSupergroup" => ChatKind::Group,
                _ => ChatKind::Person,
            });
            c.user_id = int(&t["user_id"]);
            c.supergroup = int(&t["supergroup_id"]);
            c.secret = int(&t["secret_chat_id"]) as i32;
            c.protected = v["has_protected_content"] == true;
            c.timer = int(&v["message_auto_delete_time"]) as i32;
            c.unread = int(&v["unread_count"]).max(0) as u32;
            c.read_outbox = int(&v["last_read_outbox_message_id"]);
            c.muted = int(&v["notification_settings"]["mute_for"]) > 0;
            c.mentions = int(&v["unread_mention_count"]).max(0) as u32;
            c.hearts = int(&v["unread_reaction_count"]).max(0) as u32;
            c.waiting = int(&v["pending_join_requests"]["total_count"]).max(0) as u32;
            c.scheduled = v["has_scheduled_messages"] == true;
            c.stranger = spam::stranger(&v["action_bar"]);
            c.marked = v["is_marked_as_spam"] == true;
            c.pitch = c.pitch.max(pitch(&v["last_message"]));
            if time > 0 {
                (c.preview, c.time, c.last_own) = (preview, time, own);
            }
            c.draft = draft(&v["draft_message"]);
            c.status = parse::status_emoji(&v["emoji_status"]);
            c.photo_file = photo;
            positions(c, &v["positions"]);
        }
        self.on_photo(id, &v["photo"]["small"]);
        Some(Change::Chats)
    }

    fn on_photo(&self, chat_id: i64, file: &Value) {
        let id = int(&file["id"]);
        if let Some(c) = lock(&self.state).chats.get_mut(&chat_id) {
            c.photo_file = id;
        }
        if id == 0 {
            return;
        }
        lock(&self.photos).insert(id, chat_id);
        if file["local"]["is_downloading_completed"] == true {
            self.on_file(file);
        } else {
            self.send(json!({
                "@type": "downloadFile", "file_id": id, "priority": 1, "offset": 0, "limit": 0, "synchronous": false
            }));
        }
    }

    fn on_file(&self, v: &Value) -> Option<Change> {
        let id = int(&v["id"]);
        let new = file(v);
        let shown = lock(&self.shown_in).get(&id).copied();
        let mut s = lock(&self.state);
        let old = s.files.insert(id, new.clone());
        if let (Some(chat), Some(path)) = (lock(&self.photos).get(&id), &new.path) {
            s.chats.get_mut(chat)?.avatar = Some(path.clone());
            return Some(Change::Chats);
        }
        if new.path.is_some() && s.face_files.contains_key(&id) {
            return s.open.map(|chat_id| Change::Messages { chat_id });
        }
        // Progress is reported in steps of a tenth, so a fast download does not redraw the chat all the time.
        let tenth = |f: &FileRec| f.moved * 10 / f.size.max(1);
        let same = old.is_some_and(|o| o.path == new.path && o.active == new.active && tenth(&o) == tenth(&new));
        match shown? {
            _ if same => None,
            0 => new.path.map(|_| Change::Stickers),
            WALLPAPER => new.path.map(|_| Change::Wallpapers),
            PICTURE => new.path.map(|_| Change::Pictures),
            chat_id => {
                let shared = s.shared_of.is_some_and(|(open, _)| open == chat_id);
                // A listener may read the state at once, so it must be free by then.
                drop(s);
                if shared {
                    self.emit(Change::Shared);
                }
                Some(Change::Messages { chat_id })
            }
        }
    }

    fn on_history(&self, v: &Value) -> Option<Change> {
        if v["@extra"]["about"] != "history" {
            return None;
        }
        let chat_id = int(&v["@extra"]["chat"]);
        let (window, from) = (v["@extra"]["window"] == true, int(&v["@extra"]["from"]));
        {
            let mut s = lock(&self.state);
            // The answer may be for a topic that was left meanwhile.
            if int(&v["@extra"]["thread"]) != s.threads.get(&chat_id).map_or(0, |t| t.id) {
                return None;
            }
            // The newest messages must not land behind a part that stands by itself, nor the other way round.
            if s.apart.contains(&chat_id) != window && (window || from == 0 || v["@extra"]["newest"] == true) {
                return None;
            }
            if v["@extra"]["newer"] == true && !v["messages"].as_array()?.iter().any(|m| int(&m["id"]) > from) {
                s.apart.remove(&chat_id);
            }
        }
        self.take_history(v, chat_id);
        self.complete(chat_id);
        if !window {
            self.go_on(v, chat_id, from);
        }
        Some(Change::Messages { chat_id })
    }

    /// TDLib answers with fewer messages than asked for whenever it likes, often with only the newest one.
    /// So it is asked again until there is enough to fill the screen.
    fn go_on(&self, v: &Value, chat_id: i64, from: i64) {
        const ENOUGH: usize = 40;
        const MOST_STEPS: u64 = 12;
        let extra = &v["@extra"];
        let (local, step) = (extra["local"] == true, extra["step"].as_u64().unwrap_or(0) + 1);
        let ids = || v["messages"].as_array().into_iter().flatten().map(|m| int(&m["id"])).filter(|id| *id > 0);
        let got = extra["got"].as_u64().unwrap_or(0) as usize + ids().count();
        let Some(oldest) = ids().min().filter(|id| from == 0 || *id < from) else { return };
        if got < ENOUGH && step < MOST_STEPS {
            let extra = json!({"about": "history", "chat": chat_id, "from": oldest, "local": local, "got": got, "step": step, "newest": from == 0 || extra["newest"] == true});
            self.read(chat_id, oldest, 0, local, extra);
        }
    }

    fn take_history(&self, v: &Value, chat_id: i64) {
        self.absorb(v, chat_id);
        self.learn(v);
        let mut s = lock(&self.state);
        // One that was deleted meanwhile is null.
        for m in v["messages"].as_array().into_iter().flatten().filter(|m| !m.is_null()) {
            let row = message(&s, m);
            s.messages.entry(chat_id).or_default().insert(row.id, row);
        }
    }

    fn on_calls(&self, v: &Value) -> Option<Change> {
        let mut s = lock(&self.state);
        s.calls = v["messages"]
            .as_array()?
            .iter()
            .map(|m| {
                let chat_id = int(&m["chat_id"]);
                let chat = s.chats.get(&chat_id);
                let c = &m["content"];
                CallRow {
                    id: int(&m["id"]),
                    chat_id,
                    name: chat.map(|c| c.title.clone()).unwrap_or_default(),
                    time: int(&m["date"]),
                    seconds: int(&c["duration"]).max(0) as u32,
                    video: c["is_video"] == true,
                    missed: parse::missed(c),
                    outgoing: m["is_outgoing"] == true,
                    avatar: chat.and_then(|c| c.avatar.clone()),
                }
            })
            .collect();
        Some(Change::Calls)
    }

    fn on_update(&self, v: &Value) -> Option<Change> {
        let chat_id = int(&v["chat_id"]);
        let mut s = lock(&self.state);
        match kind(v) {
            "user" if v["@extra"]["about"] == "me" => {
                s.me = int(&v["id"]);
                let (me, user) = (s.me, parse::user(v));
                s.users.insert(me, user);
            }
            "updateOption" => {
                if v["name"] == "message_caption_length_max" {
                    s.caption = int(&v["value"]["value"]).max(0) as usize;
                }
                return None;
            }
            "updateUser" => {
                let (id, small) = (int(&v["user"]["id"]), &v["user"]["profile_photo"]["small"]);
                s.users.insert(id, parse::user(&v["user"]));
                let number = int(&small["id"]);
                if number != 0 {
                    s.files.entry(number).or_insert_with(|| file(small));
                    s.face_files.insert(number, id);
                }
            }
            "updateUserStatus" => {
                let (online, seen) = parse::status(&v["status"]);
                let u = s.users.get_mut(&int(&v["user_id"]))?;
                (u.online, u.seen) = (online, seen);
            }
            "updateChatUnreadMentionCount" => s.chats.get_mut(&chat_id)?.mentions = int(&v["unread_mention_count"]).max(0) as u32,
            "updateMessageMentionRead" => s.chats.get_mut(&chat_id)?.mentions = int(&v["unread_mention_count"]).max(0) as u32,
            "updateChatUnreadReactionCount" | "updateMessageUnreadReactions" => s.chats.get_mut(&chat_id)?.hearts = int(&v["unread_reaction_count"]).max(0) as u32,
            "updateChatEmojiStatus" => s.chats.get_mut(&chat_id)?.status = parse::status_emoji(&v["emoji_status"]),
            "updateChatPendingJoinRequests" => s.chats.get_mut(&chat_id)?.waiting = int(&v["pending_join_requests"]["total_count"]).max(0) as u32,
            "updateChatHasScheduledMessages" => s.chats.get_mut(&chat_id)?.scheduled = v["has_scheduled_messages"] == true,
            "updateReactionNotificationSettings" => {
                drop(s);
                lock(&self.cache).insert("hearts".into(), v["notification_settings"].clone());
                return Some(Change::Settings);
            }
            "updateMessageIsPinned" => {
                if let Some(m) = s.messages.get_mut(&chat_id).and_then(|l| l.get_mut(&int(&v["message_id"]))) {
                    m.pinned = v["is_pinned"] == true;
                }
                drop(s);
                self.load_pins(chat_id);
                return Some(Change::Messages { chat_id });
            }
            "updateChatTitle" => s.chats.get_mut(&chat_id)?.title = text(&v["title"]),
            "updateChatPhoto" => {
                drop(s);
                self.on_photo(chat_id, &v["photo"]["small"]);
                return None;
            }
            "updateChatBackground" => {
                drop(s);
                self.chat_wallpaper(chat_id, &v["background"]);
                return Some(Change::Wallpapers);
            }
            "updateChatHasProtectedContent" => s.chats.get_mut(&chat_id)?.protected = v["has_protected_content"] == true,
            "updateChatMessageAutoDeleteTime" => s.chats.get_mut(&chat_id)?.timer = int(&v["message_auto_delete_time"]) as i32,
            "updateSecretChat" => {
                let c = &v["secret_chat"];
                let state = match kind(&c["state"]) {
                    "secretChatStateReady" => Secret::Ready,
                    "secretChatStateClosed" => Secret::Closed,
                    _ => Secret::Pending,
                };
                s.secrets.insert(int(&c["id"]) as i32, state);
            }
            "updateChatLastMessage" => {
                let (preview, time) = last(&s, &v["last_message"]);
                let c = s.chats.get_mut(&chat_id)?;
                c.pitch = c.pitch.max(pitch(&v["last_message"]));
                (c.preview, c.time, c.last_own) = (preview, time, last_own(&v["last_message"]));
                positions(c, &v["positions"]);
            }
            "updateChatActionBar" => s.chats.get_mut(&chat_id)?.stranger = spam::stranger(&v["action_bar"]),
            "updateChatIsMarkedAsSpam" => s.chats.get_mut(&chat_id)?.marked = v["is_marked_as_spam"] == true,
            "updateChatDraftMessage" => {
                let c = s.chats.get_mut(&chat_id)?;
                c.draft = draft(&v["draft_message"]);
                positions(c, &v["positions"]);
            }
            "updateChatPosition" => position(s.chats.get_mut(&chat_id)?, &v["position"]),
            "updateChatReadInbox" => {
                s.chats.get_mut(&chat_id)?.unread = int(&v["unread_count"]).max(0) as u32;
            }
            "updateChatReadOutbox" => {
                s.chats.get_mut(&chat_id)?.read_outbox = int(&v["last_read_outbox_message_id"]);
                return Some(Change::Messages { chat_id });
            }
            "updateChatNotificationSettings" => {
                s.chats.get_mut(&chat_id)?.muted = int(&v["notification_settings"]["mute_for"]) > 0;
            }
            "updateNewMessage" => {
                let row = message(&s, &v["message"]);
                let chat_id = row.chat_id;
                drop(s);
                lock(&self.index).add(&row);
                let mut s = lock(&self.state);
                // It is loaded with the others once the user is back at the end of the chat.
                if s.apart.contains(&chat_id) {
                    return None;
                }
                // Only what belongs to the topic or post on the screen.
                if s.threads.get(&chat_id).is_some_and(|t| t.id != more::thread_of(&v["message"])) {
                    return None;
                }
                s.messages.entry(chat_id).or_default().insert(row.id, row);
                return Some(Change::Messages { chat_id });
            }
            "updateMessageSendSucceeded" | "updateMessageSendFailed" => {
                let row = message(&s, &v["message"]);
                let chat_id = row.chat_id;
                self.left(chat_id);
                let list = s.messages.entry(chat_id).or_default();
                list.remove(&int(&v["old_message_id"]));
                list.insert(row.id, row);
                return Some(Change::Messages { chat_id });
            }
            "updateMessageContent" => {
                let c = parse::content(&v["new_content"]);
                let m = s.messages.get_mut(&chat_id)?.get_mut(&int(&v["message_id"]))?;
                (m.text, m.body, m.seconds) = (c.text, c.body.unwrap_or(Body::Other), c.seconds);
                (m.media, m.link, m.poll) = (c.media, c.link, c.poll);
                (m.spans, m.spoiler, m.above) = (c.spans, c.spoiler, c.above);
                let m = m.clone();
                drop(s);
                lock(&self.index).add(&m);
                return Some(Change::Messages { chat_id });
            }
            "updateMessageEdited" => {
                let m = s.messages.get_mut(&chat_id)?.get_mut(&int(&v["message_id"]))?;
                m.edited = int(&v["edit_date"]) > 0;
                m.buttons = parse::buttons(&v["reply_markup"]);
                return Some(Change::Messages { chat_id });
            }
            "updateMessageInteractionInfo" => {
                let m = s.messages.get_mut(&chat_id)?.get_mut(&int(&v["message_id"]))?;
                let info = &v["interaction_info"];
                let now = parse::reactions(info);
                let counts = more::counts(info);
                if m.reactions == now && (m.views, m.answers) == counts {
                    return None;
                }
                m.reactions = now;
                (m.views, m.answers) = counts;
                return Some(Change::Messages { chat_id });
            }
            "updateChatFolders" => {
                s.folders = v["chat_folders"]
                    .as_array()?
                    .iter()
                    .map(|f| Folder { id: int(&f["id"]) as i32, name: text(&f["name"]["text"]["text"]) })
                    .collect();
                return Some(Change::Folders);
            }
            "updateChatOnlineMemberCount" => s.chats.get_mut(&chat_id)?.here = int(&v["online_member_count"]).max(0) as u32,
            "updateBasicGroup" => {
                let g = &v["basic_group"];
                s.members.insert(-int(&g["id"]), int(&g["member_count"]).max(0) as u32);
                s.groups.insert(-int(&g["id"]), g.clone());
            }
            "updateSupergroup" => {
                let g = &v["supergroup"];
                s.members.insert(int(&g["id"]), int(&g["member_count"]).max(0) as u32);
                s.groups.insert(int(&g["id"]), g.clone());
                let may = match kind(&g["status"]) {
                    "chatMemberStatusCreator" => true,
                    "chatMemberStatusAdministrator" => g["status"]["rights"]["can_post_messages"] == true,
                    _ => false,
                };
                s.posting.insert(int(&g["id"]), may);
            }
            "updateChatAction" => {
                let who = sender(&s, v);
                doing::began(&mut s, v, who)?;
            }
            // Leaving TDLib's own cache is not the same as being deleted.
            "updateDeleteMessages" if v["is_permanent"] == true => {
                let list = s.messages.get_mut(&chat_id)?;
                for id in v["message_ids"].as_array()? {
                    list.remove(&int(id));
                }
                return Some(Change::Messages { chat_id });
            }
            _ => return None,
        }
        Some(Change::Chats)
    }

    fn demo_send(this: &Arc<Self>, chat_id: i64, what: &Outgoing, how: &SendOptions) -> i64 {
        let id = this.next_id.fetch_add(1, Ordering::Relaxed);
        demo::add(&mut lock(&this.state), chat_id, id, what, how, true);
        this.emit(Change::Messages { chat_id });
        this.emit(Change::Chats);
        let (me, answer) = (this.clone(), what.clone());
        std::thread::spawn(move || {
            let activity = |on: bool| {
                let mut s = lock(&me.state);
                let busy = if on { demo::busy(&s, chat_id, &answer) } else { vec![] };
                if let Some(c) = s.chats.get_mut(&chat_id) {
                    c.busy = busy;
                    c.read_outbox = c.read_outbox.max(id);
                }
                drop(s);
                me.emit(Change::Chats);
                me.emit(Change::Messages { chat_id });
            };
            std::thread::sleep(Duration::from_millis(500));
            activity(true);
            std::thread::sleep(Duration::from_millis(1700));
            activity(false);
            let id = me.next_id.fetch_add(1, Ordering::Relaxed);
            {
                let mut s = lock(&me.state);
                if let Some(c) = s.chats.get_mut(&chat_id) {
                    c.read_outbox = id;
                }
                let text = "This is a sample chat, so I always say this.".into();
                demo::add(&mut s, chat_id, id, &Outgoing::Text { text }, &SendOptions::default(), false);
            }
            me.emit(Change::Messages { chat_id });
            me.emit(Change::Chats);
        });
        id
    }

    fn demo_edit(&self, chat_id: i64, message_id: i64, edit: impl FnOnce(&mut MessageRow)) {
        if let Some(m) = lock(&self.state).messages.get_mut(&chat_id).and_then(|l| l.get_mut(&message_id)) {
            edit(m);
        }
        self.emit(Change::Messages { chat_id });
    }
}

fn code_place(v: &Value) -> &'static str {
    match kind(v) {
        "authenticationCodeTypeTelegramMessage" => "Telegram on another device, or Telegram Web",
        "authenticationCodeTypeFragment" => "fragment.com",
        "authenticationCodeTypeCall" | "authenticationCodeTypeFlashCall" | "authenticationCodeTypeMissedCall" => {
            "a phone call"
        }
        _ => "a text message",
    }
}

fn draft(v: &Value) -> Option<String> {
    // The field holding the draft's content has changed name between TDLib versions.
    ["input_message_text", "content"]
        .iter()
        .map(|k| text(&v[*k]["text"]["text"]))
        .find(|t| !t.is_empty())
}

fn position(c: &mut ChatRec, v: &Value) {
    let order = int(&v["order"]);
    match kind(&v["list"]) {
        "chatListMain" => (c.order, c.pinned) = (order, v["is_pinned"] == true),
        "chatListArchive" => c.archive_order = order,
        "chatListFolder" => {
            c.folders.insert(int(&v["list"]["chat_folder_id"]) as i32, order);
        }
        _ => {}
    }
}

fn positions(c: &mut ChatRec, v: &Value) {
    for p in v.as_array().into_iter().flatten() {
        position(c, p);
    }
}

/// A person's or a chat's number. Chats have negative ones, so the two never meet.
fn sender_id(v: &Value) -> i64 {
    if v["user_id"].is_null() { int(&v["chat_id"]) } else { int(&v["user_id"]) }
}

/// The picture of a chat and of who wrote in it. The files of those that are not here yet go into `missing`.
fn faces(s: &State, chat_id: i64, who: &Value, missing: &mut [i64; 2]) -> (Option<String>, Option<String>) {
    let id = sender_id(who);
    let photo = s.chats.get(&chat_id).and_then(|c| c.avatar.clone());
    let face = s.person(id).avatar;
    let of_chat = |id: i64| s.chats.get(&id).map_or(0, |c| c.photo_file);
    if photo.is_none() {
        missing[0] = of_chat(chat_id);
    }
    if face.is_none() {
        let file = s.users.get(&id).map_or(0, |u| u.photo_file);
        missing[1] = if file == 0 { of_chat(id) } else { file };
    }
    if missing[0] == missing[1] {
        missing[1] = 0;
    }
    (photo, face)
}

fn sender(s: &State, m: &Value) -> String {
    let v = &m["sender_id"];
    match kind(v) {
        "messageSenderUser" => s.users.get(&int(&v["user_id"])).map(|u| u.name.clone()),
        _ => s.chats.get(&int(&v["chat_id"])).map(|c| c.title.clone()),
    }
    .unwrap_or_default()
}

/// The plain words of a message, without what a spoiler hides.
fn covered(c: &parse::Content) -> String {
    let line = parse::summary(c);
    if line != c.text || !c.spans.iter().any(|s| s.mark == Mark::Spoiler) {
        return line;
    }
    veiled(&c.text, &c.spans)
}

/// The text with "▒" for every letter a spoiler hides.
#[uniffi::export]
pub fn veiled(text: &str, spans: &[Span]) -> String {
    let mut words: Vec<u16> = text.encode_utf16().collect();
    let end = words.len();
    for s in spans.iter().filter(|s| s.mark == Mark::Spoiler) {
        if let Some(part) = words.get_mut(s.start as usize..(s.end as usize).min(end)) {
            part.fill('▒' as u16);
        }
    }
    String::from_utf16_lossy(&words)
}

/// The account Telegram sends login codes from.
const TELEGRAM: i64 = 777_000;

/// What a message says, with a login code hidden: whoever looks over a shoulder must not read it in a list.
fn safe(m: &Value) -> parse::Content {
    let mut c = parse::content(&m["content"]);
    if int(&m["chat_id"]) == TELEGRAM && !c.spans.iter().any(|s| s.mark == Mark::Spoiler) {
        let words: Vec<u16> = c.text.encode_utf16().collect();
        let digit = |w: &u16| (48..58).contains(w);
        let mut at = 0;
        for run in words.chunk_by(|a, b| digit(a) == digit(b)) {
            if digit(&run[0]) && (5..=8).contains(&run.len()) {
                c.spans.push(Span { start: at, end: at + run.len() as u32, mark: Mark::Spoiler });
            }
            at += run.len() as u32;
        }
    }
    c
}

/// The last message, if the user sent it.
fn last_own(m: &Value) -> Option<(i64, Delivery)> {
    Some((int(&m["id"]), parse::delivery(m))).filter(|l| l.1 != Delivery::Received)
}

fn last(s: &State, m: &Value) -> (String, i64) {
    if m.is_null() {
        return Default::default();
    }
    let body = covered(&safe(m));
    let group = s.chats.get(&int(&m["chat_id"])).is_some_and(|c| c.kind == Some(ChatKind::Group));
    let who = sender(s, m);
    let first = who.split(' ').next().unwrap_or_default();
    let line = match (m["is_outgoing"] == true, group && !first.is_empty()) {
        // With a single person the ticks say it already.
        (true, _) if group => format!("You: {body}"),
        (false, true) => format!("{first}: {body}"),
        _ => body,
    };
    (line.replace('\n', " "), int(&m["date"]))
}

/// How much an incoming message reads like a sales pitch.
fn pitch(m: &Value) -> u8 {
    if m.is_null() || m["is_outgoing"] == true { 0 } else { spam::pitch(&parse::content(&m["content"]).text) }
}

fn forwarded(s: &State, m: &Value) -> Option<String> {
    let v = &m["forward_info"]["origin"];
    let name = match kind(v) {
        "messageOriginUser" => s.users.get(&int(&v["sender_user_id"])).map(|u| u.name.clone()),
        "messageOriginHiddenUser" => Some(text(&v["sender_name"])),
        "messageOriginChat" => s.chats.get(&int(&v["sender_chat_id"])).map(|c| c.title.clone()),
        "messageOriginChannel" => s.chats.get(&int(&v["chat_id"])).map(|c| c.title.clone()),
        _ => return None,
    };
    Some(name.unwrap_or_else(|| "someone".into()))
}

fn message(s: &State, m: &Value) -> MessageRow {
    let c = parse::content(&m["content"]);
    let chat_id = int(&m["chat_id"]);
    let r = &m["reply_to"];
    let reply = (kind(r) == "messageReplyToMessage").then(|| {
        let id = int(&r["message_id"]);
        let quote = veiled(&text(&r["quote"]["text"]["text"]), &parse::spans(&r["quote"]["text"]));
        let known = s.messages.get(&chat_id).and_then(|l| l.get(&id));
        Reply {
            message_id: id,
            sender: known.map(|k| k.sender.clone()).unwrap_or_default(),
            text: match (quote.is_empty(), r["content"].is_null()) {
                (false, _) => quote,
                (_, false) => covered(&parse::content(&r["content"])),
                _ => known.map(|k| veiled(&k.text, &k.spans)).unwrap_or_default(),
            },
        }
    });
    MessageRow {
        id: int(&m["id"]),
        chat_id,
        sender: sender(s, m),
        sender_id: sender_id(&m["sender_id"]),
        face: None,
        role: String::new(),
        text: c.text,
        spans: c.spans,
        spoiler: c.spoiler,
        above: c.above,
        origin: more::origin(m).0,
        origin_message: more::origin(m).1,
        album: int(&m["media_album_id"]),
        pinned: m["is_pinned"] == true,
        views: more::counts(&m["interaction_info"]).0,
        answers: more::counts(&m["interaction_info"]).1,
        thread: m["interaction_info"]["reply_info"].is_object() && m["is_channel_post"] == true,
        signature: text(&m["author_signature"]),
        time: int(&m["date"]),
        outgoing: m["is_outgoing"] == true,
        delivery: parse::delivery(m),
        body: c.body.unwrap_or(Body::Other),
        seconds: c.seconds,
        media: c.media,
        reply,
        reactions: parse::reactions(&m["interaction_info"]),
        forwarded: forwarded(s, m),
        edited: int(&m["edit_date"]) > 0,
        link: c.link,
        poll: c.poll,
        once: m["self_destruct_type"].is_object() || m["content"]["is_secret"] == true,
        buttons: parse::buttons(&m["reply_markup"]),
        effect: int(&m["effect_id"]),
        premium: false,
        status: 0,
        accent: 0,
        verified: false,
    }
}

fn opened(me: &Inner, v: &Value) {
    if kind(v) == "error" {
        return me.emit(Change::Problem { text: explain(&text(&v["message"])) });
    }
    let id = if v["chat_id"].is_null() { int(&v["id"]) } else { int(&v["chat_id"]) };
    me.emit(Change::Opened { chat_id: id });
}

const SECRET_COLORS: [u32; 4] = [0xFFFFFF, 0xD5E6F3, 0x2D5775, 0x2F99C9];

/// Two bits for each pixel, the lowest bits of every byte first, as in all Telegram apps.
fn secret_pixels(hash: &[u8]) -> Vec<u32> {
    if hash.len() < 36 {
        return Vec::new();
    }
    (0..144).map(|i| SECRET_COLORS[(hash[i / 4] >> (i % 4 * 2) & 3) as usize]).collect()
}

/// Marks files that belong to wallpapers and not to a chat.
const WALLPAPER: i64 = i64::MIN;
/// And the pictures of a person or group.
const PICTURE: i64 = i64::MIN + 1;

fn located(s: &State, w: &Wallpaper) -> Wallpaper {
    let path = |id: i64| s.files.get(&id).and_then(|f| f.path.clone());
    Wallpaper { path: path(w.file), thumb: path(w.thumb_file), ..w.clone() }
}

/// The sample chats have their own tags, so trying them out never touches real ones.
fn tag_slot(c: &Config, name: &str) -> String {
    let sample = if c.demo { "sample-" } else { "" };
    if c.account == 0 { format!("{sample}{name}") } else { format!("a{}/{sample}{name}", c.account) }
}

/// All accounts open at the same time work on the same copy; otherwise one would write over the other's changes.
fn shared_prefs(c: &Config) -> Arc<Mutex<Prefs>> {
    static OPEN: Mutex<Vec<(std::path::PathBuf, Weak<Mutex<Prefs>>)>> = Mutex::new(Vec::new());
    if c.data_dir.is_empty() || c.key.is_empty() {
        return Arc::default();
    }
    let path = vault::file(&c.data_dir);
    let mut open = lock(&OPEN);
    open.retain(|(_, p)| p.strong_count() > 0);
    if let Some(p) = open.iter().find(|(at, _)| *at == path).and_then(|(_, p)| p.upgrade()) {
        return p;
    }
    let prefs = Arc::new(Mutex::new(vault::load(&c.data_dir, &c.key)));
    open.push((path, Arc::downgrade(&prefs)));
    prefs
}


fn file(v: &Value) -> FileRec {
    let (local, remote) = (&v["local"], &v["remote"]);
    let up = remote["is_uploading_active"] == true;
    FileRec {
        path: (local["is_downloading_completed"] == true).then(|| text(&local["path"])),
        size: int(&v["size"]).max(int(&v["expected_size"])),
        moved: if up { int(&remote["uploaded_size"]) } else { int(&local["downloaded_size"]) },
        active: up || local["is_downloading_active"] == true,
    }
}

/// Changes the number of every file that TDLib or a request to it names.
fn each_file(v: &mut Value, change: &impl Fn(i64) -> i64) {
    match v {
        Value::Object(o) => {
            let named = matches!(o.get("@type").and_then(Value::as_str), Some("file" | "inputFileId"));
            for (key, v) in o {
                match v.as_i64() {
                    Some(id) if key == "file_id" || named && key == "id" => *v = json!(change(id)),
                    Some(_) => {}
                    None => each_file(v, change),
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|v| each_file(v, change)),
        _ => {}
    }
}

fn files_in(v: &Value, out: &mut Vec<(i64, FileRec)>) {
    match v {
        Value::Object(o) if kind(v) == "file" => out.push((int(&o["id"]), file(v))),
        Value::Object(o) => o.values().for_each(|v| files_in(v, out)),
        Value::Array(a) => a.iter().for_each(|v| files_in(v, out)),
        _ => {}
    }
}

fn sticker_list(v: &Value) -> Vec<Sticker> {
    v["stickers"].as_array().into_iter().flatten().map(parse::sticker).collect()
}

fn protocol_json(p: &CallProtocol) -> Value {
    json!({
        "@type": "callProtocol", "udp_p2p": p.p2p, "udp_reflector": p.reflector, "min_layer": p.min_layer,
        "max_layer": p.max_layer, "library_versions": p.versions
    })
}

fn explain(raw: &str) -> String {
    match raw {
        "PHONE_NUMBER_INVALID" => "That phone number is not valid. Include the country code.",
        "PHONE_CODE_INVALID" | "EMAIL_CODE_INVALID" | "CODE_INVALID" => "That code is not right. Check it and try again.",
        "PHONE_CODE_EXPIRED" => "That code has expired. Ask for a new one.",
        "PASSWORD_HASH_INVALID" => "That password is not right.",
        "API_ID_INVALID" => "Telegram does not know these API details. Choose \"Change my API details\" and copy both values again.",
        "API_ID_PUBLISHED_FLOOD" => "Telegram has blocked this API ID because it was shared. Use the one from your own account.",
        "USERNAME_OCCUPIED" => "Someone already uses that username.",
        "USERNAME_INVALID" => "Usernames need at least 5 letters, numbers or underscores.",
        "USER_PRIVACY_RESTRICTED" => "Their privacy settings do not allow this.",
        "PREMIUM_ACCOUNT_REQUIRED" => "Only accounts with Telegram Premium can send this.",
        "CHAT_SEND_STICKERS_FORBIDDEN" => "Stickers are not allowed in this chat.",
        "STICKERSET_INVALID" => "These stickers don't exist any more.",
        "PEER_FLOOD" => "Telegram has limited this account for a while. Wait before writing to new people.",
        other => match other.strip_prefix("Too Many Requests: retry after ") {
            Some(n) => return format!("Telegram asks you to wait {n} seconds before trying again."),
            None => other,
        },
    }
    .to_owned()
}
