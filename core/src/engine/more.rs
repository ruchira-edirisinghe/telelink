//! What a message, a mention or a link leads to, and the smaller things a chat can do.

use super::*;

/// The topic a message belongs to, or the post it is a comment on.
pub(super) fn thread_of(m: &Value) -> i64 {
    let t = &m["topic_id"];
    match kind(t) {
        "messageTopicForum" => int(&t["forum_topic_id"]),
        "messageTopicThread" => int(&t["message_thread_id"]),
        _ => 0,
    }
}

/// How often a message was seen, and how many answers it has.
pub(super) fn counts(info: &Value) -> (u32, u32) {
    (int(&info["view_count"]).max(0) as u32, int(&info["reply_info"]["reply_count"]).max(0) as u32)
}

/// Who wrote a forwarded message first, and which message it was.
pub(super) fn origin(m: &Value) -> (i64, i64) {
    let v = &m["forward_info"]["origin"];
    match kind(v) {
        "messageOriginUser" => (int(&v["sender_user_id"]), 0),
        "messageOriginChat" => (int(&v["sender_chat_id"]), 0),
        "messageOriginChannel" => (int(&v["chat_id"]), int(&v["message_id"])),
        _ => (0, 0),
    }
}

fn users_in(v: &Value, out: &mut Vec<i64>) {
    match v {
        Value::Array(all) => all.iter().for_each(|v| users_in(v, out)),
        Value::Object(all) => {
            for (key, v) in all {
                match key.as_str() {
                    "user_id" | "approver_user_id" => out.push(int(v)),
                    _ => users_in(v, out),
                }
            }
        }
        _ => {}
    }
}

#[uniffi::export]
impl Engine {
    /// Somebody's name and picture, for the pages that only know their number.
    pub fn person(&self, id: i64) -> Person {
        lock(&self.inner.state).person(id)
    }

    /// Shows who a mention means. A group's or channel's name opens it.
    pub fn open_name(&self, name: String) {
        self.inner.open_name(&name);
    }

