//! What people do in a chat right now (typing, choosing a sticker, sending a file), and who has seen a message.

use super::*;
use std::collections::HashMap;

/// Somebody who does something in a chat, until Telegram says that they stopped.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Busy {
    pub who: i64,
    pub name: String,
    pub act: Act,
    pub words: String,
    /// The topic they are in, or 0.
    pub thread: i64,
}

/// Telegram forgets an action after about five seconds, so it is told again while a file goes up.
const AGAIN: Duration = Duration::from_secs(4);

/// Files on their way: what the other side is told, and when it was told last.
#[derive(Default)]
pub(crate) struct Leaving(HashMap<i64, (Value, Instant)>);

/// The line for the list and the top of a chat. People who type count more than those who do something else.
pub(crate) fn said(all: &[Busy], group: bool) -> Option<(String, Act)> {
    let typing: Vec<&Busy> = all.iter().filter(|b| b.act == Act::Type).collect();
    let first = |b: &Busy| b.name.split(' ').next().unwrap_or_default().to_owned();
    let last = typing.last().copied().or(all.last())?;
    let text = match typing[..] {
        _ if !group || last.name.is_empty() => last.words.clone(),
        [a, b] => format!("{} and {} are typing", first(a), first(b)),
        [_, _, ..] => format!("{} people are typing", typing.len()),
        _ => format!("{} is {}", first(last), last.words),
    };
    Some((text, last.act))
}

pub(super) fn began(s: &mut State, v: &Value, name: String) -> Option<()> {
    let from = &v["sender_id"];
    let who = int(&from["user_id"]).max(0) + int(&from["chat_id"]);
    let thread = more::thread_of(v);
    let me = s.me;
    let c = s.chats.get_mut(&int(&v["chat_id"]))?;
    c.busy.retain(|b| b.who != who);
    // The user's other devices are no news.
    if let Some((act, words)) = parse::activity(&v["action"]).filter(|_| who != me || me == 0) {
        c.busy.push(Busy { who, name, act, words, thread });
    }
    Some(())
}

/// What the other side is told while this goes up.
fn going_up(what: &Outgoing) -> Option<&'static str> {
    Some(match what {
        Outgoing::Photo { .. } => "chatActionUploadingPhoto",
        Outgoing::Video { .. } => "chatActionUploadingVideo",
        Outgoing::VideoNote { .. } => "chatActionUploadingVideoNote",
        Outgoing::Voice { .. } => "chatActionUploadingVoiceNote",
        Outgoing::File { .. } | Outgoing::Audio { .. } => "chatActionUploadingDocument",
        _ => return None,
    })
}

#[uniffi::export]
impl Engine {
    /// Tells the other side what the user is doing, or that they stopped. The apps call it at most every few seconds.
    pub fn doing(&self, chat_id: i64, act: Option<Act>) {
        let name = match act {
            Some(Act::Type) => "chatActionTyping",
            Some(Act::Speak) => "chatActionRecordingVoiceNote",
            Some(Act::Film) => "chatActionRecordingVideoNote",
            Some(Act::Sticker) => "chatActionChoosingSticker",
            Some(Act::Send | Act::Play) => return,
            None => "chatActionCancel",
        };
        self.inner.tell_doing(chat_id, json!({"@type": name}));
    }

    /// Everybody who does something in the part of the chat that is on the screen.
    pub fn busy(&self, chat_id: i64) -> Vec<Doer> {
        let s = lock(&self.inner.state);
        let thread = s.threads.get(&chat_id).map_or(0, |t| t.id);
        let Some(c) = s.chats.get(&chat_id) else { return vec![] };
        c.busy.iter().filter(|b| b.thread == thread).map(|b| Doer { act: b.act, words: b.words.clone(), ..s.doer(b.who, &b.name) }).collect()
    }

