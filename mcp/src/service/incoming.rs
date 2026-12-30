//! What happens when messages arrive: watched chats, chats handed over with /reply, moderators, alarms and
//! away replies. Nothing a stranger writes becomes more here than a text that is passed on.

use super::sending::Place;
use super::{Handed, Job, Note, Pause, Service, long, short};
use crate::config::{Config, Kind, List, Peer, with_footer};
use crate::text::{body, cut, field, minutes, one_line, quoted};
use serde_json::{Value, json};
use std::sync::Arc;

const HANDED: i64 = 120 * 60_000;
const REASON: usize = 300;

/// An alarm for something that needs a person now.
pub(crate) struct Ring {
    pub id: String,
    pub by: String,
    pub chat: i64,
    pub chat_name: String,
    pub message: i64,
    pub reason: String,
    pub tries: u32,
    pub next: i64,
    pub quiet: bool,
    /// Who it counts for when somebody rings too often.
    pub key: String,
    /// The one who rang is told what became of it.
    pub answers: bool,
    pub seen: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RingView {
    pub id: String,
    pub by: String,
    pub chat: i64,
    pub chat_name: String,
    pub reason: String,
}

/// An away reply that gives the user a moment to show up.
pub(crate) struct Held {
    /// Telegram's time of the message, and this PC's when it came.
    pub at: i64,
    pub came: i64,
    pub due: i64,
}

#[derive(Debug, PartialEq)]
enum Bots {
    Stop { all: bool, minutes: Option<i64> },
    Resume { all: bool },
}

/// Only the exact commands count: "/bots stop", "/bots stop 30m", "/bots stop all 2h", "/bots resume [all]".
fn bots(text: &str) -> Option<Bots> {
    let low = text.trim().to_lowercase();
    let mut words = low.split_whitespace();
    if words.next()? != "/bots" {
        return None;
    }
    let what = words.next()?;
    let mut rest: Vec<&str> = words.collect();
    let all = rest.first() == Some(&"all");
    if all {
        rest.remove(0);
    }
    match (what, rest.as_slice()) {
        ("resume", []) => Some(Bots::Resume { all }),
        ("stop", []) => Some(Bots::Stop { all, minutes: None }),
        ("stop", [t]) => {
            let (n, unit) = t.split_at_checked(t.len() - 1)?;
            let n: i64 = n.parse().ok().filter(|n| (1..=9999).contains(n))?;
            let minutes = match unit {
                "m" => n,
                "h" => n * 60,
                _ => return None,
            };
            Some(Bots::Stop { all, minutes: Some(minutes) })
        }
        _ => None,
    }
}

/// "/reply", "/reply what to say" or "/reply stop". Gives the words after it.
fn command<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let t = text.trim();
    let (first, rest) = t.split_once(char::is_whitespace).unwrap_or((t, ""));
    (first.split('@').next()?.eq_ignore_ascii_case(name)).then(|| rest.trim())
}

fn has_word(text: &str, word: &str) -> bool {
    let (t, w) = (text.to_lowercase(), word.trim().to_lowercase());
    let part = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    !w.is_empty() && t.match_indices(&w).any(|(i, _)| !part(t[..i].chars().next_back()) && !part(t[i + w.len()..].chars().next()))
}

pub(super) struct Msg {
    pub(super) chat: i64,
    pub(super) id: i64,
    from: i64,
    pub(super) at: i64,
    text: String,
    typed: bool,
    pub(super) topic: Option<i64>,
    answers: Option<i64>,
}

/// How an assistant is told where to answer.
pub(super) fn placed(peer: &Peer, topic: Option<i64>) -> String {
    format!("{} (chat {}{})", field(&peer.name), peer.id, topic.map(|t| format!(", topic {t}")).unwrap_or_default())
}

impl Msg {
    fn read(m: &Value) -> Option<Self> {
        let plain = m["content"]["@type"] == "messageText";
        Some(Self {
            chat: m["chat_id"].as_i64()?,
            id: m["id"].as_i64()?,
            from: m["sender_id"]["user_id"].as_i64().or(m["sender_id"]["chat_id"].as_i64()).unwrap_or(0),
            at: m["date"].as_i64().unwrap_or(0) * 1000,
            text: body(&m["content"]),
            // Something forwarded was not said here.
            typed: plain && m["forward_info"].is_null(),
            topic: m["topic_id"]["forum_topic_id"].as_i64(),
            answers: m["reply_to"]["message_id"].as_i64().filter(|n| *n != 0),
        })
    }
}