    /// Opens a link from a message. `shown` is what the link looked like: when it said something else, the user is asked first.
    pub fn open_link(&self, url: String, shown: String) {
        if let Some(address) = url.strip_prefix("mailto:").or_else(|| url.strip_prefix("tel:")) {
            return self.inner.emit(Change::Copy { text: address.into(), said: "Copied".into() });
        }
        let Some(url) = crate::safe_link(url) else { return };
        let bare = |u: &str| u.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_lowercase();
        let honest = shown.is_empty() || bare(&url) == bare(shown.trim());
        let low = bare(&url);
        let own = low.starts_with("tg://") || ["t.me/", "telegram.me/", "telegram.dog/"].iter().any(|h| low.starts_with(h));
        let web = move |me: &Inner, url: String| me.emit(if honest { Change::Browse { url } } else { Change::Web { url } });
        if !own || self.inner.config.demo {
            return web(&self.inner, url);
        }
        self.inner.call(json!({"@type": "getInternalLinkType", "link": url}), move |me, v| match kind(v) {
            "internalLinkTypePublicChat" => me.open_name(&text(&v["chat_username"])),
            "internalLinkTypeSavedMessages" => {
                let id = lock(&me.state).me;
                me.call(json!({"@type": "createPrivateChat", "user_id": id, "force": false}), opened);
            }
            "internalLinkTypeBotStart" => {
                let start = text(&v["start_parameter"]);
                me.call(json!({"@type": "searchPublicChat", "username": v["bot_username"]}), move |me, c| {
                    let (chat, bot) = (int(&c["id"]), int(&c["type"]["user_id"]));
                    if bot == 0 {
                        return me.emit(Change::Problem { text: "That bot does not exist.".into() });
                    }
                    me.emit(Change::Opened { chat_id: chat });
                    // Only a link that carries something for the bot starts it; the button in the chat does it otherwise.
                    if !start.is_empty() {
                        me.ask("send", json!({"@type": "sendBotStartMessage", "bot_user_id": bot, "chat_id": chat, "parameter": start}));
                    }
                });
            }
            "internalLinkTypeMessage" => me.call(json!({"@type": "getMessageLinkInfo", "url": v["url"]}), |me, v| {
                let (chat_id, message_id) = (int(&v["chat_id"]), int(&v["message"]["id"]));
                match (chat_id, message_id) {
                    (0, _) => me.emit(Change::Problem { text: "You can't see that message. It may be in a private group.".into() }),
                    (_, 0) => me.emit(Change::Opened { chat_id }),
                    _ => me.emit(Change::OpenedAt { chat_id, message_id }),
                }
            }),
            "internalLinkTypeChatInvite" => {
                let url = text(&v["invite_link"]);
                me.call(json!({"@type": "checkChatInviteLink", "invite_link": url}), move |me, v| {
                    if kind(v) == "error" {
                        return me.emit(Change::Problem { text: "This invite link does not work any more.".into() });
                    }
                    let chat_id = int(&v["chat_id"]);
                    if chat_id != 0 && int(&v["accessible_for"]) == 0 {
                        return me.emit(Change::Opened { chat_id });
                    }
                    me.emit(Change::Invited { invite: Invite {
                        url,
                        title: text(&v["title"]),
                        about: text(&v["description"]),
                        members: int(&v["member_count"]).max(0) as u32,
                        channel: kind(&v["type"]) == "inviteLinkChatTypeChannel",
                        asks: v["creates_join_request"] == true,
                    } });
                });
            }
            "internalLinkTypeStickerSet" => me.call(json!({"@type": "searchStickerSet", "name": v["sticker_set_name"], "ignore_cache": false}), |me, v| {
                let title = text(&v["title"]);
                if title.is_empty() {
                    return me.emit(Change::Problem { text: "These stickers don't exist any more.".into() });
                }
                if kind(&v["sticker_type"]) == "stickerTypeCustomEmoji" {
                    return me.emit(Change::Go { page: format!("sets/find/{}", title.replace('/', " ")) });
                }
                me.absorb(v, 0);
                let pack = super::stickers::pack(v);
                let id = pack.id;
                lock(&me.state).sticker_packs.insert(id, pack);
                me.emit(Change::Pack { id });
            }),
            "internalLinkTypeProxy" => {
                let proxy = v["proxy"].clone();
                me.call(json!({"@type": "addProxy", "proxy": proxy, "enable": false, "comment": ""}), |me, _| me.emit(Change::Go { page: "proxy".into() }));
            }
            _ => web(me, url),
        });
    }

    /// Follows a row of a page that leads out of the pages. Returns false if the app has to do it.
    pub fn follow(&self, to: String) -> bool {
        let Some((what, rest)) = to.split_once(':') else { return false };
        let (first, second) = rest.split_once('/').unwrap_or((rest, ""));
        let id = first.parse().unwrap_or(0i64);
        match what {
            "chat" => self.inner.emit(Change::Opened { chat_id: id }),
            "talk" => self.open_person(id),
            "at" => self.inner.emit(Change::OpenedAt { chat_id: id, message_id: second.parse().unwrap_or(0) }),
            "copy" => self.inner.emit(Change::Copy { text: rest.into(), said: "Copied".into() }),
            "thread" => {
                let (topic, title) = second.split_once('/').unwrap_or((second, ""));
                match topic.parse().unwrap_or(0) {
                    0 => self.close_thread(id),
                    topic => self.open_thread(id, topic, title.into()),
                }
                self.inner.emit(Change::Opened { chat_id: id });
            }
            _ => return false,
        }
        true
    }

    // Topics and comments

    pub fn thread(&self, chat_id: i64) -> Option<Thread> {
        lock(&self.inner.state).threads.get(&chat_id).cloned()
    }

    /// Shows one topic of a group instead of the whole chat.
    pub fn open_thread(&self, chat_id: i64, id: i64, title: String) {
        self.inner.enter(chat_id, Some(Thread { id, title, comments: false }));
    }

