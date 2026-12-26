//! Search that answers at once. What is on this device is looked through first, and what the
//! server finds is added when it arrives, so a slow connection never holds the list back.

use super::*;
use std::collections::HashSet;

/// Texts read from this device's own message store. Kept in memory only.
#[derive(Default)]
pub(super) struct Index {
    notes: HashMap<i64, BTreeMap<i64, Note>>,
    /// Chats read from the newest message to the oldest one on this device.
    whole: HashSet<i64>,
    warmed: bool,
    /// Requests of the first reading that are still out.
    reading: usize,
}

struct Note {
    sender: String,
    text: String,
    low: String,
    time: i64,
    outgoing: bool,
}

pub(super) struct Hunt {
    chat: Option<i64>,
    query: String,
    words: Vec<String>,
    answer: Arc<dyn Found>,
    got: Mutex<Got>,
}

#[derive(Default)]
struct Got {
    /// Chats TDLib knows by their username.
    known: Vec<i64>,
    public: Vec<i64>,
    /// The server also finds other forms of a word, so its results are kept as they are.
    hits: HashSet<(i64, i64)>,
    waiting: usize,
    told: Option<Instant>,
}

/// How many chats are read in advance, and how many pages of 100 messages of each.
const CHATS: usize = 60;
const PAGES: usize = 3;
/// How far back one chat is read when the user searches in it.
const DEEP: usize = 200;
const PAUSE: Duration = Duration::from_millis(90);

impl Index {
    pub fn add(&mut self, m: &MessageRow) {
        let name = m.media.as_ref().map(|f| f.name.as_str()).unwrap_or_default();
        let text = match (m.text.is_empty(), name.is_empty()) {
            (false, false) if m.text != name => format!("{name}, {}", m.text),
            (true, _) => name.to_owned(),
            _ => m.text.clone(),
        };
        if text.is_empty() || m.once || m.body == Body::Notice {
            return;
        }
        let low = text.to_lowercase();
        self.notes.entry(m.chat_id).or_default().insert(m.id, Note { sender: m.sender.clone(), text, low, time: m.time, outgoing: m.outgoing });
    }

    pub fn forget(&mut self, chat: i64, id: i64) {
        if let Some(n) = self.notes.get_mut(&chat) {
            n.remove(&id);
        }
    }
}

/// How well a name fits, smaller is better.
fn fit(name: &str, h: &Hunt) -> Option<u8> {
    let low = name.to_lowercase();
    if !h.words.iter().all(|w| low.contains(w)) {
        return None;
    }
    Some(match h.words.first() {
        Some(w) if low.starts_with(w) => 0,
        Some(w) if low.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(w)) => 1,
        _ => 2,
    })
}

#[uniffi::export]
impl Engine {
    /// Reads recent messages from this device so the first search is quick too.
    pub fn prepare_search(&self) {
        self.inner.warm();
    }

    /// Finds chats, people and messages. `answer` hears back at once and again as more turns up.
    /// Ask with `online` false on every key and once more with true when typing pauses.
    pub fn search(&self, query: String, online: bool, answer: Arc<dyn Found>) {
        self.inner.warm();
        let Some(h) = self.inner.hunt(None, query, answer) else { return };
        if !self.inner.config.demo {
            self.inner.part(&h, json!({"@type": "searchChats", "query": h.query, "limit": 20}), |_, h, v| {
                lock(&h.got).known.extend(v["chat_ids"].as_array().into_iter().flatten().map(int));
            });
            if online && h.query.chars().count() > 1 {
                self.inner.part(&h, json!({"@type": "searchMessages", "query": h.query, "offset": "", "limit": 50}), |me, h, v| me.keep(h, v));
                self.inner.part(&h, json!({"@type": "searchChatsOnServer", "query": h.query, "limit": 20}), |_, h, v| {
                    lock(&h.got).known.extend(v["chat_ids"].as_array().into_iter().flatten().map(int));
                });
                if h.query.chars().count() > 3 {
                    self.inner.part(&h, json!({"@type": "searchPublicChats", "query": h.query}), |_, h, v| {
                        lock(&h.got).public.extend(v["chat_ids"].as_array().into_iter().flatten().map(int));
                    });
                }
            }
        }
        self.inner.tell(&h, true);
    }

