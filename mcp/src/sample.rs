//! A made-up account for looking around and for the tests. It answers the few requests assistants need and
//! sends nothing anywhere.

use crate::service::Telegram;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Mutex;
use telelink_core::{ChatKind, Engine, Filter};

type Sending = Box<dyn Fn(i64, &str) + Send + Sync>;

struct Chat {
    info: Value,
    messages: Vec<Value>,
}

pub struct Sample {
    chats: Mutex<BTreeMap<i64, Chat>>,
    order: Vec<i64>,
    me: i64,
    sent: Sending,
}

fn error(text: &str) -> Value {
    json!({"@type": "error", "code": 400, "message": text})
}

impl Sample {
    /// The chats of the sample account on the screen. `sent` shows there what an assistant sends.
    pub fn of(e: &Engine, sent: impl Fn(i64, &str) + Send + Sync + 'static) -> Self {
        let mut s = Self::empty(e.my_id(), sent);
        for c in e.chats(Filter::All) {
            let kind = match c.kind {
                ChatKind::Group => "group",
                ChatKind::Channel => "channel",
                ChatKind::Bot => "bot",
                _ => "user",
            };
            s.add(c.id, &c.title, kind, i64::from(c.unread));
            for m in e.messages(c.id) {
                let from = if m.outgoing { s.me } else { c.id };
                s.put(c.id, from, &m.text, m.time);
            }
        }
        s
    }

    pub(crate) fn empty(me: i64, sent: impl Fn(i64, &str) + Send + Sync + 'static) -> Self {
        let mut s = Self { chats: Mutex::default(), order: vec![], me, sent: Box::new(sent) };
        s.add(me, "You", "user", 0);
        s
    }

    pub(crate) fn add(&mut self, id: i64, title: &str, kind: &str, unread: i64) {
        let of = match kind {
            "user" | "bot" => json!({"@type": "chatTypePrivate", "user_id": id}),
            "secret" => json!({"@type": "chatTypeSecret", "user_id": id}),
            _ => json!({"@type": "chatTypeSupergroup", "supergroup_id": id, "is_channel": kind == "channel"}),
        };
        let info = json!({"@type": "chat", "id": id, "title": title, "type": of, "unread_count": unread, "bot": kind == "bot", "last_read_outbox_message_id": 0});
        self.chats.lock().unwrap_or_else(|e| e.into_inner()).insert(id, Chat { info, messages: vec![] });
        self.order.push(id);
    }

    /// Adds a message and gives it back the way TDLib tells about it.
    pub(crate) fn put(&self, chat: i64, from: i64, text: &str, time: i64) -> Value {
        let mut all = self.chats.lock().unwrap_or_else(|e| e.into_inner());
        let Some(c) = all.get_mut(&chat) else { return error("Chat not found") };
        let id = c.messages.last().and_then(|m| m["id"].as_i64()).unwrap_or(0) + (1 << 20);
        let m = json!({
            "@type": "message", "id": id, "chat_id": chat, "is_outgoing": from == self.me, "date": time, "can_be_saved": true,
            "sender_id": {"@type": "messageSenderUser", "user_id": from}, "content": {"@type": "messageText", "text": {"text": text}}
        });
        c.messages.push(m.clone());
        m
    }

    /// The same in a topic of a group.
    #[cfg(all(test, feature = "phone"))]
    pub(crate) fn put_in(&self, chat: i64, topic: i64, from: i64, text: &str, time: i64) -> Value {
        let id = self.put(chat, from, text, time)["id"].clone();
        let mut all = self.chats.lock().unwrap();
        let m = all.get_mut(&chat).and_then(|c| c.messages.iter_mut().find(|m| m["id"] == id)).unwrap();
        m["topic_id"] = json!({"@type": "messageTopicForum", "forum_topic_id": topic});
        m.clone()
    }

    #[cfg(test)]
    pub(crate) fn texts(&self, chat: i64) -> Vec<String> {
        self.chats.lock().unwrap()[&chat].messages.iter().map(|m| m["content"]["text"]["text"].as_str().unwrap_or_default().into()).collect()
    }
}

