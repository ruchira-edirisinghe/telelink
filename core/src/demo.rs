//! Sample chats, so the apps can be tried without an account. All names are made up.

use crate::engine::doing::Busy;
use crate::model::*;
use crate::parse;
use crate::settings::array;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// An empty message, for the samples to fill in.
pub(crate) fn blank(chat_id: i64, id: i64, sender: &str, outgoing: bool, time: i64) -> MessageRow {
    MessageRow {
        id,
        chat_id,
        sender: sender.into(),
        sender_id: 0,
        face: None,
        role: String::new(),
        text: String::new(),
        time,
        outgoing,
        delivery: if outgoing { Delivery::Sent } else { Delivery::Received },
        body: Body::Text,
        seconds: 0,
        media: None,
        reply: None,
        reactions: vec![],
        spans: vec![],
        spoiler: false,
        above: false,
        origin: 0,
        origin_message: 0,
        album: 0,
        pinned: false,
        views: 0,
        answers: 0,
        thread: false,
        signature: String::new(),
        forwarded: None,
        edited: false,
        link: None,
        poll: None,
        once: false,
        buttons: vec![],
        effect: 0,
        premium: false,
        status: 0,
        accent: 0,
        verified: false,
    }
}

pub fn add(s: &mut State, chat_id: i64, id: i64, what: &Outgoing, how: &SendOptions, outgoing: bool) {
    let reply_to = how.reply_to;
    let time = now();
    let Some(title) = s.chats.get(&chat_id).map(|c| c.title.clone()) else { return };
    let mut m = blank(chat_id, id, if outgoing { "" } else { &title }, outgoing, time);
    let own = |path: &String| Media { path: Some(path.clone()), ..Default::default() };
    match what.clone() {
        Outgoing::Text { text } => {
            let start = |e: &CustomEmoji| text.find(&e.emoji).map(|at| text[..at].encode_utf16().count() as u32);
            m.spans = how.emoji.iter().filter_map(|e| start(e).map(|s| Span { start: s, end: s + e.emoji.encode_utf16().count() as u32, mark: Mark::Emoji { id: e.id } })).collect();
            let one = crate::emoji::is_one(&text);
            (m.body, m.text, m.effect) = (if one { Body::Emoji } else { Body::Text }, text, how.effect);
        }
        Outgoing::Photo { path, caption, width, height } => {
            (m.body, m.text, m.media) = (Body::Photo, caption, Some(Media { width, height, ..own(&path) }));
        }
        Outgoing::Video { path, caption, seconds, width, height } => {
            (m.body, m.text, m.seconds) = (Body::Video, caption, seconds);
            m.media = Some(Media { width, height, ..own(&path) });
        }
        Outgoing::VideoNote { path, seconds, length } => {
            (m.body, m.seconds) = (Body::VideoNote, seconds);
            m.media = Some(Media { width: length, height: length, ..own(&path) });
        }
        Outgoing::Voice { path, seconds, waveform } => {
            (m.body, m.seconds, m.media) = (Body::Voice, seconds, Some(Media { waveform, ..own(&path) }));
        }
        Outgoing::Audio { path, caption, title, artist, seconds } => {
            (m.body, m.text, m.seconds) = (Body::Audio, caption, seconds);
            m.media = Some(Media { name: title, detail: artist, ..own(&path) });
        }
        Outgoing::File { path, caption } => {
            let name = path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
            let size = std::fs::metadata(&path).map_or(0, |d| d.len() as i64);
            (m.body, m.text, m.media) = (Body::File, caption, Some(Media { name, size, ..own(&path) }));
        }
        Outgoing::Sticker { file, width, height, emoji } => {
            (m.body, m.media) = (Body::Sticker, Some(Media { file, width, height, name: emoji, mime: "tgs".into(), set: 1, ..Default::default() }));
        }
        Outgoing::Gif { file, width, height, seconds } => {
            (m.body, m.seconds, m.media) = (Body::Gif, seconds, Some(Media { file, width, height, ..Default::default() }));
        }
        Outgoing::Location { latitude, longitude } => {
            (m.body, m.media) = (Body::Location, Some(Media { latitude, longitude, ..Default::default() }));
        }
        Outgoing::Contact { phone, first_name, last_name, user_id } => {
            let name = format!("{first_name} {last_name}").trim().to_owned();
            (m.body, m.media) = (Body::Contact, Some(Media { name, detail: phone, user_id, ..Default::default() }));
        }
        Outgoing::Poll { question, options, multiple, .. } => {
            (m.body, m.text) = (Body::Poll, question.clone());
            let options = options.into_iter().filter(|o| !o.trim().is_empty());
            let options = options.map(|text| PollOption { text, percent: 0, chosen: false }).collect();
            m.poll = Some(Poll { question, options, voters: 0, closed: false, multiple });
        }
    }
    if matches!(m.body, Body::Photo | Body::Video | Body::Gif) {
        (m.spoiler, m.above) = (how.spoiler, how.above);
        m.once = how.vanish != 0;
    }
    m.reply = s.messages.get(&chat_id).and_then(|l| l.get(&reply_to)).map(|r| Reply {
        message_id: reply_to,
        sender: if r.outgoing { "You".into() } else { r.sender.clone() },
        text: how.quote.as_ref().map_or_else(|| line(r), |q| crate::veiled(&q.text, &q.spans)),
    });
    let said = line(&m);
    if let Some(c) = s.chats.get_mut(&chat_id) {
        c.preview = if outgoing && c.kind != Some(ChatKind::Person) { format!("You: {said}") } else { said };
        c.last_own = outgoing.then_some((id, m.delivery));
        (c.time, c.order) = (time, time);
    }
    s.messages.entry(chat_id).or_default().insert(id, m);
}