impl Service {
    pub(crate) fn route(&self, v: &Value) {
        let m = &v["message"];
        match v["@type"].as_str().unwrap_or_default() {
            "updateChatReadInbox" => {
                // Read here or on the phone: the user is around.
                let chat = v["chat_id"].as_i64().unwrap_or(0);
                let mut l = self.live();
                if !l.sending.contains_key(&chat) {
                    l.read_at = self.now();
                }
            }
            "updateMessageSendSucceeded" => self.own(m),
            // One still on its way comes again when Telegram has it.
            "updateNewMessage" if m["is_outgoing"] == true => {
                if m["sending_state"].is_null() {
                    self.own(m);
                }
            }
            "updateNewMessage" => {
                if let Some(m) = Msg::read(m) {
                    self.came(&m);
                }
            }
            _ => {}
        }
    }

    /// A message from the user's account, typed somewhere or sent by us.
    fn own(&self, m: &Value) {
        let Some(m) = Msg::read(m) else { return };
        {
            let mut l = self.live();
            if l.ours.contains(&(m.chat, m.id)) || l.sending.contains_key(&m.chat) {
                return;
            }
            let now = self.now();
            l.wrote.insert(m.chat, now);
            l.wrote_at = l.wrote_at.max(m.at);
        }
        if !m.typed {
            return;
        }
        if let Some(Bots::Resume { all }) = bots(&m.text) {
            self.lift((!all).then_some(m.chat), "you");
        } else if self.setup.phone {
            // The assistant on the user's computer takes what is typed as a command. The phone has buttons.
        } else if let Some(words) = command(&m.text, "/reply") {
            self.hand_over(&m, words);
        } else if let Some(words) = command(&m.text, super::asking::NAME) {
            self.wished(&m, words);
        }
    }

    fn hand_over(&self, m: &Msg, words: &str) {
        if self.hand(m.chat, m.topic, words) {
            // The other people in the chat need not see the command.
            let _ = self.td(json!({"@type": "deleteMessages", "chat_id": m.chat, "message_ids": [m.id], "revoke": true}));
        }
    }

    /// Hands a chat to the assistant that takes them, or back to the user when the words are "stop". True if
    /// somebody heard it.
    pub fn hand(&self, chat: i64, topic: Option<i64>, words: &str) -> bool {
        let Ok(peer) = self.peer(chat) else { return false };
        let place = placed(&peer, topic);
        let mut l = self.live();
        if !l.saved.on {
            return false;
        }
        let stop = ["stop", "off", "end", "done"].contains(&words.to_lowercase().as_str());
        let session = if stop {
            l.handed.remove(&chat).map(|h| h.session)
        } else if l.saved.config.listed(List::Blocked, &peer) || peer.secret || self.paused(&l, chat).is_some() {
            None
        } else {
            let desk = l.saved.config.desk_of(&peer).map(super::desk_session);
            let who = l.takers.iter().rev().find(|t| l.sessions.get(*t).is_some_and(|s| s.link.is_some()) && desk.as_ref().is_none_or(|d| d == *t)).cloned();
            if let Some(s) = &who {
                l.handed.insert(chat, Handed { session: s.clone(), until: self.now() + HANDED, topic });
            }
            who
        };
        let Some(session) = session else {
            drop(l);
            if !stop {
                self.note(Note::Tell("No assistant took the chat: none is ready for /reply, or the chat is blocked.".into()));
            }
            return false;
        };
        let text = if stop {
            format!("The user typed /reply stop in {place}. Stop answering there.")
        } else {
            let wish = if words.is_empty() { "They said nothing more: read the latest messages and answer the way they would.".into() } else { format!("What they want: {}", one_line(words)) };
            format!("The user handed you {place} with /reply. {wish}\nRead it with telegram_read_messages and answer with telegram_send_message. New messages there come to you, and your answers go out without asking, until they type /reply stop or two hours are over.")
        };
        let job = (!stop).then(|| Job { chat, topic, wish: Some(one_line(words)) });
        self.tell_job(&mut l, &session, text, job);
        drop(l);
        self.note(Note::Changed);
        true
    }