    /// Asks who has seen an own message. `Change::Seen` says when it is known.
    pub fn load_seen(&self, chat_id: i64, message_id: i64) {
        let person = lock(&self.inner.state).chats.get(&chat_id).is_some_and(|c| c.kind == Some(ChatKind::Person));
        let what = if person { "getMessageReadDate" } else { "getMessageViewers" };
        self.inner.call(json!({"@type": what, "chat_id": chat_id, "message_id": message_id}), move |me, v| {
            let mut s = lock(&me.state);
            // Big groups and old messages have no list, and people may keep to themselves when they read something.
            let seen = match kind(v) {
                "error" => None,
                _ if person => Some(Seen { at: int(&v["read_date"]), people: vec![] }).filter(|s| s.at > 0),
                _ => Some(Seen { at: 0, people: v["viewers"].as_array().into_iter().flatten().map(|p| s.doer(int(&p["user_id"]), "")).collect() }),
            };
            let ids: Vec<i64> = seen.iter().flat_map(|s| &s.people).take(3).map(|p| p.id).collect();
            s.seen = seen.map(|seen| (chat_id, message_id, seen));
            drop(s);
            me.faces(&ids);
            me.emit(Change::Seen { chat_id, message_id });
        });
    }

    pub fn seen(&self, chat_id: i64, message_id: i64) -> Option<Seen> {
        lock(&self.inner.state).seen.clone().filter(|s| (s.0, s.1) == (chat_id, message_id)).map(|s| s.2)
    }
}

impl State {
    fn doer(&self, who: i64, name: &str) -> Doer {
        let u = self.users.get(&who);
        let path = |file: i64| self.files.get(&file).and_then(|f| f.path.clone());
        Doer {
            id: who,
            name: u.map_or(name, |u| &u.name).to_owned(),
            avatar: u.and_then(|u| path(u.photo_file)).or_else(|| self.chats.get(&who).and_then(|c| c.avatar.clone())),
            act: Act::Type,
            words: String::new(),
        }
    }
}

impl Inner {
    fn tell_doing(&self, chat_id: i64, action: Value) {
        self.send(json!({"@type": "sendChatAction", "chat_id": chat_id, "topic_id": self.topic(chat_id), "business_connection_id": "", "action": action}));
    }

    /// A file was handed over. Nobody is told about notes to oneself.
    pub(super) fn leaves(&self, chat_id: i64, what: &Outgoing) {
        let Some(name) = going_up(what) else { return };
        let action = json!({"@type": name, "progress": 0});
        if chat_id != lock(&self.state).me {
            self.tell_doing(chat_id, action.clone());
            lock(&self.leaving).0.insert(chat_id, (action, Instant::now()));
        }
    }

    /// Something still goes up.
    pub(super) fn still_leaving(&self) {
        let due: Vec<(i64, Value)> = {
            let mut l = lock(&self.leaving);
            let due = l.0.iter_mut().filter(|(_, l)| l.1.elapsed() > AGAIN);
            due.map(|(chat, l)| {
                l.1 = Instant::now();
                (*chat, l.0.clone())
            }).collect()
        };
        due.into_iter().for_each(|(chat, action)| self.tell_doing(chat, action));
    }

    /// Gets the small pictures of these people that are not here yet.
    fn faces(&self, ids: &[i64]) {
        let missing: Vec<i64> = {
            let s = lock(&self.state);
            let file = |id: &i64| s.users.get(id).map(|u| u.photo_file).filter(|f| *f != 0 && s.files.get(f).is_some_and(|f| f.path.is_none() && !f.active));
            ids.iter().filter_map(file).collect()
        };
        missing.into_iter().for_each(|f| self.download(f, 20));
    }

    /// Whoever types in the open chat is shown there with their picture.
    pub(super) fn busy_faces(&self, chat_id: i64) {
        let ids: Vec<i64> = {
            let s = lock(&self.state);
            let open = s.chats.get(&chat_id).filter(|_| s.open == Some(chat_id));
            open.iter().flat_map(|c| &c.busy).map(|b| b.who).collect()
        };
        self.faces(&ids);
    }

    pub(super) fn left(&self, chat_id: i64) {
        lock(&self.leaving).0.remove(&chat_id);
    }
}