    pub fn close_thread(&self, chat_id: i64) {
        if self.thread(chat_id).is_some() {
            self.inner.enter(chat_id, None);
        }
    }

    /// The comments under a post, in the channel's discussion group.
    pub fn open_comments(&self, chat_id: i64, message_id: i64) {
        if self.inner.config.demo {
            return self.inner.emit(Change::Problem { text: "Comments need a real account.".into() });
        }
        self.inner.call(json!({"@type": "getMessageThread", "chat_id": chat_id, "message_id": message_id}), |me, v| {
            let (chat_id, id) = (int(&v["chat_id"]), int(&v["message_thread_id"]));
            if chat_id == 0 {
                return me.emit(Change::Problem { text: "This post can't be commented on.".into() });
            }
            me.enter(chat_id, Some(Thread { id, title: "Comments".into(), comments: true }));
            me.emit(Change::Opened { chat_id });
        });
    }

    // Pinned messages

    /// The pinned messages of an open chat, the newest first.
    pub fn pins(&self, chat_id: i64) -> Vec<MessageRow> {
        let s = lock(&self.inner.state);
        if self.inner.config.demo {
            return s.messages.get(&chat_id).into_iter().flat_map(|l| l.values().rev()).filter(|m| m.pinned).cloned().collect();
        }
        s.pins.get(&chat_id).cloned().unwrap_or_default()
    }

    pub fn unpin_message(&self, chat_id: i64, message_id: i64) {
        if self.inner.config.demo {
            return self.inner.demo_edit(chat_id, message_id, |m| m.pinned = false);
        }
        self.inner.ask("send", json!({"@type": "unpinChatMessage", "chat_id": chat_id, "message_id": message_id}));
    }

    pub fn unpin_all(&self, chat_id: i64) {
        self.inner.ask("send", json!({"@type": "unpinAllChatMessages", "chat_id": chat_id}));
    }

    // While writing

    /// Looks for people, tags or emoji that fit the word being typed; an empty word clears them. `Change::Hints` follows.
    pub fn look_for(&self, chat_id: i64, word: String) {
        let keep = move |me: &Inner, all: Vec<Hint>| {
            {
                let mut s = lock(&me.state);
                if s.hints.0 == chat_id && s.hints.1 == all {
                    return;
                }
                s.hints = (chat_id, all);
            }
            me.emit(Change::Hints { chat_id });
        };
        let mut letters = word.chars();
        match (letters.next(), letters.as_str().to_owned()) {
            (Some('@'), name) => {
                let group = lock(&self.inner.state).chats.get(&chat_id).is_some_and(|c| c.kind == Some(ChatKind::Group));
                if !group {
                    return keep(&self.inner, vec![]);
                }
                self.inner.call(json!({"@type": "searchChatMembers", "chat_id": chat_id, "query": name, "limit": 20, "filter": null}), move |me, v| {
                    let all = {
                        let s = lock(&me.state);
                        let one = |m: &Value| {
                            let id = int(&m["member_id"]["user_id"]);
                            let u = s.users.get(&id).filter(|_| id != s.me)?;
                            Some(Hint {
                                user_id: id,
                                title: u.name.clone(),
                                detail: if u.username.is_empty() { String::new() } else { format!("@{}", u.username) },
                                // Somebody without a public name is meant by number.
                                text: if u.username.is_empty() { format!("[{}](tg://user?id={id})", u.name.replace(['[', ']'], "")) } else { format!("@{}", u.username) },
                            })
                        };
                        v["members"].as_array().into_iter().flatten().filter_map(one).collect()
                    };
                    keep(me, all);
                });
            }
            (Some('#'), tag) => self.inner.call(json!({"@type": "searchHashtags", "prefix": tag, "limit": 10}), move |me, v| {
                let all = v["hashtags"].as_array().into_iter().flatten().map(text).filter(|t| !t.is_empty());
                keep(me, all.map(|t| Hint { user_id: 0, title: format!("#{t}"), detail: String::new(), text: format!("#{t}") }).collect());
            }),
            (Some(':'), name) if name.chars().count() > 1 => {
                let all = crate::find_emoji(name).into_iter().take(12);
                keep(&self.inner, all.map(|e| Hint { user_id: 0, title: format!("{}  {}", e.text, e.name), detail: String::new(), text: e.text }).collect());
            }
            _ => keep(&self.inner, vec![]),
        }
    }