    fn came(&self, m: &Msg) {
        // Most people use few of these. Then nothing has to be looked up.
        {
            let l = self.live();
            let c = &l.saved.config;
            let watched = l.saved.on && (l.handed.contains_key(&m.chat) || l.sessions.values().any(|s| s.watches.iter().any(|w| w.chat == m.chat)));
            if !watched && !c.away.enabled && c.paging.page_from.is_empty() && c.paging.vip.is_empty() && !c.moderation.enabled {
                return;
            }
        }
        let Ok(peer) = self.peer(m.chat) else { return };
        if peer.secret {
            return;
        }
        if self.moderated(m, &peer) {
            return;
        }
        let rang = self.may_ring(m, &peer);
        let heard = !self.hidden(&peer) && self.pass_on(m, &peer);
        self.maybe_away(m, &peer, rang || heard);
    }

    /// Hands a message to the sessions that listen. True when one of them is there to answer it.
    fn pass_on(&self, m: &Msg, peer: &Peer) -> bool {
        let who: Vec<(String, String)> = {
            let l = self.live();
            let c = &l.saved.config;
            if !l.saved.on || c.listed(List::Blocked, peer) || self.paused(&l, m.chat).is_some() {
                return false;
            }
            let desk = c.desk_of(peer);
            let listed = c.listed(List::AutoReply, peer);
            let handed = l.handed.get(&m.chat).filter(|h| h.topic.is_none() || h.topic == m.topic).map(|h| h.session.clone());
            l.sessions
                .iter()
                .filter(|(_, s)| desk.is_none_or(|d| s.desk.as_deref() == Some(d)))
                .filter_map(|(id, s)| {
                    let w = s.watches.iter().find(|w| listed && w.chat == m.chat && w.from.is_none_or(|f| f == m.from) && w.topic.is_none_or(|t| Some(t) == m.topic));
                    (w.is_some() || handed.as_ref() == Some(id)).then(|| (id.clone(), w.map(|w| w.note.clone()).unwrap_or_default()))
                })
                .collect()
        };
        if who.is_empty() {
            return false;
        }
        let from = self.sender(m.from);
        let mut head = format!("New message from {from} in {}, chat {}, message {}", field(&peer.name), m.chat, short(m.id));
        if let Some(t) = m.topic {
            head += &format!(", topic {t}");
        }
        if let Some(r) = m.answers {
            head += &format!(", answers message {}", short(r));
        }
        let late = self.now() - m.at;
        if late > 10 * 60_000 {
            head += &format!(", sent {} ago", minutes(late));
        }
        let mut l = self.live();
        let mut live = false;
        for (id, note) in who {
            let note = if note.is_empty() { String::new() } else { format!(" (watching because: {})", one_line(&note)) };
            live |= l.sessions.get(&id).is_some_and(|s| s.link.is_some());
            self.tell_job(&mut l, &id, format!("{head}{note}:\n{}", quoted(&m.text)), Some(Job { chat: m.chat, topic: m.topic, wish: None }));
        }
        live
    }

    /// "[id 5] Nimal (@nimal)". The number comes first, because names can be copied.
    pub(crate) fn sender(&self, id: i64) -> String {
        if id < 0 {
            return self.td(json!({"@type": "getChat", "chat_id": id})).map_or(format!("[id {id}]"), |c| format!("[id {id}] {}", field(c["title"].as_str().unwrap_or_default())));
        }
        let Ok(u) = self.td(json!({"@type": "getUser", "user_id": id})) else { return format!("[id {id}]") };
        let name = format!("{} {}", u["first_name"].as_str().unwrap_or_default(), u["last_name"].as_str().unwrap_or_default());
        let user = u["usernames"]["editable_username"].as_str().filter(|n| !n.is_empty()).map(|n| format!(" (@{})", field(n))).unwrap_or_default();
        format!("[id {id}] {}{user}", field(&name))
    }

