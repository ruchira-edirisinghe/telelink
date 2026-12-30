//! Everything that leaves the account, and what waits for the user's yes before it does.

use super::{Live, Note, Reply, Said, Sent, Service, Target, short};
use crate::config::{List, Ref, Say, Who, decide, with_footer};
use crate::files::{self, Out};
use crate::text::{bytes, cut, field, length, minutes};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::time::Duration;

/// How long a tool call waits for the user. Afterwards the outcome comes as news.
const PATIENCE: Duration = Duration::from_secs(45);
const EXPIRES: i64 = 20 * 60_000;
const PER_MINUTE: usize = 20;

#[derive(Clone, Default)]
pub(crate) struct Place {
    pub reply: Option<i64>,
    pub topic: Option<i64>,
}

#[derive(Clone)]
pub(crate) enum Draft {
    /// The content for TDLib, and whether it is a text.
    Send { content: Value, place: Place, file: Option<(Out, Vec<u8>)> },
    Edit { message: i64, content: Value },
    Delete { message: i64 },
    Create { channel: bool, title: String, about: String, username: Option<String> },
}

pub(crate) struct Wait {
    pub id: String,
    pub session: String,
    pub draft: Draft,
    pub chat: i64,
    pub view: WaitView,
    pub at: i64,
    /// The user has decided and it is being carried out.
    pub busy: bool,
    pub done: Option<Said>,
    /// A tool call still waits for the outcome.
    pub watched: bool,
}

/// What the user sees before saying yes.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "phone", derive(uniffi::Record))]
pub struct WaitView {
    pub id: String,
    pub title: String,
    pub to: String,
    /// More about the chat, so a stranger with a friend's name stands out.
    pub detail: String,
    pub text: String,
    pub before: Option<String>,
    pub why: String,
    pub from: String,
    /// The chat could be allowed from now on.
    pub can_always: bool,
    pub chat: i64,
}

fn patience() -> Duration {
    if cfg!(test) { Duration::from_millis(400) } else { PATIENCE }
}