    /// Finds text in one chat, newest first. Works like `search`.
    pub fn find_in_chat(&self, chat_id: i64, query: String, online: bool, answer: Arc<dyn Found>) {
        let Some(h) = self.inner.hunt(Some(chat_id), query, answer) else { return };
        if !self.inner.config.demo {
            if !lock(&self.inner.index).whole.contains(&chat_id) {
                lock(&h.got).waiting += 1;
                self.inner.dig(h.clone(), chat_id, 0, DEEP);
            }
            let secret = lock(&self.inner.state).chats.get(&chat_id).is_some_and(|c| c.secret != 0);
            if secret {
                self.inner.part(&h, json!({"@type": "searchSecretMessages", "chat_id": chat_id, "query": h.query, "offset": "", "limit": 50}), |me, h, v| me.keep(h, v));
            } else if online {
                self.inner.part(&h, json!({
                    "@type": "searchChatMessages", "chat_id": chat_id, "query": h.query, "from_message_id": 0, "offset": 0, "limit": 50
                }), |me, h, v| me.keep(h, v));
            }
        }
        self.inner.tell(&h, true);
    }

    /// Stops answering, for when the search is closed.
    pub fn stop_search(&self) {
        *lock(&self.inner.hunting) = None;
    }

    /// Shows a message however far back it is. Returns true when it is loaded already.
    pub fn go_to(&self, chat_id: i64, message_id: i64) -> bool {
        {
            let mut s = lock(&self.inner.state);
            if self.inner.config.demo || s.messages.get(&chat_id).is_some_and(|m| m.contains_key(&message_id)) {
                return true;
            }
            // The messages in between are not loaded, so this part of the chat stands by itself.
            s.messages.remove(&chat_id);
            s.apart.insert(chat_id);
        }
        self.inner.window(chat_id, message_id, -25);
        false
    }

    /// True while the newest messages of the chat are not the ones shown.
    pub fn is_apart(&self, chat_id: i64) -> bool {
        lock(&self.inner.state).apart.contains(&chat_id)
    }

    pub fn load_newer(&self, chat_id: i64) {
        let last = {
            let s = lock(&self.inner.state);
            if !s.apart.contains(&chat_id) {
                return;
            }
            s.messages.get(&chat_id).and_then(|m| m.keys().next_back().copied())
        };
        if let Some(last) = last {
            self.inner.window(chat_id, last, -49);
        }
    }

    /// Back to the newest messages.
    pub fn go_to_newest(&self, chat_id: i64) {
        if lock(&self.inner.state).rejoin(chat_id) {
            for only_local in [true, false] {
                self.inner.history(chat_id, 0, only_local);
            }
        }
    }
}

impl Inner {
    fn hunt(&self, chat: Option<i64>, query: String, answer: Arc<dyn Found>) -> Option<Arc<Hunt>> {
        let query = query.trim().to_owned();
        let words: Vec<_> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
        if words.is_empty() {
            *lock(&self.hunting) = None;
            answer.found(Findings { done: true, ..Default::default() });
            return None;
        }
        let h = Arc::new(Hunt { chat, query, words, answer, got: Mutex::default() });
        *lock(&self.hunting) = Some(h.clone());
        if self.config.demo {
            let mut index = lock(&self.index);
            let s = lock(&self.state);
            s.messages.values().flat_map(|m| m.values()).for_each(|m| index.add(m));
        }
        Some(h)
    }

    fn hunted(&self, h: &Arc<Hunt>) -> bool {
        lock(&self.hunting).as_ref().is_some_and(|now| Arc::ptr_eq(now, h))
    }