    pub fn hints(&self, chat_id: i64) -> Vec<Hint> {
        let s = lock(&self.inner.state);
        if s.hints.0 == chat_id { s.hints.1.clone() } else { vec![] }
    }

    /// What was typed and not sent, also on the user's other devices.
    pub fn draft(&self, chat_id: i64) -> String {
        let s = lock(&self.inner.state);
        if s.threads.contains_key(&chat_id) {
            return String::new();
        }
        s.chats.get(&chat_id).and_then(|c| c.draft.clone()).unwrap_or_default()
    }

    /// Keeps what was typed when the user leaves the chat.
    pub fn keep_draft(&self, chat_id: i64, said: String) {
        {
            let mut s = lock(&self.inner.state);
            if s.threads.contains_key(&chat_id) {
                return;
            }
            let Some(c) = s.chats.get_mut(&chat_id) else { return };
            let now = Some(said.clone()).filter(|t| !t.trim().is_empty());
            if c.draft == now {
                return;
            }
            c.draft = now;
        }
        self.inner.emit(Change::Chats);
        let content = json!({"@type": "draftMessageContentText", "text": formatted(&said), "link_preview_options": null});
        let draft = if said.trim().is_empty() { Value::Null } else { json!({"@type": "draftMessage", "reply_to": null, "date": 0, "content": content, "effect_id": 0}) };
        self.inner.send(json!({"@type": "setChatDraftMessage", "chat_id": chat_id, "topic_id": null, "draft_message": draft}));
    }

    /// A message's text the way it is typed, so its styles survive a change.
    pub fn editable(&self, chat_id: i64, message_id: i64) -> String {
        let styled = settings::pref(&lock(&self.inner.prefs), "markdown") == "1";
        let s = lock(&self.inner.state);
        let m = s.messages.get(&chat_id).and_then(|l| l.get(&message_id));
        m.map(|m| if styled { parse::written(&m.text, &m.spans) } else { m.text.clone() }).unwrap_or_default()
    }

    // Messages

    /// Whether this is more than Telegram takes under a picture. It is then sent as a message behind it.
    pub fn too_long_below(&self, text: &str) -> bool {
        outgoing::long(text.trim()) > self.inner.caption_room()
    }

    /// Up to ten photos, videos or files that stay together. The first one carries the caption.
    pub fn send_album(&self, chat_id: i64, all: Vec<Outgoing>, mut how: SendOptions) {
        self.inner.unquoted(chat_id, &mut how);
        if self.inner.config.demo {
            let sent: Vec<i64> = all.iter().map(|what| Inner::demo_send(&self.inner, chat_id, what, &how)).collect();
            if let (true, Some(l)) = (sent.len() > 1, lock(&self.inner.state).messages.get_mut(&chat_id)) {
                for id in &sent {
                    if let Some(m) = l.get_mut(id) {
                        m.album = sent[0];
                    }
                }
            }
            return self.inner.emit(Change::Messages { chat_id });
        }
        self.go_to_newest(chat_id);
        let thread = self.inner.topic(chat_id);
        // Words that are too long for a caption come after the pictures.
        let (mut all, mut words) = (all, vec![]);
        for one in &mut all {
            let mut fits = outgoing::fitting(one.clone(), &how, self.inner.caption_room()).into_iter();
            if let Some((first, _)) = fits.next() {
                *one = first;
            }
            words.extend(fits);
        }
        for part in all.chunks(10) {
            self.inner.ask("send", match part {
                [one] => outgoing::request(chat_id, &thread, one, &how),
                many => outgoing::album(chat_id, &thread, many, &how),
            });
        }
        for (what, how) in words {
            self.inner.ask("send", outgoing::request(chat_id, &thread, &what, &how));
        }
    }