    // Moderators

    fn moderated(&self, m: &Msg, peer: &Peer) -> bool {
        let c = self.config().moderation;
        let me = self.me();
        if !c.enabled || !m.typed || m.from == me || !c.moderators.contains(&m.from) || c.moderators.contains(&me) {
            return false;
        }
        match bots(&m.text) {
            None => false,
            Some(Bots::Resume { all }) => {
                self.lift((!all).then_some(m.chat), &self.sender(m.from));
                true
            }
            Some(Bots::Stop { all, minutes: n }) => {
                // Counted from when it was written, so one that comes late still ends on time.
                let until = m.at + n.unwrap_or(c.default_minutes).min(c.max_minutes) * 60_000;
                let now = self.now();
                if until <= now {
                    return true;
                }
                let (by, chat) = (self.sender(m.from), (!all).then_some(m.chat));
                let left = minutes(until - now);
                let place = if all { "every chat".into() } else { format!("{} (chat {})", field(&peer.name), m.chat) };
                let mut l = self.live();
                l.saved.pauses.retain(|p| p.chat != chat);
                l.saved.pauses.push(Pause { chat, label: field(&peer.name), at: m.at, until, by: by.clone() });
                l.handed.retain(|c, _| !all && *c != m.chat);
                self.tell_everyone(&mut l, chat, &format!("A moderator paused assistants in {place} for {left}. Stop writing there: it is refused until then. Your watches stay."));
                self.keep(&mut l);
                drop(l);
                self.note(Note::Tell(format!("{by} paused your assistants in {place} for {left}.")));
                self.note(Note::Changed);
                true
            }
        }
    }

    fn tell_everyone(&self, l: &mut super::Live, chat: Option<i64>, text: &str) {
        let all: Vec<String> = l.sessions.iter().filter(|(_, s)| chat.is_none_or(|c| s.watches.iter().any(|w| w.chat == c))).map(|(id, _)| id.clone()).collect();
        all.iter().for_each(|id| self.tell_session(l, id, text.into()));
    }

    /// Ends pauses: one chat's, or all of them.
    pub(crate) fn lift(&self, chat: Option<i64>, by: &str) {
        let mut l = self.live();
        let before = l.saved.pauses.len();
        l.saved.pauses.retain(|p| chat.is_some() && p.chat != chat);
        if l.saved.pauses.len() == before {
            return;
        }
        let place = chat.map_or("every chat".into(), |c| format!("chat {c}"));
        self.tell_everyone(&mut l, chat, &format!("The pause in {place} is over. Go on only with what the user asked for."));
        self.keep(&mut l);
        drop(l);
        if by != "you" {
            self.note(Note::Tell(format!("{by} let your assistants go on in {place}.")));
        }
        self.note(Note::Changed);
    }

    // Alarms

    fn may_ring(&self, m: &Msg, peer: &Peer) -> bool {
        let c = self.config();
        let p = &c.paging;
        let asked = command(&m.text, "/page").filter(|_| m.typed && p.page_from.contains(&m.from));
        let reason = match asked {
            Some(r) => r,
            None if c.among(&p.vip, peer) && p.keywords.iter().any(|k| has_word(&m.text, k)) => &m.text,
            None => return false,
        };
        // Told again after a long break, an alarm is only noise.
        if self.now() - m.at > 15 * 60_000 {
            return false;
        }
        let by = self.sender(m.from);
        let _ = self.ring(&by, &m.from.to_string(), (m.chat, &peer.name), m.id, reason, true);
        true
    }