fn digest(o: &Out) -> Result<Vec<u8>, String> {
    let mut h = Sha256::new();
    let mut f = std::fs::File::open(&o.path).map_err(|e| e.to_string())?;
    let mut part = vec![0; 1 << 16];
    loop {
        match f.read(&mut part) {
            Ok(0) => break,
            Ok(n) => h.update(&part[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(h.finalize().to_vec())
}

impl Service {
    /// `place` is where in the chat it goes, for something new.
    fn rule(&self, session: &str, t: &Target, place: Option<&Place>, file: bool) -> (Say, String) {
        let l = self.live();
        // What was freed for one topic is not free in the others.
        let fits = |topic: Option<i64>| topic.is_none() || place.is_none_or(|p| p.topic == topic);
        let s = l.sessions.get(session);
        let who = Who {
            watching: s.is_some_and(|s| s.watches.iter().any(|w| w.chat == t.peer.id)),
            handed: l.handed.get(&t.peer.id).is_some_and(|h| h.session == session && fits(h.topic)),
            asked: l.asked.get(&t.peer.id).is_some_and(|a| a.session == session && !a.strayed && fits(a.topic)),
            desk: s.and_then(|s| s.desk.as_deref()),
            file,
        };
        decide(&l.saved.config, &t.peer, who)
    }

    /// Why nothing may be sent here right now.
    pub(crate) fn paused(&self, l: &Live, chat: i64) -> Option<String> {
        let now = self.now();
        let p = l.saved.pauses.iter().filter(|p| p.until > now && p.chat.is_none_or(|c| c == chat)).max_by_key(|p| p.until)?;
        Some(format!("{} paused assistants {} for another {}.", field(&p.by), if p.chat.is_none() { "in every chat" } else { "here" }, minutes(p.until - now)))
    }

    pub(crate) fn written(&self, text: &str, mode: &str) -> Result<Value, String> {
        let plain = json!({"@type": "formattedText", "text": text, "entities": []});
        match mode {
            "markdown" => self.td(json!({"@type": "parseMarkdown", "text": plain})),
            "html" => self.td(json!({"@type": "parseTextEntities", "text": text.replace("<br>", "\n").replace("<br/>", "\n"), "parse_mode": {"@type": "textParseModeHTML"}})),
            _ => Ok(plain),
        }
    }

    /// The text as it will go out, with the footer.
    pub(crate) fn finished(&self, text: &str, mode: &str, most: usize) -> Result<Value, String> {
        let mut v = self.written(text, mode)?;
        let body = v["text"].as_str().unwrap_or_default().to_owned();
        let first = body.trim_start().to_lowercase();
        // These are for people to type. An assistant that could send them could hand chats to itself.
        if ["/reply", "/bots", "/page", super::asking::NAME].iter().any(|c| first.strip_prefix(c).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric() || c == '_'))) {
            return Err("Not sent: a message that starts with /reply, /bots, /page or /tgmcp is a command only people may type.".into());
        }
        let footer = self.live().saved.config.footer.clone();
        let whole = with_footer(&body, &footer);
        let n = length(&whole);
        if n > most {
            return Err(format!("Not sent: with the footer it has {n} characters, and Telegram takes {most}."));
        }
        v["text"] = json!(whole);
        // A trimmed end must not leave a style reaching over it.
        if let Some(all) = v["entities"].as_array_mut() {
            all.retain(|e| e["offset"].as_u64().unwrap_or(0) + e["length"].as_u64().unwrap_or(0) <= n as u64);
        }
        Ok(v)
    }

    /// Sends, asks the user or refuses, whatever the rules say.
    pub(crate) fn propose(&self, session: &str, t: &Target, draft: Draft, title: &str, shown: String, before: Option<String>) -> Said {
        if let Some(why) = self.paused(&self.live(), t.peer.id) {
            return Err(format!("Not done: {why}"));
        }
        let file = match &draft {
            Draft::Send { file, .. } => file.is_some(),
            // Whether the message to delete is a file is part of `shown`; taking one back always asks.
            Draft::Delete { message } => !self.live().recent.iter().any(|r| r.chat == t.peer.id && r.message == *message && r.is_text),
            _ => false,
        };
        let (say, why) = if matches!(draft, Draft::Create { .. }) { (Say::Ask, "a new chat always needs your yes".into()) } else { self.rule(session, t, if let Draft::Send { place, .. } = &draft { Some(place) } else { None }, file) };
        match say {
            Say::Refuse => Err(format!("Not done, {}: {why}.", t.label)),
            Say::Send => self.carry_out(session, &t.label, t.peer.id, &draft, &shown).map(|done| format!("{done} Allowed because {why}.")),
            Say::Ask => {
                let id = {
                    let mut l = self.live();
                    if l.waits.iter().filter(|w| w.session == session).count() >= 20 {
                        return Err("20 things of this session already wait for the user. Let them decide first.".into());
                    }
                    let id = Self::new_id(&mut l, "a");
                    let from = l.sessions.get(session).map(|s| s.label.clone()).unwrap_or_default();
                    let listed = l.saved.config.listed(List::RequireApproval, &t.peer);
                    let can_always = !file && !listed && matches!(draft, Draft::Send { .. });
                    let view = WaitView { id: id.clone(), title: title.into(), to: t.label.clone(), detail: describe(t), text: shown, before, why, from, can_always, chat: t.peer.id };
                    l.waits.push(Wait { id: id.clone(), session: session.into(), draft, chat: t.peer.id, view, at: self.now(), busy: false, done: None, watched: true });
                    id
                };
                self.note(Note::Waiting);
                self.wait_for(&id)
            }
        }
    }

    fn wait_for(&self, id: &str) -> Said {
        let open = |l: &mut Live| l.waits.iter().any(|w| w.id == id && w.done.is_none());
        let (mut l, _) = self.bell.wait_timeout_while(self.live(), patience(), open).unwrap_or_else(|e| e.into_inner());
        let Some(at) = l.waits.iter().position(|w| w.id == id) else { return Err("It is no longer waiting.".into()) };
        if l.waits[at].done.is_some() {
            return l.waits.remove(at).done.unwrap_or_else(|| Err(String::new()));
        }
        l.waits[at].watched = false;
        Ok(format!("Not done yet: it waits for the user's yes in TeleLink (number {id}). Nothing more is needed for that. The outcome comes with telegram_get_events, and telegram_cancel_send takes it back."))
    }

    /// Everything the user has not decided yet, oldest first.
    pub fn waiting(&self) -> Vec<WaitView> {
        self.live().waits.iter().filter(|w| !w.busy && w.done.is_none()).map(|w| w.view.clone()).collect()
    }

    /// The user's answer. It is carried out on a thread of its own, since the network may be slow.
    pub fn decide(self: &std::sync::Arc<Self>, id: &str, yes: bool, always: bool) {
        let (me, id) = (self.clone(), id.to_owned());
        std::thread::spawn(move || me.settle(&id, yes, always));
    }

    pub(crate) fn settle(&self, id: &str, yes: bool, always: bool) {
        let (session, chat, draft, view) = {
            let mut l = self.live();
            let Some(w) = l.waits.iter_mut().find(|w| w.id == id && !w.busy) else { return };
            w.busy = true;
            (w.session.clone(), w.chat, w.draft.clone(), w.view.clone())
        };
        self.note(Note::Changed);
        let done = if yes { self.still_fine(&session, chat, &draft).and_then(|()| self.carry_out(&session, &view.to, chat, &draft, &view.text)) } else { Err("The user said no. Nothing was done.".into()) };
        if let (true, true, Err(why)) = (yes, cfg!(not(test)), &done) {
            self.note(Note::Tell(why.clone()));
        }
        let mut l = self.live();
        if yes && always && view.can_always && done.is_ok() {
            let r = &mut l.saved.config.rules.auto_send;
            if !r.contains(&Ref::Id(chat)) {
                r.push(Ref::Id(chat));
            }
            self.keep(&mut l);
        }
        self.close_wait(&mut l, id, done);
        drop(l);
        self.note(Note::Changed);
    }

    fn close_wait(&self, l: &mut Live, id: &str, done: Said) {
        let Some(at) = l.waits.iter().position(|w| w.id == id) else { return };
        if l.waits[at].watched {
            l.waits[at].done = Some(done);
        } else {
            let w = l.waits.remove(at);
            let text = format!("About what waited for the user's yes (number {id}, to {}): {}", w.view.to, done.unwrap_or_else(|e| e));
            self.tell_session(l, &w.session, text);
        }
        self.bell.notify_all();
    }

    /// The rules and the file may have changed while it waited.
    fn still_fine(&self, session: &str, chat: i64, draft: &Draft) -> Result<(), String> {
        if let Draft::Create { .. } = draft {
            return if self.live().saved.config.chat_creation.enabled { Ok(()) } else { Err("Creating chats was switched off meanwhile.".into()) };
        }
        if let Some(why) = self.paused(&self.live(), chat) {
            return Err(format!("Not done: {why}"));
        }
        let peer = self.peer(chat)?;
        if self.hidden(&peer) {
            return Err("Not done: the chat was hidden from assistants meanwhile.".into());
        }
        let t = Target { label: field(&peer.name), peer, topic: None };
        if let (Say::Refuse, why) = self.rule(session, &t, None, false) {
            return Err(format!("Not done: {why}."));
        }
        if let Draft::Send { file: Some((o, was)), .. } = draft
            && digest(o)? != *was
        {
            return Err("Not sent: the file changed after it was shown.".into());
        }
        Ok(())
    }

    pub(crate) fn tick_waits(&self, now: i64) {
        let mut l = self.live();
        let old: Vec<String> = l.waits.iter().filter(|w| !w.busy && w.done.is_none() && now - w.at > EXPIRES).map(|w| w.id.clone()).collect();
        for id in &old {
            self.close_wait(&mut l, id, Err("The user did not answer within 20 minutes. Nothing was done.".into()));
        }
        drop(l);
        if !old.is_empty() {
            self.note(Note::Changed);
        }
    }

    pub(crate) fn cancel(&self, session: &str, id: &str) -> Said {
        let mut l = self.live();
        let Some(at) = l.waits.iter().position(|w| w.id == id && w.session == session && !w.busy) else { return Err("Nothing of this session waits under that number.".into()) };
        l.waits.remove(at);
        drop(l);
        self.note(Note::Changed);
        Ok("Taken back. Nothing was done.".into())
    }

    fn carry_out(&self, session: &str, to: &str, chat: i64, draft: &Draft, shown: &str) -> Said {
        match draft {
            Draft::Send { content, place, .. } => {
                let id = self.send(chat, content.clone(), place)?;
                let mut l = self.live();
                l.recent.push_back(Sent { chat, message: id, session: session.into(), to: to.into(), text: shown.into(), is_text: content["@type"] == "inputMessageText", at: self.now() });
                if l.recent.len() > 100 {
                    l.recent.pop_front();
                }
                // The user asked for one message, and this was it.
                if l.asked.get(&chat).is_some_and(|a| a.session == session) {
                    l.asked.remove(&chat);
                }
                drop(l);
                self.note(Note::Changed);
                Ok(format!("Sent to {to} (message {}).", short(id)))
            }
            Draft::Edit { message, content } => {
                self.td(json!({"@type": "editMessageText", "chat_id": chat, "message_id": message, "input_message_content": content}))?;
                if let Some(r) = self.live().recent.iter_mut().find(|r| r.chat == chat && r.message == *message) {
                    r.text = shown.into();
                }
                Ok(format!("Changed message {} in {to}.", short(*message)))
            }
            Draft::Delete { message } => {
                self.td(json!({"@type": "deleteMessages", "chat_id": chat, "message_ids": [message], "revoke": true}))?;
                self.live().recent.retain(|r| r.chat != chat || r.message != *message);
                Ok(format!("Deleted message {} in {to} for everybody.", short(*message)))
            }
            Draft::Create { channel, title, about, username } => {
                let c = self.td(json!({
                    "@type": "createNewSupergroupChat", "title": title, "is_forum": false, "is_channel": channel,
                    "description": about, "message_auto_delete_time": 0, "for_import": false
                }))?;
                let mut text = format!("Created {} (chat number {}). It is on no list and has no saved name.", field(title), c["id"]);
                if let Some(u) = username {
                    match self.td(json!({"@type": "setSupergroupUsername", "supergroup_id": c["type"]["supergroup_id"], "username": u})) {
                        Ok(_) => text += &format!(" Its address is t.me/{}.", field(u)),
                        Err(e) => text += &format!(" It is private, because the username did not work: {e}"),
                    }
                }
                Ok(text)
            }
        }
    }

    /// Sends one message and waits until Telegram has it. Gives its number.
    pub(crate) fn send(&self, chat: i64, content: Value, place: &Place) -> Result<i64, String> {
        let now = self.now();
        {
            let mut l = self.live();
            while l.pace.front().is_some_and(|t| now - t > 60_000) {
                l.pace.pop_front();
            }
            // Accounts that send in bursts get limited by Telegram, or worse.
            if l.pace.len() >= PER_MINUTE {
                return Err("Not sent: 20 messages went out within a minute, which is as fast as is safe for the account. Wait a minute.".into());
            }
            l.pace.push_back(now);
            *l.sending.entry(chat).or_default() += 1;
        }
        let done = self.send_now(chat, content, place);
        let mut l = self.live();
        if let Ok(id) = done {
            if l.ours.len() > 5000 {
                l.ours.clear();
            }
            l.ours.insert((chat, id));
        }
        if let Some(n) = l.sending.get_mut(&chat) {
            *n -= 1;
            if *n == 0 {
                l.sending.remove(&chat);
                l.outcomes.retain(|(c, _), _| *c != chat);
            }
        }
        done
    }

    fn send_now(&self, chat: i64, content: Value, place: &Place) -> Result<i64, String> {
        let reply = place.reply.map(|id| json!({"@type": "inputMessageReplyToMessage", "message_id": id}));
        let topic = place.topic.map(|id| json!({"@type": "messageTopicForum", "forum_topic_id": id}));
        let m = self.td(json!({"@type": "sendMessage", "chat_id": chat, "topic_id": topic, "reply_to": reply, "input_message_content": content}))?;
        let id = m["id"].as_i64().unwrap_or(0);
        if m["sending_state"].is_null() {
            return Ok(id);
        }
        // Files take longer.
        let wait = Duration::from_secs(if content["@type"] == "inputMessageText" { 25 } else { 600 });
        let (mut l, _) = self.bell.wait_timeout_while(self.live(), wait, |l| !l.outcomes.contains_key(&(chat, id))).unwrap_or_else(|e| e.into_inner());
        l.outcomes.remove(&(chat, id)).unwrap_or_else(|| Err("The message is still on its way, probably because the connection is slow. Look into the chat before sending it again.".into()))
    }

    pub(crate) fn file_draft(&self, path: &str, caption: &str, photo: bool, mode: &str, place: Place) -> Result<(Draft, String), String> {
        let dirs = self.live().saved.config.files.protected_dirs.clone();
        let o = files::check(path, &self.setup.home, &self.setup.own, &dirs)?;
        let caption = self.finished(caption, mode, 1024)?;
        let local = json!({"@type": "inputFileLocal", "path": o.path.to_string_lossy().trim_start_matches("\\\\?\\")});
        let content = if photo {
            json!({"@type": "inputMessagePhoto", "caption": caption, "photo": {"@type": "inputPhoto", "photo": local, "width": 0, "height": 0}})
        } else {
            json!({"@type": "inputMessageDocument", "caption": caption, "document": {"@type": "inputDocument", "document": local, "disable_content_type_detection": false}})
        };
        let shown = format!("{} ({})\n{}\n\n{}", o.name, bytes(o.size as i64), o.path.to_string_lossy().trim_start_matches("\\\\?\\"), caption["text"].as_str().unwrap_or_default());
        let mark = digest(&o)?;
        Ok((Draft::Send { content, place, file: Some((o, mark)) }, shown.trim_end().into()))
    }

    /// The last things that were sent, newest first: when, to whom, by whom and what.
    pub(crate) fn sent_lately(&self) -> Vec<(i64, String, String, String)> {
        let l = self.live();
        let by = |s: &str| l.sessions.get(s).map_or("an assistant that left".into(), |s| s.label.clone());
        l.recent.iter().rev().map(|r| (r.at, r.to.clone(), by(&r.session), cut(&crate::text::one_line(&r.text), 120))).collect()
    }
}

pub(crate) fn describe(t: &Target) -> String {
    let p = &t.peer;
    let kind = match p.kind {
        _ if p.me => "yourself",
        crate::config::Kind::User => "person",
        crate::config::Kind::Bot => "bot",
        crate::config::Kind::Group => "group",
        crate::config::Kind::Channel => "channel",
    };
    match &p.username {
        Some(u) => format!("{kind}, @{}, number {}", field(u), p.id),
        None => format!("{kind}, number {}", p.id),
    }
}

impl From<Said> for Reply {
    fn from(s: Said) -> Self {
        match s {
            Ok(text) => Self { text, bad: false },
            Err(text) => Self { text, bad: true },
        }
    }
}