    pub fn copy_link(&self, chat_id: i64, message_id: i64) {
        self.inner.call(json!({
            "@type": "getMessageLink", "chat_id": chat_id, "message_id": message_id, "media_timestamp": 0, "checklist_task_id": 0,
            "poll_option_id": "", "for_album": false, "in_message_thread": false
        }), |me, v| {
            let url = text(&v["link"]);
            me.emit(if url.is_empty() {
                Change::Problem { text: "Messages of this chat have no links.".into() }
            } else if v["is_public"] == true {
                Change::Copy { text: url, said: "Link copied".into() }
            } else {
                Change::Copy { text: url, said: "Link copied. It works for members only".into() }
            });
        });
    }

    /// Tries a message again that could not be sent.
    pub fn send_again(&self, chat_id: i64, message_id: i64) {
        self.inner.ask("send", json!({"@type": "resendMessages", "chat_id": chat_id, "message_ids": [message_id], "quote": null, "paid_message_star_count": 0}));
    }

    pub fn stop_poll(&self, chat_id: i64, message_id: i64) {
        if self.inner.config.demo {
            return self.inner.demo_edit(chat_id, message_id, |m| if let Some(p) = &mut m.poll { p.closed = true });
        }
        self.inner.ask("send", json!({"@type": "stopPoll", "chat_id": chat_id, "message_id": message_id, "reply_markup": null}));
    }

    /// Goes to the oldest message that mentions the user, or to a reaction they have not seen.
    pub fn next_unseen(&self, chat_id: i64, reactions: bool) {
        let filter = if reactions { "searchMessagesFilterUnreadReaction" } else { "searchMessagesFilterUnreadMention" };
        self.inner.call(json!({
            "@type": "searchChatMessages", "chat_id": chat_id, "topic_id": null, "query": "", "sender_id": null, "from_message_id": 0,
            "offset": 0, "limit": 100, "filter": {"@type": filter}
        }), move |me, v| {
            match v["messages"].as_array().and_then(|l| l.last()) {
                Some(m) => {
                    let message_id = int(&m["id"]);
                    me.emit(Change::OpenedAt { chat_id, message_id });
                    me.send(json!({"@type": "viewMessages", "chat_id": chat_id, "message_ids": [message_id], "source": {"@type": "messageSourceChatHistory"}, "force_read": true}));
                }
                None => {
                    if let Some(c) = lock(&me.state).chats.get_mut(&chat_id) {
                        if reactions { c.hearts = 0 } else { c.mentions = 0 }
                    }
                    me.send(json!({"@type": if reactions { "readAllChatReactions" } else { "readAllChatMentions" }, "chat_id": chat_id}));
                    me.emit(Change::Chats);
                }
            }
        });
    }

    /// Goes to the first message of a day, given in seconds since 1970.
    pub fn go_to_day(&self, chat_id: i64, day: i64) {
        if self.inner.config.demo {
            let id = lock(&self.inner.state).messages.get(&chat_id).and_then(|l| l.values().find(|m| m.time >= day).map(|m| m.id));
            return match id {
                Some(message_id) => self.inner.emit(Change::OpenedAt { chat_id, message_id }),
                None => self.inner.emit(Change::Problem { text: "Nothing was written after that day.".into() }),
            };
        }
        self.inner.call(json!({"@type": "getChatMessageByDate", "chat_id": chat_id, "date": day}), move |me, v| match int(&v["id"]) {
            0 => me.emit(Change::Problem { text: "There are no messages from before that day.".into() }),
            message_id => me.emit(Change::OpenedAt { chat_id, message_id }),
        });
    }

    // Kept on this device only