impl Telegram for Sample {
    fn ask(&self, r: Value) -> Value {
        let chat = r["chat_id"].as_i64().unwrap_or(0);
        let id = r["message_id"].as_i64().unwrap_or(0);
        let mut all = self.chats.lock().unwrap_or_else(|e| e.into_inner());
        let named = |all: &BTreeMap<i64, Chat>, q: &str| all.iter().filter(|(_, c)| c.info["title"].as_str().is_some_and(|t| t.to_lowercase().contains(&q.to_lowercase()))).map(|(id, _)| *id).collect::<Vec<_>>();
        match r["@type"].as_str().unwrap_or_default() {
            "getMe" => json!({"@type": "user", "id": self.me, "first_name": "Sample"}),
            "getChats" => json!({"chat_ids": self.order}),
            "getChat" => all.get(&chat).map_or(error("Chat not found"), |c| c.info.clone()),
            "createPrivateChat" => all.get(&r["user_id"].as_i64().unwrap_or(0)).map_or(error("User not found"), |c| c.info.clone()),
            "getUser" => match all.get(&r["user_id"].as_i64().unwrap_or(0)) {
                Some(c) => json!({"@type": "user", "id": c.info["id"], "first_name": c.info["title"], "last_name": "", "usernames": c.info["usernames"],
                    "type": {"@type": if c.info["bot"] == true { "userTypeBot" } else { "userTypeRegular" }}}),
                None => error("User not found"),
            },
            "getSupergroup" => json!({"@type": "supergroup", "is_forum": false}),
            "searchChats" | "searchPublicChats" => json!({"chat_ids": named(&all, r["query"].as_str().unwrap_or_default())}),
            "searchContacts" => json!({"user_ids": []}),
            "searchPublicChat" => error("Chat not found"),
            "getChatHistory" | "getForumTopicHistory" => {
                let Some(c) = all.get(&chat) else { return error("Chat not found") };
                let (from, most) = (r["from_message_id"].as_i64().unwrap_or(0), r["limit"].as_u64().unwrap_or(0) as usize);
                let there = |m: &&Value| r["forum_topic_id"].is_null() || m["topic_id"]["forum_topic_id"] == r["forum_topic_id"];
                let some: Vec<_> = c.messages.iter().rev().filter(there).filter(|m| from == 0 || m["id"].as_i64().unwrap_or(0) < from).take(most).cloned().collect();
                json!({"@type": "messages", "messages": some})
            }
            "getMessage" => all.get(&chat).and_then(|c| c.messages.iter().find(|m| m["id"] == id)).cloned().unwrap_or_else(|| error("Message not found")),
            "parseMarkdown" => r["text"].clone(),
            "parseTextEntities" => json!({"@type": "formattedText", "text": r["text"], "entities": []}),
            "sendMessage" => {
                let c = &r["input_message_content"];
                let text = c["text"]["text"].as_str().or(c["caption"]["text"].as_str()).unwrap_or_default().to_owned();
                drop(all);
                (self.sent)(chat, &text);
                let last = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64);
                let mut m = self.put(chat, self.me, &text, last);
                if r["topic_id"].is_object() {
                    m["topic_id"] = r["topic_id"].clone();
                    if let Some(kept) = self.chats.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&chat).and_then(|c| c.messages.last_mut()) {
                        *kept = m.clone();
                    }
                }
                m
            }
            "editMessageText" => {
                let Some(m) = all.get_mut(&chat).and_then(|c| c.messages.iter_mut().find(|m| m["id"] == id)) else { return error("Message not found") };
                m["content"]["text"] = r["input_message_content"]["text"].clone();
                m.clone()
            }
            "deleteMessages" => {
                if let (Some(c), Some(gone)) = (all.get_mut(&chat), r["message_ids"].as_array()) {
                    c.messages.retain(|m| !gone.contains(&m["id"]));
                }
                json!({"@type": "ok"})
            }
            "viewMessages" => json!({"@type": "ok"}),
            _ => error("Sample chats cannot do this."),
        }
    }
}