/// What the others in a sample chat do before they answer: the same as the user did.
pub fn busy(s: &State, chat_id: i64, what: &Outgoing) -> Vec<Busy> {
    let (act, words) = match what {
        Outgoing::Sticker { .. } | Outgoing::Gif { .. } => (Act::Sticker, "choosing a sticker"),
        Outgoing::Voice { .. } => (Act::Speak, "recording a voice message"),
        Outgoing::VideoNote { .. } => (Act::Film, "recording a video message"),
        Outgoing::Photo { .. } => (Act::Send, "sending a photo"),
        Outgoing::Video { .. } => (Act::Send, "sending a video"),
        Outgoing::File { .. } | Outgoing::Audio { .. } => (Act::Send, "sending a file"),
        _ => (Act::Type, "typing"),
    };
    let group = s.chats.get(&chat_id).is_some_and(|c| c.kind != Some(ChatKind::Person));
    let who = if group { vec![6, 4] } else { vec![chat_id] };
    who.into_iter().map(|who| Busy { who, name: s.users.get(&who).map(|u| u.name.clone()).unwrap_or_default(), act, words: words.into(), thread: 0 }).collect()
}

fn line(m: &MessageRow) -> String {
    parse::summary(&parse::Content { text: crate::engine::veiled(&m.text, &m.spans), body: Some(m.body), media: m.media.clone(), ..Default::default() })
}

/// Answers the settings pages from memory, so every switch works without an account.
#[derive(Default)]
pub struct Server {
    kept: HashMap<String, Value>,
    /// The user's own profile pictures, the newest first.
    pictures: Vec<(i64, String)>,
    /// Those of the others, by person.
    others: HashMap<i64, Vec<String>>,
    /// Where the moving pictures are.
    moving: Option<std::path::PathBuf>,
    /// Stand-ins for Telegram's emoji, only to test how they play.
    drawn: bool,
}

/// The moving pictures of the samples, with the emoji or the number of the custom emoji they stand for.
const MOVING: [(&str, &str, &[u8]); 7] = [
    ("heart", "❤", include_bytes!("samples/heart.tgs")), ("flame", "🔥", include_bytes!("samples/flame.tgs")), ("face", "😁", include_bytes!("samples/face.tgs")),
    ("star", "101", include_bytes!("samples/star.tgs")), ("leaf", "102", include_bytes!("samples/leaf.tgs")),
    ("burst", "", include_bytes!("samples/burst.tgs")), ("shower", "", include_bytes!("samples/shower.tgs")),
];

impl Server {
    fn moving(&self, name: &str) -> Value {
        let (Some(folder), Some(at)) = (&self.moving, MOVING.iter().position(|m| m.0 == name)) else { return Value::Null };
        let path = folder.join(format!("{name}.tgs")).to_string_lossy().into_owned();
        json!({"@type": "sticker", "width": 512, "height": 512, "emoji": if at == 3 { "⭐" } else { "🌿" }, "format": {"@type": "stickerFormatTgs"},
            "full_type": {"@type": "stickerFullTypeCustomEmoji", "custom_emoji_id": MOVING[at].1.parse::<i64>().unwrap_or(0).to_string()},
            "sticker": {"@type": "file", "id": -9000 - at as i64, "size": 1, "local": {"path": path, "is_downloading_completed": true, "downloaded_size": 1}}})
    }

    /// The same picture as an ordinary sticker of a pack.
    fn sticker(&self, name: &str, set: &str) -> Value {
        let mut v = self.moving(name);
        (v["set_id"], v["full_type"]) = (json!(set), json!({"@type": "stickerFullTypeRegular"}));
        v
    }

    pub fn picture(&self) -> Option<String> {
        self.pictures.first().map(|p| p.1.clone())
    }

    fn own_picture(&mut self, r: &Value) {
        let id = parse::int(&r["photo"]["chat_photo_id"]) + parse::int(&r["profile_photo_id"]);
        let old = self.pictures.iter().position(|p| p.0 == id).map(|at| self.pictures.remove(at));
        if let Some(path) = r["photo"]["photo"]["path"].as_str() {
            self.pictures.insert(0, (now() * 1000 + self.pictures.len() as i64, path.into()));
        } else if let (Some(p), "setProfilePhoto") = (old, parse::kind(r)) {
            self.pictures.insert(0, p);
        }
    }