    /// Puts a chat behind this device's own lock. The apps ask for it before they open the chat.
    pub fn lock_chat(&self, chat_id: i64, on: bool) {
        let all = {
            let mut s = lock(&self.inner.state);
            s.locked.retain(|c| *c != chat_id);
            if on {
                s.locked.push(chat_id);
            }
            s.locked.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        };
        self.set_pref(tag_slot(&self.inner.config, "locked"), all);
        self.inner.emit(Change::Chats);
    }

    pub fn is_starred(&self, chat_id: i64, message_id: i64) -> bool {
        lock(&self.inner.state).stars.iter().any(|s| (s.chat, s.message) == (chat_id, message_id))
    }

    /// Marks a message, to find it again under "Starred messages".
    pub fn star(&self, chat_id: i64, message_id: i64, on: bool) {
        let all = {
            let mut s = lock(&self.inner.state);
            s.stars.retain(|x| (x.chat, x.message) != (chat_id, message_id));
            let row = s.messages.get(&chat_id).and_then(|l| l.get(&message_id)).cloned();
            if let Some(m) = row.filter(|_| on) {
                let line = parse::summary(&parse::Content { text: m.text, spans: m.spans, body: Some(m.body), media: m.media, ..Default::default() });
                let star = Star { chat: chat_id, message: message_id, who: if m.outgoing { "You".into() } else { m.sender }, text: line.chars().take(200).collect() };
                s.stars.insert(0, star);
                s.stars.truncate(500);
            }
            serde_json::to_string(&s.stars).unwrap_or_default()
        };
        self.set_pref(tag_slot(&self.inner.config, "stars"), all);
    }

    /// Writes a message to the user's own Saved messages at the given time, so Telegram reminds them on every device.
    pub fn remind(&self, chat_id: i64, message_id: i64, at: i64) {
        let (me, said) = {
            let s = lock(&self.inner.state);
            let Some(m) = s.messages.get(&chat_id).and_then(|l| l.get(&message_id)) else { return };
            let line: String = parse::summary(&parse::Content { text: m.text.clone(), body: Some(m.body), media: m.media.clone(), ..Default::default() }).chars().take(500).collect();
            (s.me, format!("Reminder, from {}:\n{line}", s.chats.get(&chat_id).map(|c| s.title(c)).unwrap_or_default()))
        };
        if self.inner.config.demo {
            return self.inner.emit(Change::Said { text: "You will be reminded".into() });
        }
        self.inner.call(json!({"@type": "createPrivateChat", "user_id": me, "force": false}), move |me, v| {
            let how = SendOptions { at, ..Default::default() };
            me.ask("send", outgoing::request(int(&v["id"]), &Value::Null, &Outgoing::Text { text: said }, &how));
            me.emit(Change::Said { text: "You will be reminded in Saved messages".into() });
        });
    }

    /// Short texts the user sends often.
    pub fn quick_replies(&self) -> Vec<String> {
        settings::quick(&lock(&self.inner.prefs))
    }

    /// Whether new messages should make no sound now. `hour` is the device's local hour.
    pub fn is_quiet(&self, hour: u32) -> bool {
        let hours = self.pref("quiet".into());
        hours.split_once('-').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))).is_some_and(|(from, to)| if from > to { hour >= from || hour < to } else { (from..to).contains(&hour) })
    }

    /// Writes a chat's messages into a text file, the oldest first. Protected and secret chats stay where they are.
    pub fn export_chat(&self, chat_id: i64, path: String) {
        let free = lock(&self.inner.state).row(chat_id).is_some_and(|c| !c.protected);
        if !free {
            return self.inner.emit(Change::Problem { text: "Messages of this chat can't be saved.".into() });
        }
        if self.inner.config.demo {
            let all = lock(&self.inner.state).history(chat_id);
            return self.inner.write_out(all, &path);
        }
        self.inner.gather(chat_id, 0, Vec::new(), path);
    }

    // Joining

    /// Joins a public group or channel the user is looking at.
    pub fn join(&self, chat_id: i64) {
        self.inner.call(json!({"@type": "joinChat", "chat_id": chat_id}), joined);
    }

    pub fn join_by_link(&self, url: String) {
        self.inner.call(json!({"@type": "joinChatByInviteLink", "invite_link": url}), joined);
    }

    /// Wakes a bot up, as the big button in an empty chat does.
    pub fn start_bot(&self, chat_id: i64) {
        self.inner.ask("send", json!({"@type": "sendBotStartMessage", "bot_user_id": chat_id, "chat_id": chat_id, "parameter": ""}));
    }

    /// A new picture for a group or channel.
    pub fn set_chat_photo(&self, chat_id: i64, path: String) {
        self.inner.call(json!({"@type": "setChatPhoto", "chat_id": chat_id, "photo": {"@type": "inputChatPhotoStatic", "photo": {"@type": "inputFileLocal", "path": path}}}), |me, v| {
            me.emit(if kind(v) == "error" { Change::Problem { text: explain(&text(&v["message"])) } } else { Change::Said { text: "The picture was changed".into() } });
        });
    }
}