    pub(crate) fn ring(&self, by: &str, key: &str, (chat, chat_name): (i64, &str), message: i64, reason: &str, answers: bool) -> Result<(), String> {
        let now = self.now();
        let c: Config = self.config();
        let gap = (c.paging.per_sender_minutes * 60_000.) as i64;
        {
            let mut l = self.live();
            if let Some(last) = l.rang.get(key).filter(|t| now - **t < gap) {
                return Err(format!("There was an alarm just now. The next one is possible in {}.", minutes(last + gap - now)));
            }
            l.rang.insert(key.into(), now);
            let id = Self::new_id(&mut l, "r");
            l.rings.push(Ring {
                id,
                by: by.into(),
                chat,
                chat_name: field(chat_name),
                message,
                reason: cut(&one_line(reason), REASON),
                tries: 1,
                next: now + (c.paging.retry_minutes * 60_000.) as i64,
                quiet: false,
                key: key.into(),
                answers,
                seen: false,
            });
        }
        self.note(Note::Ring);
        if answers {
            self.answer(chat, message, "I passed this on as an alarm. You'll hear when it was seen.");
        }
        Ok(())
    }

    /// One of three fixed sentences. The rules about blocked chats hold here too.
    fn answer(&self, chat: i64, message: i64, text: &str) {
        let refused = self.peer(chat).map_or(true, |p| self.config().listed(List::Blocked, &p));
        if !refused {
            let content = json!({"@type": "inputMessageText", "text": {"@type": "formattedText", "text": text, "entities": []}});
            let _ = self.send(chat, content, &Place { reply: Some(message), topic: None });
        }
    }

    pub fn rings(&self) -> Vec<RingView> {
        self.live().rings.iter().filter(|r| !r.quiet).map(|r| RingView { id: r.id.clone(), by: r.by.clone(), chat: r.chat, chat_name: r.chat_name.clone(), reason: r.reason.clone() }).collect()
    }

    /// The user saw an alarm. With minutes, it rings again after them.
    pub fn seen(self: &Arc<Self>, id: &str, again: Option<i64>) {
        let told = {
            let mut l = self.live();
            let Some(at) = l.rings.iter().position(|r| r.id == id) else { return };
            let first = !std::mem::replace(&mut l.rings[at].seen, true);
            let r = match again {
                Some(n) => {
                    let r = &mut l.rings[at];
                    (r.quiet, r.next, r.tries) = (true, self.now() + n * 60_000, 0);
                    (r.chat, r.message, r.answers)
                }
                None => {
                    let r = l.rings.remove(at);
                    // Dealt with, so the same person may ring for the next thing.
                    l.rang.remove(&r.key);
                    (r.chat, r.message, r.answers)
                }
            };
            (first && r.2).then_some(r)
        };
        self.note(Note::Changed);
        if let Some((chat, message, _)) = told {
            let me = self.clone();
            std::thread::spawn(move || me.answer(chat, message, "The alarm was seen."));
        }
    }

    pub(crate) fn tick_rings(&self, now: i64) {
        let p = self.config().paging;
        let (mut again, mut give_up) = (false, vec![]);
        for r in self.live().rings.iter_mut().filter(|r| r.next <= now) {
            if r.quiet || r.tries < p.tries {
                (r.quiet, r.tries) = (false, r.tries + 1);
                r.next = now + (p.retry_minutes * 60_000.) as i64;
                again = true;
            } else {
                // It stays on the screen, without another sound.
                r.next = i64::MAX;
                if r.answers && !r.seen {
                    give_up.push((r.chat, r.message));
                }
            }
        }
        if again {
            self.note(Note::Ring);
        }
        for (chat, message) in give_up {
            self.answer(chat, message, "Nobody has seen the alarm yet. A call may work better.");
        }
    }

    // Away replies

    /// Whether this chat gets a reply now, and which text.
    fn away_text(&self, peer: &Peer, at: i64, waited: i64) -> Option<(String, i64)> {
        let now = self.now();
        let l = self.live();
        let c = &l.saved.config;
        let w = c.away.now(now)?;
        let wrote = l.wrote.get(&peer.id).is_some_and(|t| now - t < c.away.quiet_minutes * 60_000);
        let blocked = crate::config::label(c, peer).starts_with("blocked");
        let no = blocked || c.among(&c.away.skip, peer) || at < w.start || now - at > crate::away::TOO_OLD + waited || wrote || l.handed.contains_key(&peer.id) || self.paused(&l, peer.id).is_some() || !l.saved.log.may(peer.id, &w, now);
        (!no).then(|| (w.schedule.message.clone(), w.schedule.delay_seconds * 1000))
    }