    pub fn answer(&mut self, r: &Value) -> Value {
        let what = parse::kind(r);
        if what == "reportChat" {
            return crate::report::sample(r);
        }
        if matches!(what, "setProfilePhoto" | "deleteProfilePhoto") {
            self.own_picture(r);
        }
        // Values that differ per setting or scope are kept under both names.
        let part = [&r["setting"], &r["scope"]].iter().map(|v| parse::kind(v)).collect::<String>();
        let keep = |name: &str| format!("{name}{part}");
        match what {
            "setUserPrivacySettingRules" => self.kept.insert(keep("privacy"), r["rules"].clone()),
            "setScopeNotificationSettings" => self.kept.insert(keep("scope"), r["notification_settings"].clone()),
            "setReadDatePrivacySettings" => self.kept.insert("read".into(), r["settings"].clone()),
            "setArchiveChatListSettings" => self.kept.insert("archive".into(), r["settings"].clone()),
            "setAccountTtl" => self.kept.insert("ttl".into(), r["ttl"].clone()),
            "setDefaultMessageAutoDeleteTime" => self.kept.insert("auto".into(), r["message_auto_delete_time"].clone()),
            "setPassword" => self.kept.insert(
                "password".into(),
                json!({"has_password": r["new_password"] != "", "password_hint": r["new_hint"]}),
            ),
            "changeStickerSet" => self.kept.insert(format!("pack{}", r["set_id"].as_str().unwrap_or_default()), r["is_installed"].clone()),
            "addFavoriteSticker" | "removeFavoriteSticker" => {
                let file = &r["sticker"]["id"];
                let mut all: Vec<Value> = self.kept.get("favourites").map(|v| array(v).to_vec()).unwrap_or_default();
                all.retain(|f| f != file);
                if what == "addFavoriteSticker" {
                    all.push(file.clone());
                }
                self.kept.insert("favourites".into(), json!(all))
            }
            "setName" => self.kept.insert("name".into(), r.clone()),
            "setNewChatPrivacySettings" => self.kept.insert("new-chats".into(), r["settings"].clone()),
            "setBio" => self.kept.insert("bio".into(), r["bio"].clone()),
            "setBirthdate" => self.kept.insert("birthday".into(), r["birthdate"].clone()),
            "setUsername" => self.kept.insert("username".into(), r["username"].clone()),
            "setChatPermissions" => self.kept.insert(format!("may{}", r["chat_id"]), r["permissions"].clone()),
            "setChatAvailableReactions" => self.kept.insert(format!("hearts{}", r["chat_id"]), r["available_reactions"].clone()),
            "setChatNotificationSettings" => self.kept.insert(format!("notify{}", r["chat_id"]), r["notification_settings"].clone()),
            "setChatMemberStatus" => self.kept.insert(format!("member{}", r["member_id"]["user_id"]), r["status"].clone()),
            "setChatDescription" => self.kept.insert(format!("about{}", r["chat_id"]), r["description"].clone()),
            "setChatSlowModeDelay" => self.kept.insert("slow".into(), r["slow_mode_delay"].clone()),
            "setOption" => self.kept.insert(format!("option{}", r["name"]), r["value"].clone()),
            "terminateAllOtherSessions" => self.kept.insert("alone".into(), json!(true)),
            _ => None,
        };
        let or = |name: String, other: Value| self.kept.get(&name).cloned().unwrap_or(other);
        match what {
            "getUserPrivacySettingRules" => or(keep("privacy"), json!({"rules": [{"@type": "userPrivacySettingRuleAllowContacts"}]})),
            "getScopeNotificationSettings" => or(keep("scope"), json!({"mute_for": 0, "show_preview": true, "sound_id": "-1"})),
            "getReadDatePrivacySettings" => or("read".into(), json!({"show_read_date": true})),
            "getArchiveChatListSettings" => or("archive".into(), json!({"archive_and_mute_new_chats_from_unknown_users": false})),
            "getAccountTtl" => or("ttl".into(), json!({"days": 548})),
            "getDefaultMessageAutoDeleteTime" => or("auto".into(), json!({"time": 0})),
            "getPasswordState" => or("password".into(), json!({"has_password": false})),
            "getMe" => {
                let name = or("name".into(), json!({"first_name": "Sample", "last_name": "Account"}));
                json!({"first_name": name["first_name"], "last_name": name["last_name"], "phone_number": "94700000000",
                    "usernames": {"editable_username": or("username".into(), json!("sample"))}})
            }
            "getUserFullInfo" if r["user_id"] == 1 => json!({"bio": {"text": "Early trains, late sunsets"}, "group_in_common_count": 2}),
            "getOption" => or(format!("option{}", r["name"]), json!({})),
            "getUserFullInfo" => json!({"bio": {"text": or("bio".into(), json!(""))}, "birthdate": or("birthday".into(), Value::Null)}),
            "getUserProfilePhotos" if r["user_id"] == 5 => json!({"photos": self.pictures.iter().map(|(id, path)| json!({"id": id, "added_date": id / 1000, "sizes": [{
                "width": 640, "photo": {"@type": "file", "id": -id, "size": 1, "local": {"path": path, "is_downloading_completed": true, "downloaded_size": 1}}
            }]})).collect::<Vec<_>>()}),
            "getUserProfilePhotos" => json!({"photos": self.others.get(&parse::int(&r["user_id"])).into_iter().flatten().zip(1i64..).map(|(path, n)| json!({"id": n, "added_date": now() - n * 5_000_000, "sizes": [{
                "width": 640, "photo": {"@type": "file", "id": -n - 10 * parse::int(&r["user_id"]), "size": 1, "local": {"path": path, "is_downloading_completed": true, "downloaded_size": 1}}
            }]})).collect::<Vec<_>>()}),
            "getActiveSessions" => {
                let mut all = vec![json!({"id": "1", "is_current": true, "device_model": "This device",
                    "application_name": "TeleLink", "application_version": "0.2", "location": "Colombo, Sri Lanka"})];
                if !self.kept.contains_key("alone") {
                    all.push(json!({"id": "2", "is_current": false, "device_model": "Desktop",
                        "application_name": "TeleLink Desktop", "application_version": "0.2", "location": "Galle, Sri Lanka"}));
                }
                json!({"sessions": all, "inactive_session_ttl_days": 180})
            }
            "getStorageStatisticsFast" => json!({"files_size": 348_000_000, "database_size": 41_000_000}),
            "getNetworkStatistics" => json!({"entries": [{"sent_bytes": 73_000_000, "received_bytes": 912_000_000}]}),
            "getInstalledBackgrounds" => {
                let fills: [&[u32]; 8] = [
                    &[0xDBDDBB, 0x6BA587, 0xD5D88D, 0x88B884], &[0x8DC0EB, 0xB9D1EA, 0xC6B1EF, 0xEBD7EF], &[0xFFE7B2, 0xE2C0FF, 0xFFC3B2, 0xFFD1E8],
                    &[0x97BEEB, 0xB1E9EA, 0xC6B1EF, 0xEFB7DC], &[0xEAA36E, 0xF0E486, 0xF29EBF, 0xE8C06E], &[0x7FC289, 0xE4D573, 0xAFD677, 0xF0C07A],
                    &[0x1E2A47, 0x3B2A5C, 0x14414D, 0x2B1D3A], &[0x10231D, 0x1F4A3C, 0x2B3A1C, 0x0E2B33],
                ];
                let dark = r["for_dark_theme"] == true;
                json!({"backgrounds": fills.iter().enumerate().filter(|(i, _)| (*i > 5) == dark).map(|(i, c)| json!({
                    "id": (i + 1).to_string(), "is_dark": dark,
                    "type": {"@type": "backgroundTypeFill", "fill": {"@type": "backgroundFillFreeformGradient", "colors": c}}
                })).collect::<Vec<_>>()})
            }
            "getUser" => json!({"id": r["user_id"], "first_name": "", "last_name": ""}),
            "getChat" => json!({"id": r["chat_id"], "permissions": or(format!("may{}", r["chat_id"]), json!({
                "can_send_basic_messages": true, "can_send_photos": true, "can_send_videos": true, "can_send_documents": true, "can_send_audios": true, "can_send_voice_notes": true,
                "can_send_video_notes": true, "can_send_polls": true, "can_send_other_messages": true, "can_add_link_previews": true, "can_react_to_messages": true, "can_invite_users": true
            })), "available_reactions": or(format!("hearts{}", r["chat_id"]), json!({"@type": "chatAvailableReactionsAll"})),
                "notification_settings": or(format!("notify{}", r["chat_id"]), json!({"use_default_mute_for": true, "use_default_sound": true, "sound_id": "-1", "use_default_show_preview": true, "use_default_disable_pinned_message_notifications": true, "use_default_disable_mention_notifications": true}))}),
            "getSupergroupFullInfo" => json!({"@type": "supergroupFullInfo", "description": or(format!("about{}", r["supergroup_id"]), json!("Everything about the new app")), "administrator_count": 2, "can_hide_members": true, "is_all_history_available": true, "slow_mode_delay": or("slow".into(), json!(0))}),
            "getSupergroupMembers" | "searchChatMembers" => {
                let member = |id: i64, status: &str| json!({"member_id": {"@type": "messageSenderUser", "user_id": id}, "tag": "", "status": {"@type": status}});
                let word = r["query"].as_str().or(r["filter"]["query"].as_str()).unwrap_or_default().to_lowercase();
                let named = [(5, "you", "chatMemberStatusCreator"), (4, "kasun", "chatMemberStatusAdministrator"), (6, "asha", "chatMemberStatusMember"), (1, "nimal", "chatMemberStatusMember"), (3, "dilini", "chatMemberStatusMember"), (9, "ravi", "chatMemberStatusMember"), (12, "malsha", "chatMemberStatusMember")];
                let admins = parse::kind(&r["filter"]).ends_with("Administrators");
                let some = matches!(parse::kind(&r["filter"]), "supergroupMembersFilterBanned" | "supergroupMembersFilterRestricted");
                json!({"members": named.iter().filter(|m| m.1.starts_with(&word) && !some && (!admins || m.2 != "chatMemberStatusMember")).map(|m| member(m.0, m.2)).collect::<Vec<_>>()})
            }
            "getChatMember" => {
                let id = parse::int(&r["member_id"]["user_id"]);
                let plain = json!({"@type": match id { 5 => "chatMemberStatusCreator", 4 => "chatMemberStatusAdministrator", _ => "chatMemberStatusMember" }, "can_be_edited": true,
                    "rights": {"can_change_info": true, "can_delete_messages": true, "can_invite_users": true, "can_pin_messages": true}});
                json!({"member_id": r["member_id"], "status": or(format!("member{id}"), plain)})
            }
            "getAnimatedEmoji" => {
                let said = r["emoji"].as_str().unwrap_or_default().trim_end_matches('\u{fe0f}');
                match MOVING.iter().find(|m| self.drawn && m.1 == said) {
                    Some(m) => json!({"@type": "animatedEmoji", "sticker": self.moving(m.0), "fitzpatrick_type": 0}),
                    None => json!({"@type": "error", "code": 404, "message": "Not Found"}),
                }
            }
            "getCustomEmojiStickers" => json!({"stickers": MOVING.iter().filter(|m| array(&r["custom_emoji_ids"]).iter().any(|id| id == m.1)).map(|m| self.moving(m.0)).collect::<Vec<_>>()}),
            // Samples have no account, and so nothing of Telegram's own drawings.
            "getCustomEmojiReactionAnimations" | "getEmojiReaction" if !self.drawn => json!({"@type": "error", "code": 404, "message": "Not Found"}),
            "searchStickerSet" if r["name"] == "RestrictedEmoji" => json!({"@type": "stickerSet", "id": "8", "stickers": []}),
            "getCustomEmojiReactionAnimations" => json!({"stickers": [self.moving("burst")]}),
            "getEmojiReaction" => json!({"@type": "emojiReaction", "around_animation": self.moving("burst"), "effect_animation": self.moving("shower")}),
            "getMessageAvailableReactions" => {
                let one = |k: &str| json!({"type": parse::reaction(k), "needs_premium": false});
                let (top, own) = (["❤", "👍", "🔥", "😁", "🎉", "🙏", "😢"].map(one), [one("101")]);
                let more = ["👏", "🤔", "🤯", "😱", "🤩", "💯", "🤣", "⚡", "🏆", "💔", "🍓", "👀"].map(one);
                json!({"top_reactions": (top), "recent_reactions": (own), "popular_reactions": (more), "allow_custom_emoji": true})
            }
            "getThemedEmojiStatuses" => json!({"custom_emoji_ids": ["101", "102"]}),
            "getInstalledStickerSets" if r["sticker_type"]["@type"] == "stickerTypeCustomEmoji" => json!({"sets": [{"id": "9", "title": "Garden", "name": "Garden", "size": 2, "is_installed": true}]}),
            "getStickerSet" if r["set_id"] == "9" => json!({"stickers": [self.moving("star"), self.moving("leaf")]}),
            "getNewChatPrivacySettings" => or("new-chats".into(), json!({"allow_new_chats_from_unknown_users": true})),
            "getForumTopics" => {
                let topic = |(id, name, new, pinned): (i64, &str, i64, bool)| {
                    let said = ["Good morning everyone", "The colours look much better now", "the build is ready"][id as usize - 1];
                    json!({"info": {"forum_topic_id": id, "name": name}, "unread_count": new, "is_pinned": pinned, "last_message": {"content": {"@type": "messageText", "text": {"text": said}}}})
                };
                let all: Vec<Value> = [(1, "General", 0, true), (2, "Design", 3, false), (3, "Releases", 0, false)].into_iter().map(topic).collect();
                json!({"topics": all})
            }
            "getChatInviteLinks" if r["is_revoked"] != true => json!({"invite_links": [{"invite_link": "https://t.me/+SampleLink", "is_primary": true, "member_count": 21}]}),
            "getChatEventLog" => json!({"events": [
                {"date": now() - 3000, "member_id": {"user_id": 4}, "action": {"@type": "chatEventTitleChanged", "new_title": "Project team"}},
                {"date": now() - 9000, "member_id": {"user_id": 6}, "action": {"@type": "chatEventMemberInvited", "user_id": 12}}
            ]}),
            "getGroupsInCommon" => json!({"chat_ids": [2, 13]}),
            "getMessageAddedReactions" => json!({"reactions": [{"type": {"emoji": "🔥"}, "sender_id": {"user_id": 5}, "date": now() - 600}]}),
            "getMessageViewers" => json!({"viewers": ([6, 4, 1, 9, 12].map(|u| json!({"user_id": u, "view_date": now() - 60 * u})))}),
            "getMessageReadDate" => json!({"@type": "messageReadDateRead", "read_date": now() - 900}),
            "searchChatMessages" => json!({"messages": [{"id": 1, "date": now() - 86_400, "content": {"@type": "messageText", "text": {"text": "I can bring the drawings on Monday"}}}]}),
            "getChatScheduledMessages" => json!({"messages": [{"id": 1, "scheduling_state": {"send_date": now() + 7200}, "content": {"@type": "messageText", "text": {"text": "Happy birthday!"}}}]}),
            // The pack the samples have, and one somebody else sends from.
            "getStickerSet" | "searchStickerSet" => {
                let (id, title, all) = if r["set_id"] == "2" || r["name"] == "NightSky" { ("2", "Night sky", vec!["star", "burst"]) } else { ("1", "Sunny days", vec!["leaf", "star", "shower"]) };
                json!({"@type": "stickerSet", "id": id, "title": title, "is_installed": or(format!("pack{id}"), json!(id == "1")), "stickers": all.into_iter().map(|n| self.sticker(n, id)).collect::<Vec<_>>()})
            }
            "getStickers" => json!({"stickers": (["leaf", "star", "shower"].map(|n| self.sticker(n, "1")))}),
            "searchStickers" => json!({"stickers": (["star", "burst"].map(|n| self.sticker(n, "2")))}),
            "searchStickerSets" => json!({"sets": [{"id": "2", "title": "Night sky", "name": "NightSky", "size": 2, "is_installed": false, "covers": [self.sticker("star", "2"), self.sticker("burst", "2")]}]}),
            "getFavoriteStickers" => {
                let all = or("favourites".into(), json!([]));
                json!({"stickers": MOVING.iter().map(|m| self.sticker(m.0, "1")).filter(|s| array(&all).contains(&s["sticker"]["id"])).collect::<Vec<_>>()})
            }
            "getInstalledStickerSets" if or("pack2".into(), json!(false)) == true => json!({"sets": [{"id": "1", "title": "Sunny days", "size": 3, "is_installed": true}, {"id": "2", "title": "Night sky", "size": 2, "is_installed": true}]}),
            "getInstalledStickerSets" | "getTrendingStickerSets" => json!({"sets": [{"id": "1", "title": "Sunny days", "name": "SunnyDays", "size": 3, "is_installed": what == "getInstalledStickerSets"}]}),
            "searchHashtags" => json!({"hashtags": ["travel", "trains"]}),
            k if k.starts_with("get") => json!({}),
            _ => json!({"@type": "ok"}),
        }
    }
}