fn joined(me: &Inner, v: &Value) {
    match kind(v) {
        "error" => me.emit(Change::Problem { text: explain(&text(&v["message"])) }),
        "chatJoinResultRequestSent" => me.emit(Change::Said { text: "Asked to join. An admin has to let you in.".into() }),
        "chatJoinResultSuccess" => me.emit(Change::Opened { chat_id: int(&v["chat_id"]) }),
        "chatJoinResultDeclined" => me.emit(Change::Problem { text: "You were not let in.".into() }),
        _ => me.emit(Change::Problem { text: "This group can only be joined in Telegram's own app.".into() }),
    }
}

impl Inner {
    /// Shows who a mention means. A group's or channel's name opens it.
    fn open_name(&self, name: &str) {
        let name = name.trim_start_matches('@').to_owned();
        {
            let s = lock(&self.state);
            let known = s.users.iter().find(|(_, u)| !u.username.is_empty() && u.username.eq_ignore_ascii_case(&name)).map(|(id, _)| *id);
            if let Some(id) = known {
                drop(s);
                return self.emit(Change::Card { page: format!("person/{id}") });
            }
        }
        if self.config.demo {
            return self.emit(Change::Problem { text: format!("Nobody here is called @{name}.") });
        }
        self.call(json!({"@type": "searchPublicChat", "username": name}), move |me, v| {
            if kind(v) == "error" {
                return me.emit(Change::Problem { text: format!("There is nobody called @{name}.") });
            }
            match int(&v["type"]["user_id"]) {
                0 => me.emit(Change::Opened { chat_id: int(&v["id"]) }),
                user => me.emit(Change::Card { page: format!("person/{user}") }),
            }
        });
    }

    pub(super) fn caption_room(&self) -> usize {
        match lock(&self.state).caption {
            0 => outgoing::CAPTION,
            most => most,
        }
    }

    /// Where new messages of a chat go, as TDLib wants it.
    pub(super) fn topic(&self, chat_id: i64) -> Value {
        match lock(&self.state).threads.get(&chat_id) {
            None => Value::Null,
            Some(t) if t.comments => json!({"@type": "messageTopicThread", "message_thread_id": t.id}),
            Some(t) => json!({"@type": "messageTopicForum", "forum_topic_id": t.id}),
        }
    }

    fn enter(&self, chat_id: i64, thread: Option<Thread>) {
        {
            let mut s = lock(&self.state);
            match thread {
                Some(t) => drop(s.threads.insert(chat_id, t)),
                None => drop(s.threads.remove(&chat_id)),
            }
            if !self.config.demo {
                s.messages.remove(&chat_id);
                s.apart.remove(&chat_id);
            }
        }
        for only_local in [true, false] {
            self.history(chat_id, 0, only_local);
        }
        self.emit(Change::Messages { chat_id });
    }