    fn maybe_away(&self, m: &Msg, peer: &Peer, answered: bool) {
        if answered || peer.kind != Kind::User || peer.me || peer.support || peer.id == super::SERVICE_CHAT || self.live().held.contains_key(&peer.id) {
            return;
        }
        let Some((_, wait)) = self.away_text(peer, m.at, 0) else { return };
        if wait == 0 {
            return self.send_away(peer, m.at, 0);
        }
        let now = self.now();
        self.live().held.insert(peer.id, Held { at: m.at, came: now, due: now + wait });
    }

    fn send_away(&self, peer: &Peer, at: i64, waited: i64) {
        let Some((text, _)) = self.away_text(peer, at, waited) else { return };
        let now = self.now();
        let footer = {
            let mut l = self.live();
            // Written down first: a failed send must not lead to a second one.
            l.saved.log.note(peer.id, now);
            self.keep(&mut l);
            l.saved.config.footer.clone()
        };
        let name = self.td(json!({"@type": "getMe"})).ok().and_then(|v| v["first_name"].as_str().map(String::from)).unwrap_or_default();
        let text = with_footer(&text.replace("{name}", &name), &footer);
        let content = json!({"@type": "inputMessageText", "text": {"@type": "formattedText", "text": text, "entities": []}});
        let _ = self.send(peer.id, content, &Place::default());
    }

    pub(crate) fn tick_held(&self, now: i64) {
        let due: Vec<(i64, Held)> = {
            let mut l = self.live();
            let ids: Vec<i64> = l.held.iter().filter(|(_, h)| h.due <= now).map(|(id, _)| *id).collect();
            let all: Vec<_> = ids.into_iter().filter_map(|id| Some((id, l.held.remove(&id)?))).collect();
            // The user read something or wrote somewhere meanwhile, so they can answer themselves.
            all.into_iter().filter(|(_, h)| l.read_at < h.came && l.wrote_at < h.at).collect()
        };
        for (id, h) in due {
            if let Ok(p) = self.peer(id) {
                self.send_away(&p, h.at, h.due - h.came);
            }
        }
    }

    pub(crate) fn history(&self, chat: i64, topic: Option<i64>, before: i64, limit: i64) -> Result<Vec<Value>, String> {
        let mut all: Vec<Value> = Vec::new();
        let mut from = long(before);
        // TDLib may give fewer than asked for, the more so when it has little of the chat on this PC.
        for _ in 0..6 {
            let left = limit - all.len() as i64;
            if left <= 0 {
                break;
            }
            let v = match topic {
                Some(t) => self.td(json!({"@type": "getForumTopicHistory", "chat_id": chat, "forum_topic_id": t, "from_message_id": from, "offset": 0, "limit": left}))?,
                None => self.td(json!({"@type": "getChatHistory", "chat_id": chat, "from_message_id": from, "offset": 0, "limit": left, "only_local": false}))?,
            };
            let more: Vec<Value> = v["messages"].as_array().into_iter().flatten().filter(|m| m.is_object()).cloned().collect();
            let Some(last) = more.last().and_then(|m| m["id"].as_i64()) else { break };
            from = last;
            all.extend(more);
        }
        all.reverse();
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_commands_count() {
        assert_eq!(bots(" /Bots  STOP 30m "), Some(Bots::Stop { all: false, minutes: Some(30) }));
        assert_eq!(bots("/bots stop all 2h"), Some(Bots::Stop { all: true, minutes: Some(120) }));
        assert_eq!(bots("/bots resume"), Some(Bots::Resume { all: false }));
        for no in ["/bots", "/botsstop", "/bots stop now", "/bots stop 0m", "please /bots stop", "/bots resume 5m", "/bots stop 5é"] {
            assert_eq!(bots(no), None, "{no}");
        }
        assert_eq!(command("/reply say hi", "/reply"), Some("say hi"));
        assert_eq!(command("/Reply@x", "/reply"), Some(""));
        assert_eq!(command("/replying", "/reply"), None);
    }

    #[test]
    fn whole_words_only() {
        assert!(has_word("Prod is DOWN!", "down") && has_word("asap", "ASAP"));
        assert!(!has_word("download it", "down") && !has_word("x", " "));
    }
}