/// `account` 1 and 2 are further accounts with fewer chats, to try switching.
pub fn state(account: u8) -> State {
    use ChatKind::*;
    let mut s = State { login: Some(Login::Ready), link: Some(Link::Ready), me: 5, ..Default::default() };
    s.users.insert(5, UserRec { premium: account != 1, status: if account == 1 { 0 } else { 101 }, name: ["You", "You at work", "You at home"][account.min(2) as usize].into(), ..Default::default() });
    let t = now();
    let chats = [
        (1, "Nimal", Person, "Voice message", 2, 2, true),
        (2, "Project team", Group, "Asha: the build is ready", 24, 5, false),
        (3, "Dilini", Person, "Can you call me?", 39, 1, false),
        (4, "Kasun", Person, "හරි, හෙට හමුවෙමු", 46, 0, true),
        (6, "Asha", Person, "sent the files", 134, 0, true),
        (5, "Saved messages", Person, "Shopping list", 209, 0, false),
        (7, "Tech news", Channel, "The winner is ▒▒▒▒▒. More inside", 260, 8, false),
        (8, "Family", Group, "Amma: call me tonight", 1500, 0, false),
        (9, "Ravi", Person, "Photo", 1640, 0, false),
        (10, "Weather alerts", Channel, "Rain expected this evening", 1700, 1, false),
        (11, "Tharindu", Person, "See you at the match", 3000, 0, false),
        (12, "Malsha", Person, "Thank you!", 4400, 0, false),
        (13, "Badminton", Group, "Ravi: court is booked", 5900, 0, false),
        (14, "Sophia Investments", Person, "Earn daily profit from home! Join t.me/example", 18, 1, false),
        (16, "Trip helper", Person, "Pick a trip", 95, 0, false),
        (15, "+94 70 000 0000", Person, "Hi, this is Ruwan from the office", 75, 1, false),
    ];
    let here: &[i64] = [&[][..], &[2, 5, 6, 7], &[1, 5, 8, 9]][account.min(2) as usize];
    for (id, title, kind, preview, minutes, unread, online) in chats {
        if account > 0 && !here.contains(&id) {
            continue;
        }
        let time = t - minutes * 60;
        s.chats.insert(id, ChatRec {
            title: title.into(),
            kind: Some(kind),
            user_id: if kind == Person { id } else { 0 },
            preview: preview.into(),
            time,
            order: time,
            unread,
            read_outbox: 1 << 40,
            // One was read, one only arrived.
            last_own: match id { 6 => Some((1, Delivery::Sent)), 11 => Some((1 << 41, Delivery::Sent)), _ => None },
            ..Default::default()
        });
        let tags: &[i32] = match id { 2 => &[1], 6 => &[1, 2], 1 | 9 | 11 | 13 => &[2], 8 => &[3], _ => &[] };
        s.tagged.insert(id, tags.to_vec());
        if id != 5 {
            // Two of them are strangers, and one of those looks like spam.
            let seen = match id { 6 | 9 => time, 12 => -2, 16 => 0, _ => -1 };
            s.users.insert(id, UserRec { name: title.into(), online, seen, contact: id < 14, bot: id == 16, username: match id { 16 => "trip_helper_bot".into(), 1 => "nimal_sample".into(), 4 => "kasun_sample".into(), 6 => "asha_sample".into(), _ => String::new() }, ..Default::default() });
            if let Some(c) = s.chats.get_mut(&id).filter(|_| id == 14 || id == 15) {
                (c.stranger, c.pitch) = (Some(Default::default()), crate::spam::pitch(preview));
            }
        }
    }
    if let Some(c) = s.chats.get_mut(&10) {
        (c.order, c.archive_order) = (0, c.time);
    }
    s.members = [(2, 24), (8, 6), (13, 12), (7, 18_240), (10, 3_105)].into();
    for (id, n) in [(2, 5), (8, 2)] {
        if let Some(c) = s.chats.get_mut(&id) {
            c.here = n;
        }
    }
    s.tags = ["Work", "Friends", "Family"].iter().zip(0u8..).map(|(n, i)| Tag { id: i as i32 + 1, name: n.to_string(), color: i }).collect();
    let list = s.messages.entry(1).or_default();
    let mut say = |id: i64, outgoing: bool, minutes: i64, fill: &dyn Fn(&mut MessageRow)| {
        let mut m = blank(1, id, if outgoing { "" } else { "Nimal" }, outgoing, t - minutes * 60);
        fill(&mut m);
        list.insert(id, m);
    };
    say(1, false, 52, &|m| m.text = "Are you free this evening?".into());
    say(2, true, 50, &|m| {
        m.text = "After four, yes".into();
        m.reply = Some(Reply { message_id: 1, sender: "Nimal".into(), text: "Are you free this evening?".into() });
    });
    say(3, false, 44, &|m| {
        m.body = Body::Poll;
        m.text = "Where should we go?".into();
        let option = |text: &str, percent| PollOption { text: text.into(), percent, chosen: false };
        let options = vec![option("Galle fort", 50), option("The beach", 33), option("Stay home", 17)];
        m.poll = Some(Poll { question: m.text.clone(), options, voters: 6, closed: false, multiple: false });
    });
    say(4, false, 40, &|m| {
        m.text = "This is the place: https://example.org/fort".into();
        m.link = Some(LinkCard {
            url: "https://example.org/fort".into(),
            site: "Example".into(),
            title: "An evening at the fort".into(),
            text: "Where to stand for the best view, and when the light is right.".into(),
            article: false,
        });
    });
    say(5, false, 33, &|m| {
        m.body = Body::Location;
        m.media = Some(Media {
            latitude: 6.0267,
            longitude: 80.217,
            name: "Galle fort".into(),
            detail: "Church Street, Galle".into(),
            ..Default::default()
        });
    });
    say(6, false, 24, &|m| {
        m.body = Body::File;
        m.media = Some(Media { name: "train-times.pdf".into(), size: 248_000, mime: "application/pdf".into(), ..Default::default() });
    });
    say(7, false, 13, &|m| {
        (m.body, m.text) = (Body::Photo, "Look at this sunset".into());
        m.reactions = vec![Reaction { key: "🔥".into(), emoji: "🔥".into(), count: 1, mine: true, paid: false }];
    });
    say(8, true, 8, &|m| m.text = "හරි, හෙට යමු!".into());
    say(9, false, 2, &|m| {
        (m.body, m.seconds) = (Body::Voice, 14);
        let waveform = (0..48).map(|i: u32| (i * 37 % 23 + i % 9) as u8).collect();
        m.media = Some(Media { waveform, ..Default::default() });
    });
    // The last message is the one the list shows.
    for (chat_id, name, _, preview, minutes, ..) in chats {
        if chat_id == 1 {
            continue;
        }
        let (sender, text, outgoing) = match preview.split_once(": ") {
            Some(("You", text)) => ("", text, true),
            Some((sender, text)) => (sender, text, false),
            None => (name, preview, false),
        };
        let body = if text == "Photo" { Body::Photo } else { Body::Text };
        let mut row = blank(chat_id, 8, sender, outgoing, t - minutes * 60);
        (row.body, row.text) = (body, if body == Body::Photo { String::new() } else { text.into() });
        s.messages.insert(chat_id, [(8, row)].into());
    }
    // A group with people who write several messages in a row.
    let mut group = |chat: i64, first: i64, said: &[(i64, &str, &str, i64)]| {
        for (n, (who, name, text, minutes)) in (first..).zip(said) {
            let mut m = blank(chat, n, name, *who == 5, t - minutes * 60);
            (m.sender_id, m.text) = (*who, (*text).into());
            s.messages.entry(chat).or_default().insert(n, m);
        }
    };
    group(2, 1, &[
        (4, "Kasun", "Good morning everyone", 61), (4, "Kasun", "The new screens are in the shared folder", 60), (4, "Kasun", "Please have a look before lunch", 60),
        (6, "Asha", "On it", 48), (6, "Asha", "The colours look much better now", 47), (5, "", "I like the second one", 40), (5, "", "Let's go with that", 40),
    ]);
    group(2, 8, &[(6, "Asha", "the build is ready", 24)]);
    group(8, 1, &[(17, "Amma", "Dinner is at seven", 1520), (18, "Thaththa", "I will bring the dessert", 1510)]);
    group(8, 8, &[(17, "Amma", "call me tonight", 1500)]);
    if let Some(all) = s.messages.get_mut(&2) {
        let style = |m: &mut MessageRow, text: &str, marks: &[(&str, Mark)]| {
            m.text = text.into();
            m.spans = marks.iter().filter_map(|(part, mark)| {
                let start = text[..text.find(part)?].encode_utf16().count() as u32;
                Some(Span { start, end: start + part.encode_utf16().count() as u32, mark: mark.clone() })
            }).collect();
        };
        if let Some(m) = all.get_mut(&3) {
            style(m, "@asha_sample please have a look before lunch. It is important #design", &[("@asha_sample", Mark::Name { name: "asha_sample".into() }), ("before lunch", Mark::Bold), ("#design", Mark::Hashtag)]);
            m.pinned = true;
        }
        if let Some(m) = all.get_mut(&5) {
            style(m, "The colours look much better now. The surprise is a new icon", &[("much better", Mark::Italic), ("a new icon", Mark::Spoiler)]);
        }
        if let Some(m) = all.get_mut(&8) {
            style(m, "the build is ready", &[]);
        }
    }
    if let Some(c) = s.chats.get_mut(&2) {
        (c.supergroup, c.mentions) = (2, 1);
    }
    if let Some(c) = s.chats.get_mut(&7) {
        c.supergroup = 7;
    }
    if let Some(m) = s.messages.get_mut(&7).and_then(|m| m.get_mut(&8)) {
        (m.text, m.spans) = ("The winner is Galle. More inside".into(), vec![Span { start: 14, end: 19, mark: Mark::Spoiler }]);
    }
    for (id, status) in [(6, 102), (9, 0)] {
        if let Some(u) = s.users.get_mut(&id) {
            (u.premium, u.status, u.accent) = (true, status, 3);
        }
    }
    group_emoji(&mut s, t);
    s.groups.insert(2, json!({"id": 2, "status": {"@type": "chatMemberStatusCreator", "is_member": true}, "is_forum": true, "usernames": null}));
    s.groups.insert(7, json!({"id": 7, "status": {"@type": "chatMemberStatusMember"}, "is_channel": true, "verification_status": {"is_verified": true}}));
    s.admins.insert(2, [(4, "admin".to_owned()), (6, "owner".to_owned())].into());
    s.admins.insert(8, [(17, "admin".to_owned())].into());
    let look = |accent: u32, mine: [u32; 2], colors: [u32; 4]| json!({"accent_color": accent,
        "outgoing_message_fill": {"@type": "backgroundFillGradient", "top_color": mine[0], "bottom_color": mine[1]},
        "background": {"id": "0", "type": {"@type": "backgroundTypeFill", "fill": {"@type": "backgroundFillFreeformGradient", "colors": colors}}}});
    s.themes = vec![
        json!({"name": "🐥", "light_settings": look(0xC98500, [0xFFF3C4, 0xFFE9A0], [0xEAA36E, 0xF0E486, 0xF29EBF, 0xE8C06E]), "dark_settings": look(0xE8B04A, [0x9A6A1E, 0x8A4F2A], [0x3A2A16, 0x4A3A1C, 0x40242E, 0x3A2F18])}),
        json!({"name": "⛄", "light_settings": look(0x2A8FC9, [0xDDF3FF, 0xCDE8FF], [0x8DC0EB, 0xB9D1EA, 0xC6B1EF, 0xEBD7EF]), "dark_settings": look(0x6CC0F0, [0x2F6FA8, 0x3F5FA8], [0x1B2F45, 0x23384F, 0x2C2B4A, 0x1D3347])}),
    ];
    let commands: Vec<_> = [("start", "Begin again"), ("trips", "Trips near you"), ("weather", "The weather for a place"), ("train", "The next trains"), ("help", "What this bot can do")]
        .iter().map(|(c, d)| (16, c.to_string(), d.to_string())).collect();
    s.commands.insert(2, commands[1..].to_vec());
    s.commands.insert(16, commands);
    if let Some(m) = s.messages.get_mut(&16).and_then(|m| m.get_mut(&8)) {
        m.text = "Pick a trip, or send /trips to see more".into();
        let button = |text: &str, act| Button { text: text.into(), act };
        m.buttons = vec![
            vec![button("Galle fort", ButtonAct::Say), button("Ella", ButtonAct::Say)],
            vec![button("See the map", ButtonAct::Open { url: "https://example.org/map".into() })],
        ];
    }
    s.contacts = vec![1, 3, 4, 6, 9, 11, 12];
    s.folders = vec![Folder { id: 1, name: "Work".into() }];
    for id in [2, 6] {
        if let Some(c) = s.chats.get_mut(&id) {
            c.folders.insert(1, c.order);
        }
    }
    s.calls = [
        (3, "Dilini", 41, 0, true, true, false),
        (4, "Kasun", 190, 252, true, false, true),
        (1, "Nimal", 1460, 734, false, false, false),
        (8, "Family", 2900, 1880, true, false, false),
        (6, "Asha", 4500, 0, false, true, false),
        (11, "Tharindu", 6100, 95, false, false, true),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (chat_id, name, minutes, seconds, video, missed, outgoing))| CallRow {
        id: i as i64,
        chat_id,
        name: name.into(),
        time: t - minutes * 60,
        seconds,
        video,
        missed,
        outgoing,
        avatar: None,
    })
    .collect();
    s
}