    /// Reads a chat page by page. So many messages are enough for a file, and no strain for Telegram.
    fn gather(&self, chat_id: i64, from: i64, mut all: Vec<MessageRow>, path: String) {
        const MOST: usize = 20_000;
        self.call(json!({"@type": "getChatHistory", "chat_id": chat_id, "from_message_id": from, "offset": 0, "limit": 100, "only_local": false}), move |me, v| {
            let before = all.len();
            {
                let s = lock(&me.state);
                all.extend(v["messages"].as_array().into_iter().flatten().map(|m| message(&s, m)).filter(|m| !m.once));
            }
            match all.last().map(|m| m.id) {
                Some(last) if all.len() > before && all.len() < MOST => me.gather(chat_id, last, all, path),
                _ => {
                    all.reverse();
                    me.write_out(all, &path);
                }
            }
        });
    }

    fn write_out(&self, all: Vec<MessageRow>, path: &str) {
        let (n, mut out) = (all.len(), String::new());
        for m in all {
            let who = if m.outgoing { "You" } else { &m.sender };
            let line = parse::summary(&parse::Content { text: m.text, body: Some(m.body), media: m.media, ..Default::default() });
            out += &format!("[{} {:02}:{:02} UTC] {who}: {line}\n", crate::manage::date(m.time), m.time / 3600 % 24, m.time / 60 % 60);
        }
        self.emit(match std::fs::write(path, out) {
            Ok(()) => Change::Said { text: format!("{n} messages were saved") },
            Err(e) => Change::Problem { text: format!("The file could not be written: {e}") },
        });
    }

    pub(super) fn load_pins(&self, chat_id: i64) {
        self.call(json!({
            "@type": "searchChatMessages", "chat_id": chat_id, "topic_id": null, "query": "", "sender_id": null, "from_message_id": 0,
            "offset": 0, "limit": 30, "filter": {"@type": "searchMessagesFilterPinned"}
        }), move |me, v| {
            let Some(all) = v["messages"].as_array() else { return };
            {
                let mut s = lock(&me.state);
                let rows: Vec<MessageRow> = all.iter().map(|m| message(&s, m)).collect();
                if s.pins.get(&chat_id).map_or(rows.is_empty(), |old| *old == rows) {
                    return;
                }
                s.pins.insert(chat_id, rows);
            }
            me.emit(Change::Pins { chat_id });
        });
    }

    /// The pictures of everybody a page talks about.
    pub(super) fn fetch_faces(&self, v: &Value) {
        let mut ids = Vec::new();
        users_in(v, &mut ids);
        ids.sort_unstable();
        ids.dedup();
        let files: Vec<i64> = {
            let mut s = lock(&self.state);
            let wanted: Vec<i64> = ids.iter().filter_map(|id| s.users.get(id)).map(|u| u.photo_file).filter(|f| *f != 0).collect();
            wanted.into_iter().filter(|f| s.files.get_mut(f).is_some_and(|f| { let new = f.path.is_none() && !f.active; f.active |= new; new })).take(200).collect()
        };
        for f in files {
            self.download(f, 8);
        }
    }

    pub(super) fn demo_forward(&self, from: i64, ids: &[i64], to: i64, how: &ForwardOptions) {
        {
            let mut s = lock(&self.state);
            let all: Vec<MessageRow> = ids.iter().filter_map(|id| s.messages.get(&from)?.get(id).cloned()).collect();
            for mut m in all {
                let id = self.next_id.fetch_add(1, Ordering::Relaxed);
                let copy = how.hide_sender || how.hide_caption;
                m.forwarded = if copy { None } else { Some(m.forwarded.unwrap_or(if m.outgoing { "You".into() } else { m.sender })) };
                if how.hide_caption && m.body != Body::Text {
                    (m.text, m.spans) = (String::new(), vec![]);
                }
                (m.id, m.chat_id, m.outgoing, m.sender, m.sender_id) = (id, to, true, String::new(), 0);
                (m.time, m.delivery, m.reactions, m.reply, m.pinned) = (demo::now(), Delivery::Sent, vec![], None, false);
                s.messages.entry(to).or_default().insert(id, m);
            }
        }
        self.emit(Change::Messages { chat_id: to });
    }
}