    /// One request of a search. A failed one just adds nothing.
    fn part(&self, h: &Arc<Hunt>, request: Value, take: impl FnOnce(&Inner, &Hunt, &Value) + Send + 'static) {
        lock(&h.got).waiting += 1;
        let h = h.clone();
        self.call(request, move |me, v| {
            take(me, &h, v);
            lock(&h.got).waiting -= 1;
            me.tell(&h, true);
        });
    }

    fn keep(&self, h: &Hunt, v: &Value) {
        let rows = self.learn(v);
        lock(&h.got).hits.extend(rows);
    }

    /// Adds messages to the index and returns which ones they were.
    pub(super) fn learn(&self, v: &Value) -> Vec<(i64, i64)> {
        let s = lock(&self.state);
        let rows: Vec<_> = v["messages"].as_array().into_iter().flatten().filter(|m| m.is_object()).map(|m| message(&s, m)).collect();
        drop(s);
        let mut index = lock(&self.index);
        rows.iter().map(|m| { index.add(m); (m.chat_id, m.id) }).collect()
    }

    fn stored(&self, chat: i64, from: i64, then: impl FnOnce(&Inner, &Value) + Send + 'static) {
        self.call(json!({
            "@type": "getChatHistory", "chat_id": chat, "from_message_id": from, "offset": 0, "limit": 100, "only_local": true
        }), then);
    }

    fn warm(&self) {
        if self.config.demo || lock(&self.state).login != Some(Login::Ready) {
            return;
        }
        let ids: Vec<_> = {
            let mut index = lock(&self.index);
            if index.warmed {
                return;
            }
            index.warmed = true;
            let s = lock(&self.state);
            let mut all: Vec<_> = s.chats.iter().filter(|(_, c)| c.secret == 0 && c.time > 0).map(|(id, c)| (c.time, *id)).collect();
            all.sort_unstable_by(|a, b| b.cmp(a));
            all.truncate(CHATS);
            index.reading = all.len();
            all.into_iter().map(|(_, id)| id).collect()
        };
        for id in ids {
            self.read_ahead(id, 0, PAGES);
        }
    }

    fn read_ahead(&self, chat: i64, from: i64, left: usize) {
        self.stored(chat, from, move |me, v| {
            let last = me.learn(v).last().map(|m| m.1);
            match last {
                Some(last) if left > 1 && last != from => me.read_ahead(chat, last, left - 1),
                _ => lock(&me.index).reading -= 1,
            }
            let now = lock(&me.hunting).clone();
            if let Some(h) = now.filter(|h| h.chat.is_none()) {
                let end = lock(&me.index).reading == 0;
                me.tell(&h, end);
            }
        });
    }

    /// Reads one chat backwards as long as the user still searches in it.
    fn dig(&self, h: Arc<Hunt>, chat: i64, from: i64, left: usize) {
        self.stored(chat, from, move |me, v| {
            let failed = kind(v) == "error";
            let last = me.learn(v).last().map(|m| m.1).filter(|l| *l != from);
            match last {
                Some(last) if left > 1 => {
                    if me.hunted(&h) {
                        me.tell(&h, false);
                        me.dig(h, chat, last, left - 1);
                    }
                }
                _ => {
                    if !failed {
                        lock(&me.index).whole.insert(chat);
                    }
                    lock(&h.got).waiting -= 1;
                    me.tell(&h, true);
                }
            }
        });
    }