/// Asha has Premium and shows it.
fn group_emoji(s: &mut State, t: i64) {
    let Some(all) = s.messages.get_mut(&6) else { return };
    let mut say = |id: i64, outgoing: bool, minutes: i64, body, text: &str, spans: Vec<Span>| {
        let mut m = blank(6, id, if outgoing { "" } else { "Asha" }, outgoing, t - minutes * 60);
        (m.sender_id, m.body, m.text, m.spans) = (if outgoing { 5 } else { 6 }, body, text.into(), spans);
        all.insert(id, m);
    };
    say(1, false, 150, Body::Text, "Look what I planted ⭐ and 🌿 in the garden ❤", vec![Span { start: 20, end: 21, mark: Mark::Emoji { id: 101 } }, Span { start: 26, end: 28, mark: Mark::Emoji { id: 102 } }]);
    say(2, false, 149, Body::Emoji, "❤", vec![]);
    say(3, true, 140, Body::Emoji, "😁", vec![]);
    say(4, false, 138, Body::Text, "Guess what grows first. It is the lemon tree by the kitchen door", vec![Span { start: 24, end: 64, mark: Mark::Spoiler }]);
    say(5, false, 136, Body::Sticker, "", vec![]);
    if let Some(m) = all.get_mut(&5) {
        m.media = Some(Media { file: -9003, width: 512, height: 512, name: "⭐".into(), mime: "tgs".into(), set: 2, ..Default::default() });
    }
    if let Some(m) = all.get_mut(&4) {
        m.reactions = vec![Reaction { key: "101".into(), emoji: "💟".into(), count: 2, mine: false, paid: false }, Reaction { key: "❤".into(), emoji: "❤".into(), count: 1, mine: true, paid: false }];
    }
}

/// Puts the sample pictures next to the database and shows them in the sample chats.
pub fn pictures(s: &mut State, server: &mut Server, folder: &str) -> std::io::Result<()> {
    macro_rules! files {
        ($($name:literal)*) => { [$(($name, &include_bytes!(concat!("samples/", $name, ".jpg"))[..])),*] };
    }
    let place = std::path::Path::new(folder).join("samples");
    std::fs::create_dir_all(&place)?;
    for (name, _, bytes) in MOVING {
        std::fs::write(place.join(format!("{name}.tgs")), bytes)?;
    }
    server.moving = Some(place.clone());
    server.drawn = place.join("drawn").exists();
    if let Some(d) = s.messages.get_mut(&6).and_then(|m| m.get_mut(&5)).and_then(|m| m.media.as_mut()) {
        d.path = Some(place.join("star.tgs").to_string_lossy().into_owned());
    }
    let path = |name: &str| place.join(format!("{name}.jpg")).to_string_lossy().into_owned();
    for (name, bytes) in files!("red" "blue" "dome" "peach" "mint" "moon" "evening") {
        if std::fs::metadata(path(name)).map_or(true, |m| m.len() != bytes.len() as u64) {
            std::fs::write(path(name), bytes)?;
        }
    }
    for (chat, names) in [(1, &["red", "evening", "moon"][..]), (6, &["blue"]), (4, &["moon"]), (2, &["mint"]), (8, &["dome"]), (12, &["peach"])] {
        if let Some(c) = s.chats.get_mut(&chat) {
            c.avatar = Some(path(names[0]));
            server.others.insert(chat, names.iter().map(|n| path(n)).collect());
        }
    }
    let faces: HashMap<i64, String> = s.chats.iter().filter_map(|(id, c)| Some((*id, c.avatar.clone()?))).collect();
    for m in s.messages.values_mut().flat_map(|m| m.values_mut()) {
        m.face = faces.get(&m.sender_id).cloned();
        if m.body == Body::Photo {
            m.media = Some(Media { path: Some(path("evening")), width: 1100, height: 687, ..Default::default() });
        }
    }
    for c in &mut s.calls {
        c.avatar = faces.get(&c.chat_id).cloned();
    }
    Ok(())
}

/// An encrypted sample chat with someone.
pub fn secret(s: &mut State, user_id: i64) -> i64 {
    let id = -1000 - user_id;
    let Some(with) = s.chats.get(&user_id).cloned() else { return user_id };
    s.secrets.insert(user_id as i32, Secret::Ready);
    s.chats.entry(id).or_insert(ChatRec {
        secret: user_id as i32, preview: "Encrypted chat".into(), time: now(), unread: 0, pinned: false, busy: vec![], draft: None,
        order: now(), ..with
    });
    id
}