    /// Sends what is known now. Without `must` it keeps quiet when it has just spoken.
    fn tell(&self, h: &Arc<Hunt>, must: bool) {
        if !self.hunted(h) {
            return;
        }
        let (known, public, hits, waiting) = {
            let mut g = lock(&h.got);
            if !must && g.told.is_some_and(|t| t.elapsed() < PAUSE) {
                return;
            }
            g.told = Some(Instant::now());
            (g.known.clone(), g.public.clone(), g.hits.clone(), g.waiting)
        };
        let mut out = Findings::default();
        // The index is always locked before the state.
        let index = lock(&self.index);
        out.done = waiting == 0 && (h.chat.is_some() || index.reading == 0);
        let s = lock(&self.state);
        if h.chat.is_none() {
            let mut chats: Vec<_> = s.chats.iter().filter(|(_, c)| c.order != 0 || c.archive_order != 0).filter_map(|(id, c)| {
                let rank = fit(&s.title(c), h).or(known.contains(id).then_some(3))?;
                Some((rank, std::cmp::Reverse(c.order.max(c.archive_order)), *id))
            }).collect();
            chats.sort_unstable();
            out.chats = chats.iter().take(30).filter_map(|c| s.row(c.2)).collect();
            let with: HashSet<_> = chats.iter().filter_map(|c| s.chats.get(&c.2)).filter(|c| c.secret == 0).map(|c| c.user_id).collect();
            let mut people: Vec<_> = s.contacts.iter().filter(|id| !with.contains(id))
                .filter_map(|id| s.users.get(id).and_then(|u| Some((fit(&u.name, h)?, u.name.clone(), *id, u.online)))).collect();
            people.sort_unstable();
            out.people = people.into_iter().take(20).map(|(_, name, user_id, online)| Person {
                user_id, name, online, avatar: s.chats.get(&user_id).and_then(|c| c.avatar.clone()),
            }).collect();
            out.public = public.iter().filter(|id| !chats.iter().any(|c| c.2 == **id)).filter_map(|id| s.row(*id)).collect();
        }
        let mut found = Vec::new();
        // What is behind a lock does not turn up in a search over everything.
        for (chat, notes) in index.notes.iter().filter(|(c, _)| h.chat.is_some() || !s.locked.contains(c)) {
            let Some(c) = s.chats.get(chat) else { continue };
            if h.chat.map_or(c.secret != 0, |only| only != *chat) {
                continue;
            }
            found.extend(notes.iter().filter(|(id, n)| h.words.iter().all(|w| n.low.contains(w)) || hits.contains(&(*chat, **id))).map(|(id, n)| (n.time, *id, *chat, n)));
        }
        found.sort_unstable_by_key(|f| std::cmp::Reverse((f.0, f.1)));
        out.messages = found.into_iter().take(if h.chat.is_some() { 200 } else { 60 }).filter_map(|(time, message_id, chat_id, n)| {
            let c = s.chats.get(&chat_id)?;
            Some(Hit {
                chat_id, message_id, chat: s.title(c), avatar: c.avatar.clone(), sender: n.sender.clone(),
                text: near(&n.text, &h.words), time, outgoing: n.outgoing,
            })
        }).collect();
        drop(s);
        drop(index);
        out.chats = self.shown(out.chats);
        out.public = self.shown(out.public);
        h.answer.found(out);
    }

    fn window(&self, chat_id: i64, from: i64, offset: i64) {
        let extra = json!({"about": "history", "chat": chat_id, "window": true, "newer": offset == -49, "from": from});
        self.read(chat_id, from, offset, false, extra);
    }
}

/// A long message is shown from a little before the word that was found.
fn near(text: &str, words: &[String]) -> String {
    let line = text.replace('\n', " ");
    // Lower case can be longer or shorter than the text itself, so characters are counted, not bytes.
    let low = line.to_lowercase();
    let at = words.iter().filter_map(|w| low.find(w.as_str())).min().map_or(0, |b| low[..b].chars().count());
    if at < 50 {
        return line.chars().take(300).collect();
    }
    let cut: String = line.chars().skip(at - 30).take(300).collect();
    format!("…{}", cut.split_once(' ').map_or(cut.as_str(), |c| c.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_start_near_the_word() {
        let long = format!("{} the red fort at sunset", "word ".repeat(40));
        let shown = near(&long, &["fort".into()]);
        assert!(shown.starts_with('…') && shown.contains("fort") && shown.len() < 90, "{shown}");
        assert_eq!(near("the fort", &["fort".into()]), "the fort");
        // Letters that change length in lower case must not break it.
        near(&"İ".repeat(80), &["i".into()]);
    }
}
