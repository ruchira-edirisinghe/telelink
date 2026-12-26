//! The pages about one chat, person or message: running a group, its members and links, one person's card.
//! They are settings pages like any other, so both apps can draw them without knowing what they are about.

use crate::model::{ChatKind, State};
use crate::outgoing::formatted;
use crate::parse::{self, int, kind, text};
use crate::settings::{Cache, Do, FOREVER, Row, RowKind, Section, action, array, ask, choice, form, link, row, section, toggle};
use serde_json::{Value, json};

/// What members of a group may do.
const PERMS: [(&str, &str); 16] = [
    ("can_send_basic_messages", "Write messages"),
    ("can_send_photos", "Send photos"),
    ("can_send_videos", "Send videos"),
    ("can_send_documents", "Send files"),
    ("can_send_audios", "Send music"),
    ("can_send_voice_notes", "Send voice messages"),
    ("can_send_video_notes", "Send video messages"),
    ("can_send_polls", "Send polls"),
    ("can_send_other_messages", "Send stickers and GIFs"),
    ("can_add_link_previews", "Show cards for links"),
    ("can_react_to_messages", "React to messages"),
    ("can_edit_tag", "Change their own title"),
    ("can_invite_users", "Add people"),
    ("can_pin_messages", "Pin messages"),
    ("can_create_topics", "Start topics"),
    ("can_change_info", "Change the name and picture"),
];
/// What an admin may do; the last two say in which kind of chat it means something.
const RIGHTS: [(&str, &str, bool, bool); 13] = [
    ("can_change_info", "Change the name and picture", true, true),
    ("can_post_messages", "Post", false, true),
    ("can_edit_messages", "Edit posts of others", false, true),
    ("can_delete_messages", "Delete messages of others", true, true),
    ("can_restrict_members", "Restrict and remove people", true, true),
    ("can_invite_users", "Add people", true, true),
    ("can_pin_messages", "Pin messages", true, false),
    ("can_manage_topics", "Look after topics", true, false),
    ("can_manage_tags", "Give people titles", true, false),
    ("can_manage_video_chats", "Run video chats", true, true),
    ("can_post_stories", "Post stories", true, true),
    ("can_promote_members", "Choose other admins", true, true),
    ("is_anonymous", "Stay anonymous", true, false),
];
const MUTES: [(&str, &str); 6] = [("default", "As in the settings"), ("0", "On"), ("3600", "Quiet for 1 hour"), ("28800", "Quiet for 8 hours"), ("172800", "Quiet for 2 days"), ("2000000000", "Off")];
const SLOW: [(&str, &str); 7] = [("0", "Off"), ("10", "10 seconds"), ("30", "30 seconds"), ("60", "1 minute"), ("300", "5 minutes"), ("900", "15 minutes"), ("3600", "1 hour")];
/// So many people fit on one page.
const PAGE: i64 = 100;

/// The number of the supergroup or channel behind a chat; 0 for small groups. The samples use small numbers.
fn super_of(chat: i64) -> i64 {
    match chat {
        c if c < -1_000_000_000_000 => -c - 1_000_000_000_000,
        c if c < 0 => 0,
        c => c,
    }
}

fn number(v: &str) -> i64 {
    v.parse().unwrap_or(0)
}

fn sender(id: i64) -> Value {
    if id > 0 { json!({"@type": "messageSenderUser", "user_id": id}) } else { json!({"@type": "messageSenderChat", "chat_id": id}) }
}

fn sender_of(v: &Value) -> i64 {
    if v["user_id"].is_null() { int(&v["chat_id"]) } else { int(&v["user_id"]) }
}

fn regular() -> Value {
    ask("stickerTypeRegular")
}

pub fn date(seconds: i64) -> String {
    if seconds <= 0 {
        return String::new();
    }
    let (y, m, d) = day(seconds);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{d} {} {y}", MONTHS[m as usize - 1])
}

/// The day in the calendar, by Howard Hinnant's method.
fn day(seconds: i64) -> (i64, i64, i64) {
    let z = seconds.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

/// How long ago something was, in one or two words.
pub fn ago(seconds: i64) -> String {
    let gone = crate::demo::now() - seconds;
    match gone {
        _ if seconds <= 0 => String::new(),
        g if g < 60 => "just now".into(),
        g if g < 3600 => format!("{} min ago", g / 60),
        g if g < 86_400 => format!("{} h ago", g / 3600),
        g if g < 7 * 86_400 => format!("{} d ago", g / 86_400),
        _ => date(seconds),
    }
}

pub fn needs(page: &str) -> Vec<(String, Value)> {
    let parts: Vec<&str> = page.split('/').collect();
    let one = |name: &str, request: Value| (name.to_owned(), request);
    let info = |chat: i64| match super_of(chat) {
        0 => json!({"@type": "getBasicGroupFullInfo", "basic_group_id": -chat}),
        s => json!({"@type": "getSupergroupFullInfo", "supergroup_id": s}),
    };
    match parts.as_slice() {
        ["chat", c] | ["chat", c, "type"] | ["perms", c] => {
            let chat = number(c);
            vec![one(&format!("chat/{c}"), json!({"@type": "getChat", "chat_id": chat})), one(&format!("info/{c}"), info(chat))]
        }
        ["discussion", _] => vec![one("discussions", ask("getSuitableDiscussionChats"))],
        ["members", c, what, from] => {
            let chat = number(c);
            let (what, query) = what.split_once(':').unwrap_or((what, ""));
            let request = match super_of(chat) {
                0 => json!({"@type": "searchChatMembers", "chat_id": chat, "query": query, "limit": 200}),
                s => {
                    let filter = match what {
                        "admins" => json!({"@type": "supergroupMembersFilterAdministrators"}),
                        "banned" => json!({"@type": "supergroupMembersFilterBanned", "query": query}),
                        "limited" => json!({"@type": "supergroupMembersFilterRestricted", "query": query}),
                        "bots" => json!({"@type": "supergroupMembersFilterBots"}),
                        _ if !query.is_empty() => json!({"@type": "supergroupMembersFilterSearch", "query": query}),
                        _ => json!({"@type": "supergroupMembersFilterRecent"}),
                    };
                    json!({"@type": "getSupergroupMembers", "supergroup_id": s, "filter": filter, "offset": number(from), "limit": PAGE})
                }
            };
            vec![one(page, request)]
        }
        ["member", c, u] => vec![one(page, json!({"@type": "getChatMember", "chat_id": number(c), "member_id": sender(number(u))}))],
        ["invites", c] => vec![
            // 0 is replaced by the user's own number.
            one(page, json!({"@type": "getChatInviteLinks", "chat_id": number(c), "creator_user_id": 0, "is_revoked": false, "offset_date": 0, "offset_invite_link": "", "limit": 100})),
            one(&format!("{page}/old"), json!({"@type": "getChatInviteLinks", "chat_id": number(c), "creator_user_id": 0, "is_revoked": true, "offset_date": 0, "offset_invite_link": "", "limit": 100})),
        ],
        ["requests", c] => vec![one(page, json!({"@type": "getChatJoinRequests", "chat_id": number(c), "invite_link": "", "query": "", "offset_request": null, "limit": 100}))],
        ["events", c] => vec![one(page, json!({"@type": "getChatEventLog", "chat_id": number(c), "query": "", "from_event_id": 0, "limit": 100, "filters": null, "user_ids": []}))],
        ["topics", c] => vec![one(page, json!({
            "@type": "getForumTopics", "chat_id": number(c), "query": "", "icon_custom_emoji_id": 0, "exclude_open": false, "exclude_closed": false,
            "offset_date": 0, "offset_message_id": 0, "offset_forum_topic_id": 0, "limit": 100
        }))],
        ["topic", c, _] => needs(&format!("topics/{c}")),
        ["similar", c] => vec![one(page, json!({"@type": "getChatSimilarChats", "chat_id": number(c)}))],
        ["scheduled", c] => vec![one(page, json!({"@type": "getChatScheduledMessages", "chat_id": number(c)}))],
        ["later", c, _] => needs(&format!("scheduled/{c}")),
        ["notify", c] => vec![one(&format!("chat/{c}"), json!({"@type": "getChat", "chat_id": number(c)}))],
        ["exceptions"] => ["PrivateChats", "GroupChats", "ChannelChats"]
            .iter()
            .map(|s| one(&format!("exceptions/{s}"), json!({"@type": "getChatNotificationSettingsExceptions", "scope": ask(&format!("notificationSettingsScope{s}")), "compare_sound": false})))
            .collect(),
        ["speaker", c] => vec![
            one(page, json!({"@type": "getChatAvailableMessageSenders", "chat_id": number(c)})),
            one(&format!("chat/{c}"), json!({"@type": "getChat", "chat_id": number(c)})),
        ],
        ["person", u] => vec![
            one(&format!("user/{u}"), json!({"@type": "getUser", "user_id": number(u)})),
            one(page, json!({"@type": "getUserFullInfo", "user_id": number(u)})),
        ],
        ["person", u, c] => {
            let mut all = needs(&format!("person/{u}"));
            all.extend(needs(&format!("member/{c}/{u}")));
            all
        }
        ["common", u] => vec![one(page, json!({"@type": "getGroupsInCommon", "user_id": number(u), "offset_chat_id": 0, "limit": 100}))],
        ["from", c, u] => vec![one(page, json!({
            "@type": "searchChatMessages", "chat_id": number(c), "topic_id": null, "query": "", "sender_id": sender(number(u)),
            "from_message_id": 0, "offset": 0, "limit": 100, "filter": null
        }))],
        ["message", c, m] => {
            let of = |what: &str| json!({"@type": what, "chat_id": number(c), "message_id": number(m)});
            let mut hearts = of("getMessageAddedReactions");
            (hearts["reaction_type"], hearts["offset"], hearts["limit"]) = (Value::Null, json!(""), json!(100));
            vec![one(&format!("{page}/hearts"), hearts), one(&format!("{page}/seen"), of("getMessageViewers")), one(&format!("{page}/date"), of("getMessageReadDate"))]
        }
        ["voters", c, m, o] => vec![one(page, json!({"@type": "getPollVoters", "chat_id": number(c), "message_id": number(m), "option_id": number(o), "offset": 0, "limit": 50}))],
        ["sets"] => vec![one("sets", json!({"@type": "getInstalledStickerSets", "sticker_type": regular()}))],
        ["sets", "new"] => vec![one(page, json!({"@type": "getTrendingStickerSets", "sticker_type": regular(), "offset": 0, "limit": 60}))],
        ["sets", "old"] => vec![one(page, json!({"@type": "getArchivedStickerSets", "sticker_type": regular(), "offset_sticker_set_id": 0, "limit": 100}))],
        ["sets", "find", words] => vec![one(page, json!({"@type": "searchStickerSets", "sticker_type": regular(), "query": words}))],
        ["set", _] => needs("sets"),
        ["session", _] => vec![one("sessions", ask("getActiveSessions"))],
        ["storage-chats"] => vec![one(page, json!({"@type": "getStorageStatistics", "chat_limit": 30}))],
        ["folder-ideas"] => vec![one(page, ask("getRecommendedChatFolders"))],
        ["folder-links", f] => vec![one(page, json!({"@type": "getChatFolderInviteLinks", "chat_folder_id": number(f)})), one(&format!("folder/{f}"), json!({"@type": "getChatFolder", "chat_folder_id": number(f)}))],
        ["my-channel"] => vec![one(page, ask("getSuitablePersonalChats"))],
        _ => vec![],
    }
}

fn who(s: &State, id: i64) -> String {
    let name = if id > 0 { s.users.get(&id).map(|u| u.name.clone()) } else { None };
    name.or_else(|| s.chats.get(&id).map(|c| s.title(c))).filter(|n| !n.is_empty()).unwrap_or_else(|| "Someone".into())
}

/// A person or chat with their picture.
fn faced(id: i64, name: &str, detail: impl Into<String>, to: &str) -> Row {
    link(to, name, detail, &format!("face:{id}"))
}

fn standing(v: &Value) -> String {
    let s = &v["status"];
    let own = text(&v["tag"]);
    let what = match kind(s) {
        "chatMemberStatusCreator" => "Owner".to_owned(),
        "chatMemberStatusAdministrator" => "Admin".to_owned(),
        "chatMemberStatusRestricted" => "Restricted".to_owned(),
        "chatMemberStatusBanned" => "Removed".to_owned(),
        "chatMemberStatusLeft" => "Not a member".to_owned(),
        _ => String::new(),
    };
    match (own.is_empty(), what.is_empty()) {
        (true, _) => what,
        (_, true) => own,
        _ => format!("{what}, {own}"),
    }
}

/// One line about something that happened in a group.
fn event(s: &State, a: &Value) -> String {
    let said = |m: &Value| parse::summary(&parse::content(&m["content"])).replace('\n', " ");
    let on = |key: &str, yes: &str, no: &str| if a[key] == true { yes.to_owned() } else { no.to_owned() };
    match kind(a) {
        "chatEventMessageEdited" => format!("Changed \"{}\" to \"{}\"", said(&a["old_message"]), said(&a["new_message"])),
        "chatEventMessageDeleted" => format!("Deleted \"{}\"", said(&a["message"])),
        "chatEventMessagePinned" => format!("Pinned \"{}\"", said(&a["message"])),
        "chatEventMessageUnpinned" => format!("Unpinned \"{}\"", said(&a["message"])),
        "chatEventPollStopped" => format!("Closed the poll \"{}\"", said(&a["message"])),
        "chatEventMemberJoined" => "Joined".into(),
        "chatEventMemberJoinedByInviteLink" => "Joined with an invite link".into(),
        "chatEventMemberJoinedByRequest" => format!("Was let in by {}", who(s, int(&a["approver_user_id"]))),
        "chatEventMemberInvited" => format!("Added {}", who(s, int(&a["user_id"]))),
        "chatEventMemberLeft" => "Left".into(),
        "chatEventMemberPromoted" => format!("Changed the admin rights of {}", who(s, int(&a["user_id"]))),
        "chatEventMemberRestricted" => format!("Changed what {} may do", who(s, sender_of(&a["member_id"]))),
        "chatEventMemberTagChanged" => format!("Gave {} the title \"{}\"", who(s, int(&a["user_id"])), text(&a["new_tag"])),
        "chatEventAvailableReactionsChanged" => "Changed the allowed reactions".into(),
        "chatEventDescriptionChanged" => "Changed the description".into(),
        "chatEventLinkedChatChanged" => "Changed the linked chat".into(),
        "chatEventMessageAutoDeleteTimeChanged" => "Changed the auto-delete timer".into(),
        "chatEventPermissionsChanged" => "Changed what members may do".into(),
        "chatEventPhotoChanged" => "Changed the picture".into(),
        "chatEventSlowModeDelayChanged" => format!("Set slow mode to {} seconds", int(&a["new_slow_mode_delay"])),
        "chatEventTitleChanged" => format!("Changed the name to {}", text(&a["new_title"])),
        "chatEventUsernameChanged" => format!("Changed the public name to {}", text(&a["new_username"])),
        "chatEventHasProtectedContentToggled" => on("has_protected_content", "Turned off saving and forwarding", "Allowed saving and forwarding"),
        "chatEventInvitesToggled" => on("can_invite_users", "Let members add people", "Stopped members from adding people"),
        "chatEventIsAllHistoryAvailableToggled" => on("is_all_history_available", "Showed the history to new members", "Hid the history from new members"),
        "chatEventHasAggressiveAntiSpamEnabledToggled" => on("has_aggressive_anti_spam_enabled", "Turned strict spam control on", "Turned strict spam control off"),
        "chatEventSignMessagesToggled" => on("sign_messages", "Turned signatures on", "Turned signatures off"),
        "chatEventInviteLinkEdited" => "Changed an invite link".into(),
        "chatEventInviteLinkRevoked" => "Turned off an invite link".into(),
        "chatEventInviteLinkDeleted" => "Deleted an invite link".into(),
        "chatEventVideoChatCreated" => "Started a video chat".into(),
        "chatEventVideoChatEnded" => "Ended the video chat".into(),
        "chatEventIsForumToggled" => on("is_forum", "Turned topics on", "Turned topics off"),
        "chatEventForumTopicCreated" => format!("Started the topic {}", text(&a["topic_info"]["name"])),
        "chatEventForumTopicEdited" => format!("Changed the topic {}", text(&a["new_topic_info"]["name"])),
        "chatEventForumTopicToggleIsClosed" => format!("Opened or closed the topic {}", text(&a["topic_info"]["name"])),
        "chatEventForumTopicDeleted" => format!("Deleted the topic {}", text(&a["topic_info"]["name"])),
        _ => "Changed a setting".into(),
    }
}

fn message_line(m: &Value) -> String {
    parse::summary(&parse::content(&m["content"])).replace('\n', " ").chars().take(80).collect()
}

/// The chats a request answered with, as links to them.
fn chats(s: &State, v: &Value, to: impl Fn(i64) -> String) -> Vec<Row> {
    array(&v["chat_ids"]).iter().map(int).map(|id| {
        let n = s.row(id).map_or(0, |c| c.members);
        faced(id, &who(s, id), if n > 0 { format!("{n} members") } else { String::new() }, &to(id))
    }).collect()
}

/// `None` when the page is not one of these.
pub fn page(id: &str, s: &State, cache: &Cache) -> Option<(String, Vec<Section>)> {
    let none = Value::Null;
    let get = |name: &str| cache.get(name).unwrap_or(&none);
    let parts: Vec<&str> = id.split('/').collect();
    Some(match parts.as_slice() {
        ["chat", c] => {
            let chat = number(c);
            let (v, full) = (get(&format!("chat/{c}")), get(&format!("info/{c}")));
            let group = s.group(chat).unwrap_or(&none);
            let row_of = s.row(chat);
            let channel = row_of.as_ref().is_some_and(|r| r.kind == ChatKind::Channel);
            let what = if channel { "channel" } else { "group" };
            let big = super_of(chat) != 0;
            let owner = kind(&group["status"]) == "chatMemberStatusCreator";
            let may = |right: &str| s.may(chat, right) || (!channel && v["permissions"][right] == true);
            let title = row_of.as_ref().map(|r| r.title.clone()).unwrap_or_default();
            let about = text(&full["description"]);
            let mut out = Vec::new();
            if may("can_change_info") {
                out.push(section("", "", vec![
                    form(&format!("{id}/title"), "Name", title.as_str(), "pencil-simple-bold", "Save", &[("Name", &title, false)]),
                    form(&format!("{id}/about"), "Description", if about.is_empty() { "None" } else { &about }, "info", "Save", &[("What it is about", &about, false)]),
                    link(&format!("photo:{c}"), "Change the picture", "", "camera"),
                ]));
            }
            let n = |key: &str| match int(&full[key]) { 0 => String::new(), n => n.to_string() };
            let mut people = vec![link(&format!("members/{c}/all/0"), if channel { "Subscribers" } else { "Members" }, row_of.as_ref().map(|r| r.members.to_string()).filter(|n| n != "0").unwrap_or_default(), "users-three")];
            if big {
                people.push(link(&format!("members/{c}/admins/0"), "Admins", n("administrator_count"), "shield-check"));
            }
            if s.may(chat, "can_restrict_members") && big {
                if !channel {
                    people.push(link(&format!("members/{c}/limited/0"), "Restricted people", n("restricted_count"), "lock"));
                }
                people.push(link(&format!("members/{c}/banned/0"), "Removed people", n("banned_count"), "prohibit"));
            }
            if may("can_invite_users") {
                people.push(row(&format!("{id}/people"), "Add people", "", "plus", RowKind::Chats { selected: vec![] }));
            }
            if s.may(chat, "can_invite_users") {
                people.push(link(&format!("invites/{c}"), "Invite links", "", "link"));
                let waiting = row_of.as_ref().map_or(0, |r| r.waiting);
                if waiting > 0 {
                    people.push(link(&format!("requests/{c}"), "Waiting to join", waiting.to_string(), "hourglass"));
                }
            }
            out.push(section("People", "", people));
            let mut rules = Vec::new();
            if s.may(chat, "can_restrict_members") && !channel {
                rules.push(link(&format!("perms/{c}"), "What members may do", "", "sliders-horizontal"));
            }
            if s.may(chat, "can_change_info") {
                if owner {
                    let name = text(&group["usernames"]["editable_username"]);
                    rules.push(link(&format!("chat/{c}/type"), "Public or private", if name.is_empty() { "Private".into() } else { format!("t.me/{name}") }, "globe"));
                }
                let all = kind(&v["available_reactions"]) == "chatAvailableReactionsAll";
                let some = !array(&v["available_reactions"]["reactions"]).is_empty();
                rules.push(choice(&format!("{id}/reactions"), "Reactions", "heart", &[("all", "All"), ("few", "A few"), ("none", "None")], if all { "all" } else if some { "few" } else { "none" }.into()));
                rules.push(choice(&format!("{id}/timer"), "Delete messages after", "timer", &[("0", "Never"), ("86400", "1 day"), ("604800", "1 week"), ("2678400", "1 month")], int(&v["message_auto_delete_time"]).to_string()));
                rules.push(toggle(&format!("{id}/protected"), "No saving or forwarding", "", v["has_protected_content"] == true));
                if channel {
                    rules.push(toggle(&format!("{id}/signed"), "Show who wrote a post", "", group["sign_messages"] == true));
                    rules.push(link(&format!("discussion/{c}"), "Discussion group", match int(&full["linked_chat_id"]) { 0 => "None".into(), d => who(s, d) }, "chat-circle"));
                } else {
                    if big && owner {
                        rules.push(toggle(&format!("{id}/forum"), "Topics", "Splits the group into separate talks", group["is_forum"] == true));
                    }
                    if big {
                        rules.push(toggle(&format!("{id}/history"), "New members see older messages", "", full["is_all_history_available"] == true));
                    }
                    if full["can_hide_members"] == true {
                        rules.push(toggle(&format!("{id}/hidden"), "Hide the list of members", "", full["has_hidden_members"] == true));
                    }
                    if full["can_toggle_aggressive_anti_spam"] == true {
                        rules.push(toggle(&format!("{id}/spam"), "Strict spam control", "", full["has_aggressive_anti_spam_enabled"] == true));
                    }
                }
            }
            if !rules.is_empty() {
                out.push(section("Rules", "", rules));
            }
            let mut more = Vec::new();
            if group["is_forum"] == true {
                more.push(link(&format!("topics/{c}"), "Topics", "", "article"));
            }
            if row_of.as_ref().is_some_and(|r| r.manages) && big {
                more.push(link(&format!("events/{c}"), "Recent actions", "What admins and members did in the last two days", "clock-bold"));
            }
            if channel {
                more.push(link(&format!("similar/{c}"), "Similar channels", "", "screencast"));
            }
            if !big && owner {
                more.push(action(&format!("{id}/upgrade"), "Upgrade the group", "Topics, more admins, a public name and slow mode", "arrow-up", "Upgrade this group? It can't be made small again.", false));
            }
            if owner {
                more.push(action(&format!("{id}/delete"), &format!("Delete this {what} for everyone"), "", "trash", &format!("Delete {title} with all its messages, for everyone? This can't be undone."), true));
            }
            if !more.is_empty() {
                out.push(section("", "", more));
            }
            (title, out)
        }
        ["chat", c, "type"] => {
            let chat = number(c);
            let group = s.group(chat).unwrap_or(&none);
            let name = text(&group["usernames"]["editable_username"]);
            ("Public or private".into(), vec![
                section("", "With a public name everybody can find and read it. Leave it empty to keep it private.", vec![
                    form(&format!("chat/{c}/username"), "Public name", if name.is_empty() { "None".into() } else { format!("t.me/{name}") }, "at", "Save", &[("Public name", &name, false)]),
                ]),
                section("", "", vec![
                    toggle(&format!("chat/{c}/approve"), "Admins let people in", "", group["join_by_request"] == true),
                    toggle(&format!("chat/{c}/members-only"), "Only members can write", "", group["join_to_send_messages"] == true),
                ]),
            ])
        }
        ["perms", c] => {
            let (v, full) = (get(&format!("chat/{c}")), get(&format!("info/{c}")));
            let mut out = vec![section("Members may", "Admins have their own rights.", PERMS.iter().map(|(k, t)| toggle(&format!("perms/{c}/{k}"), t, "", v["permissions"][*k] == true)).collect())];
            if super_of(number(c)) != 0 {
                out.push(section("", "How long people wait between two messages.", vec![choice(&format!("perms/{c}/slow"), "Slow mode", "timer", &SLOW, int(&full["slow_mode_delay"]).to_string())]));
            }
            ("What members may do".into(), out)
        }
        ["discussion", c] => {
            let now = get(&format!("info/{c}"));
            let mut rows = vec![];
            if int(&now["linked_chat_id"]) != 0 {
                rows.push(action(&format!("discuss/{c}/0"), "Take the group away", "", "trash", "Posts can't be commented on after that. Go on?", true));
            }
            rows.extend(array(&get("discussions")["chat_ids"]).iter().map(int).map(|g| Row { icon: format!("face:{g}"), ..action(&format!("discuss/{c}/{g}"), &who(s, g), "", "", &format!("Use {} for comments?", who(s, g)), false) }));
            ("Discussion group".into(), vec![section("", "People comment on posts in this group. You can use a group you own.", rows)])
        }
        ["members", c, what, from] => {
            let v = get(id);
            let chat = number(c);
            let (what, query) = what.split_once(':').unwrap_or((what, ""));
            let rows: Vec<Row> = array(&v["members"]).iter().filter(|m| super_of(chat) != 0 || what == "all" || matches!((what, kind(&m["status"])), ("admins", "chatMemberStatusCreator" | "chatMemberStatusAdministrator"))).map(|m| {
                let u = sender_of(&m["member_id"]);
                faced(u, &who(s, u), standing(m), &if u > 0 { format!("person/{u}/{c}") } else { format!("chat:{u}") })
            }).collect();
            let mut out = vec![];
            if matches!(what, "all" | "banned" | "limited") {
                out.push(section("", "", vec![form(&format!("find-member/{c}/{what}"), "Find somebody", query, "magnifying-glass", "Find", &[("Name", query, false)])]));
            }
            let more = (rows.len() as i64 >= PAGE).then(|| link(&format!("members/{c}/{what}/{}", number(from) + PAGE), "Show more", "", "caret-right"));
            let empty = match what { "banned" => "Nobody was removed.", "limited" => "Nobody is restricted.", _ if v.is_null() => "", _ => "Nobody found, or the list is hidden." };
            out.push(section("", if rows.is_empty() { empty } else { "" }, rows.into_iter().chain(more).collect()));
            (match what { "admins" => "Admins", "banned" => "Removed people", "limited" => "Restricted people", _ => "Members" }.into(), out)
        }
        ["member", c, u] => {
            let (chat, user) = (number(c), number(u));
            let v = get(id);
            let (status, name) = (&v["status"], who(s, user));
            let channel = s.chats.get(&chat).is_some_and(|c| c.kind == Some(ChatKind::Channel));
            let mut out = vec![];
            let mine = |right: &str| s.may(chat, right);
            let state = kind(status);
            if state == "chatMemberStatusCreator" {
                return Some((name, vec![section("", "The owner may do everything.", vec![])]));
            }
            let admin = state == "chatMemberStatusAdministrator";
            if mine("can_promote_members") {
                if admin {
                    if status["can_be_edited"] == true {
                        out.push(section("As an admin they may", "", RIGHTS.iter().filter(|r| if channel { r.3 } else { r.2 }).map(|(k, t, ..)| toggle(&format!("{id}/right/{k}"), t, "", status["rights"][*k] == true)).collect()));
                        out.push(section("", "", vec![action(&format!("{id}/member"), "Take the admin rights away", "", "shield-check", &format!("Make {name} an ordinary member again?"), true)]));
                    } else {
                        out.push(section("", "Another admin gave them their rights, so only that admin or the owner can change them.", vec![]));
                    }
                } else {
                    out.push(section("", "", vec![action(&format!("{id}/admin"), "Make an admin", "", "shield-check", &format!("Make {name} an admin?"), false)]));
                }
            }
            if !channel && (mine("can_manage_tags") || mine("can_promote_members")) && super_of(chat) != 0 {
                let own = text(&v["tag"]);
                out.push(section("", "A short word next to their name.", vec![form(&format!("{id}/tag"), "Title", if own.is_empty() { "None" } else { &own }, "tag", "Save", &[("Title", &own, false)])]));
            }
            if mine("can_restrict_members") && !admin {
                let limited = state == "chatMemberStatusRestricted";
                if !channel && super_of(chat) != 0 {
                    if limited {
                        out.push(section("They may", match int(&status["restricted_until_date"]) { 0 => String::new(), d => format!("Until {}", date(d)) }.as_str(),
                            PERMS.iter().map(|(k, t)| toggle(&format!("{id}/perm/{k}"), t, "", status["permissions"][*k] == true)).collect()));
                        out.push(section("", "", vec![action(&format!("{id}/member"), "Lift all restrictions", "", "lock-open", "", false)]));
                    } else if state != "chatMemberStatusBanned" {
                        out.push(section("", "", vec![choice(&format!("{id}/limit"), "Stop them from writing", "lock", &[("", "Not now"), ("86400", "For a day"), ("604800", "For a week"), ("2592000", "For a month"), ("0", "For good")], String::new())]));
                    }
                }
                out.push(section("", "", if state == "chatMemberStatusBanned" {
                    vec![action(&format!("{id}/left"), "Let them come back", "", "check-circle", "", false)]
                } else {
                    vec![
                        action(&format!("{id}/left"), "Remove", "They can join again", "sign-out", &format!("Remove {name}?"), true),
                        action(&format!("{id}/banned"), "Remove for good", "They can't join again", "prohibit", &format!("Remove {name} and keep them out?"), true),
                    ]
                }));
            }
            if kind(&s.group(chat).unwrap_or(&none)["status"]) == "chatMemberStatusCreator" && super_of(chat) != 0 && !matches!(state, "chatMemberStatusLeft" | "chatMemberStatusBanned") {
                out.push(section("", "Needs your two-step password. You stay an admin.", vec![form(&format!("{id}/owner"), "Hand over the group", "", "key", "Hand over", &[("Your two-step password", "", true)])]));
            }
            (name, out)
        }
        ["invites", c] => {
            let list = |v: &Value, old: bool| -> Vec<Section> {
                array(&v["invite_links"]).iter().map(|l| {
                    let url = text(&l["invite_link"]);
                    let short = url.rsplit('/').next().unwrap_or_default().to_owned();
                    let name = text(&l["name"]);
                    let mut facts = vec![match int(&l["member_count"]) { 1 => "1 person joined".to_owned(), n => format!("{n} people joined") }];
                    if int(&l["member_limit"]) > 0 { facts.push(format!("for {} people", int(&l["member_limit"]))); }
                    if int(&l["expiration_date"]) > 0 { facts.push(format!("until {}", date(int(&l["expiration_date"])))); }
                    if l["creates_join_request"] == true { facts.push("admins let people in".into()); }
                    let title = if l["is_primary"] == true { "Main link" } else if name.is_empty() { "Link" } else { &name };
                    let mut rows = vec![];
                    if old {
                        rows.push(action(&format!("invite/{c}/forget/{short}"), &url, facts.join(", "), "trash", "Delete this link from the list?", true));
                    } else {
                        rows.push(link(&format!("copy:{url}"), &url, facts.join(", "), "copy"));
                        rows.push(action(&format!("invite/{c}/{}/{short}", if l["is_primary"] == true { "renew" } else { "revoke" }), if l["is_primary"] == true { "Make a new main link" } else { "Turn off" }, "", "prohibit", "Nobody can join with this link after that. Go on?", true));
                    }
                    section(title, "", rows)
                }).collect()
            };
            let mut out = vec![section("", "", vec![form(&format!("invite/{c}/new"), "New link", "", "plus", "Create", &[("Name, only admins see it", "", false), ("Days it works, empty for ever", "", false), ("How many people, empty for all", "", false)])])];
            out.extend(list(get(id), false));
            let old = list(get(&format!("{id}/old")), true);
            if !old.is_empty() {
                out.push(section("Turned off", "", old.into_iter().flat_map(|s| s.rows).collect()));
            }
            ("Invite links".into(), out)
        }
        ["requests", c] => {
            let all = array(&get(id)["requests"]);
            let mut out = vec![];
            for r in all {
                let u = int(&r["user_id"]);
                let bio = text(&r["bio"]);
                out.push(section("", "", vec![
                    faced(u, &who(s, u), if bio.is_empty() { ago(int(&r["date"])) } else { bio }, &format!("person/{u}")),
                    action(&format!("request/{c}/{u}/1"), "Let in", "", "check-circle", "", false),
                    action(&format!("request/{c}/{u}/0"), "Refuse", "", "x", "", true),
                ]));
            }
            if all.len() > 1 {
                out.push(section("", "", vec![action(&format!("request/{c}/all/1"), "Let everybody in", "", "checks-bold", "Let everybody in who is waiting?", false)]));
            }
            if all.is_empty() {
                out.push(section("", "Nobody is waiting.", vec![]));
            }
            ("Waiting to join".into(), out)
        }
        ["events", _] => {
            let rows: Vec<Row> = array(&get(id)["events"]).iter().map(|e| {
                let u = sender_of(&e["member_id"]);
                row("", &who(s, u), format!("{}\n{}", event(s, &e["action"]), ago(int(&e["date"]))), &format!("face:{u}"), RowKind::Info)
            }).collect();
            ("Recent actions".into(), vec![section("", if rows.is_empty() { "Nothing in the last two days." } else { "" }, rows)])
        }
        ["topics", c] => {
            let chat = number(c);
            let may = s.may(chat, "can_manage_topics");
            let start = may || get(&format!("chat/{c}"))["permissions"]["can_create_topics"] == true || s.joined(chat);
            let mut rows: Vec<Row> = array(&get(id)["topics"]).iter().filter(|t| t["info"]["is_hidden"] != true).map(|t| {
                let i = &t["info"];
                let unread = int(&t["unread_count"]);
                let line = message_line(&t["last_message"]);
                let detail = if unread > 0 { format!("{unread} new. {line}") } else { line };
                link(&format!("thread:{c}/{}/{}", int(&i["forum_topic_id"]), text(&i["name"])), &text(&i["name"]), detail, if i["is_closed"] == true { "lock" } else if t["is_pinned"] == true { "push-pin" } else { "chat-circle" })
            }).collect();
            rows.insert(0, link(&format!("thread:{c}/0/"), "All messages", "Every topic in one place", "users-three"));
            let mut out = vec![section("", "", rows)];
            if start {
                out.push(section("", "", vec![form(&format!("topic-new/{c}"), "New topic", "", "plus", "Create", &[("Name", "", false)])]));
            }
            if may {
                out.push(section("Look after them", "", array(&get(id)["topics"]).iter().map(|t| link(&format!("topic/{c}/{}", int(&t["info"]["forum_topic_id"])), &text(&t["info"]["name"]), "", "sliders-horizontal")).collect()));
            }
            ("Topics".into(), out)
        }
        ["topic", c, t] => {
            let all = array(&get(&format!("topics/{c}"))["topics"]);
            let v = all.iter().find(|v| int(&v["info"]["forum_topic_id"]) == number(t)).unwrap_or(&none);
            let name = text(&v["info"]["name"]);
            ("Topic".into(), vec![
                section("", "", vec![
                    form(&format!("{id}/name"), "Name", name.as_str(), "pencil-simple-bold", "Save", &[("Name", &name, false)]),
                    toggle(&format!("{id}/pinned"), "Keep at the top", "", v["is_pinned"] == true),
                    toggle(&format!("{id}/closed"), "Closed", "Only admins can write in it", v["info"]["is_closed"] == true),
                ]),
                section("", "", vec![action(&format!("{id}/delete"), "Delete this topic", "", "trash", &format!("Delete {name} with all its messages?"), true)]),
            ])
        }
        ["similar", _] => {
            let rows = chats(s, get(id), |c| format!("chat:{c}"));
            ("Similar channels".into(), vec![section("", if rows.is_empty() { "Telegram knows none." } else { "" }, rows)])
        }
        ["common", _] => {
            let rows = chats(s, get(id), |c| format!("chat:{c}"));
            ("Groups in common".into(), vec![section("", if rows.is_empty() { "You share no groups." } else { "" }, rows)])
        }
        ["from", c, u] => {
            let rows: Vec<Row> = array(&get(id)["messages"]).iter().map(|m| link(&format!("at:{c}/{}", int(&m["id"])), &message_line(m), format!("at:{}", int(&m["date"])), "chat-circle")).collect();
            (format!("Messages of {}", who(s, number(u))), vec![section("", if rows.is_empty() { "Nothing found." } else { "" }, rows)])
        }
        ["scheduled", c] => {
            let rows: Vec<Row> = array(&get(id)["messages"]).iter().map(|m| {
                let at = int(&m["scheduling_state"]["send_date"]);
                link(&format!("later/{c}/{}", int(&m["id"])), &message_line(m), if at > 0 { format!("at:{at}") } else { "When they come online".into() }, "clock-bold")
            }).collect();
            ("To be sent later".into(), vec![section("", if rows.is_empty() { "Nothing is waiting to be sent." } else { "" }, rows)])
        }
        ["later", c, m] => {
            let all = array(&get(&format!("scheduled/{c}"))["messages"]);
            let v = all.iter().find(|v| int(&v["id"]) == number(m)).unwrap_or(&none);
            let gone = v.is_null();
            ("To be sent later".into(), if gone { vec![section("", "This message was sent or deleted.", vec![])] } else {
                vec![section("", "", vec![
                    row("", &parse::summary(&parse::content(&v["content"])), format!("at:{}", int(&v["scheduling_state"]["send_date"])), "clock-bold", RowKind::Info),
                    action(&format!("{id}/now"), "Send now", "", "paper-plane-tilt-fill", "", false),
                    choice(&format!("{id}/wait"), "Send it", "timer", &[("", "As planned"), ("3600", "An hour later"), ("86400", "A day later"), ("604800", "A week later")], String::new()),
                    action(&format!("{id}/delete"), "Delete", "", "trash", "Delete this message? It was not sent yet.", true),
                ])]
            })
        }
        ["notify", c] => {
            let v = &get(&format!("chat/{c}"))["notification_settings"];
            let now = if v["use_default_mute_for"] == true { "default".to_owned() } else { match int(&v["mute_for"]) { 0 => "0", m if m > 31_536_000 => "2000000000", m if m > 28_800 => "172800", m if m > 3600 => "28800", _ => "3600" }.to_owned() };
            let three = |key: &str, title: &str, off: bool| {
                let on = (v[key] == true) != off;
                choice(&format!("{id}/{key}"), title, "", &[("default", "Default"), ("1", "On"), ("0", "Off")], if v[format!("use_default_{key}").as_str()] == true { "default" } else if on { "1" } else { "0" }.into())
            };
            (format!("Notifications of {}", who(s, number(c))), vec![
                section("", "", vec![choice(&format!("{id}/mute"), "Notifications", "bell", &MUTES, now)]),
                section("", "\"Default\" follows the notification settings of the whole app.", vec![
                    choice(&format!("{id}/sound"), "Sound", "", &[("default", "Default"), ("1", "On"), ("0", "Off")], if v["use_default_sound"] == true { "default" } else if text(&v["sound_id"]) == "0" { "0" } else { "1" }.into()),
                    three("show_preview", "Show the message text", false),
                    three("disable_pinned_message_notifications", "Pinned messages", true),
                    three("disable_mention_notifications", "Mentions", true),
                ]),
            ])
        }
        ["exceptions"] => {
            let groups = [("PrivateChats", "Private chats"), ("GroupChats", "Groups"), ("ChannelChats", "Channels")];
            let mut out: Vec<Section> = groups.iter().map(|(k, t)| section(t, "", chats(s, get(&format!("exceptions/{k}")), |c| format!("notify/{c}")))).filter(|s| !s.rows.is_empty()).collect();
            if out.is_empty() {
                out.push(section("", "Every chat follows the settings above. Open a chat's profile to give it its own.", vec![]));
            }
            ("Chats with their own settings".into(), out)
        }
        ["speaker", c] => {
            let now = sender_of(&get(&format!("chat/{c}"))["message_sender_id"]);
            let options: Vec<(String, String)> = array(&get(id)["senders"]).iter().filter(|v| v["needs_premium"] != true).map(|v| sender_of(&v["sender"])).map(|i| (i.to_string(), if i == s.me { "Yourself".into() } else { who(s, i) })).collect();
            let options: Vec<(&str, &str)> = options.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            ("Write as".into(), vec![section("", if options.len() < 2 { "In this group you can only write as yourself." } else { "In public groups you can speak as one of your channels." }, if options.len() < 2 { vec![] } else { vec![choice(&format!("{id}/as"), "Write as", "user-circle", &options, now.to_string())] })])
        }
        ["person", u] | ["person", u, _] => {
            let user = number(u);
            let (v, full) = (get(&format!("user/{u}")), get(&format!("person/{u}")));
            let known = s.users.get(&user);
            let name = who(s, user);
            let bot = known.is_some_and(|k| k.bot);
            let mut facts = Vec::new();
            let tag = known.map(|k| k.username.clone()).unwrap_or_default();
            if !tag.is_empty() {
                facts.push(link(&format!("copy:https://t.me/{tag}"), &format!("@{tag}"), "Username", "at"));
            }
            let phone = text(&v["phone_number"]);
            if !phone.is_empty() {
                facts.push(link(&format!("copy:+{phone}"), &format!("+{phone}"), "Phone number", "phone"));
            }
            let bio = text(&if bot { &full["bot_info"]["short_description"] } else { &full["bio"]["text"] }.clone());
            if !bio.is_empty() {
                facts.push(row("", &bio, "Bio", "info", RowKind::Info));
            }
            let b = &full["birthdate"];
            if b.is_object() {
                const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
                let month = MONTHS.get(int(&b["month"]).max(1) as usize - 1).copied().unwrap_or_default();
                facts.push(row("", &match int(&b["year"]) { 0 => format!("{} {month}", int(&b["day"])), y => format!("{} {month} {y}", int(&b["day"])) }, "Birthday", "gift", RowKind::Info));
            }
            let theirs = int(&full["personal_chat_id"]);
            if theirs != 0 {
                facts.push(link(&format!("chat:{theirs}"), &who(s, theirs), "Their channel", "screencast"));
            }
            let mut out = vec![section("", "", facts)];
            if user != s.me {
                out.push(section("", "", vec![
                    link(&format!("talk:{u}"), "Write a message", "", "chat-circle"),
                    link(&format!("notify/{u}"), "Notifications", "", "bell"),
                ]));
            }
            if let ["person", _, c] = parts.as_slice() {
                let m = get(&format!("member/{c}/{u}"));
                let mut rows = vec![];
                let role = standing(m);
                if !role.is_empty() {
                    rows.push(row("", &role, format!("In {}", who(s, number(c))), "shield-check", RowKind::Info));
                }
                if (s.may(number(c), "can_restrict_members") || s.may(number(c), "can_promote_members")) && user != s.me {
                    rows.push(link(&format!("member/{c}/{u}"), "Rights and restrictions", "", "sliders-horizontal"));
                }
                rows.push(link(&format!("from/{c}/{u}"), "Their messages here", "", "magnifying-glass"));
                out.push(section("In this group", "", rows));
            }
            if user != s.me && !bot {
                let n = int(&full["group_in_common_count"]);
                let mut rows = vec![];
                if n > 0 {
                    rows.push(link(&format!("common/{u}"), "Groups in common", n.to_string(), "users-three"));
                }
                let note = text(&full["note"]["text"]);
                if known.is_some_and(|k| k.contact) {
                    let (first, last) = (text(&v["first_name"]), text(&v["last_name"]));
                    rows.push(form(&format!("someone/{u}/name"), "Change their name", "Only you see it", "pencil-simple-bold", "Save", &[("First name", &first, false), ("Last name", &last, false)]));
                    rows.push(form(&format!("someone/{u}/note"), "Note", if note.is_empty() { "Only you see it" } else { &note }, "note-pencil", "Save", &[("Note", &note, false)]));
                    rows.push(toggle(&format!("someone/{u}/close"), "Close friend", "", known.is_some_and(|k| k.close)));
                } else {
                    let (first, last) = name.split_once(' ').unwrap_or((&name, ""));
                    rows.push(form(&format!("someone/{u}/name"), "Save to contacts", "", "user", "Save", &[("First name", first, false), ("Last name", last, false)]));
                }
                rows.push(action(&format!("someone/{u}/phone"), "Share my phone number", "", "phone", &format!("Show your phone number to {name}?"), false));
                out.push(section("", "", rows));
            }
            if user != s.me {
                let blocked = kind(&full["block_list"]) == "blockListMain";
                let mut rows = vec![if blocked { action(&format!("someone/{u}/unblock"), "Unblock", "", "prohibit", "", false) } else { action(&format!("someone/{u}/block"), "Block", "", "prohibit", &format!("Block {name}? They can't write to you or call you."), true) }];
                if known.is_some_and(|k| k.contact) {
                    rows.push(action(&format!("someone/{u}/forget"), "Remove from contacts", "", "trash", &format!("Remove {name} from your contacts?"), true));
                }
                out.push(section("", "", rows));
            }
            (name, out)
        }
        ["message", c, m] => {
            let (hearts, seen, read) = (get(&format!("{id}/hearts")), get(&format!("{id}/seen")), get(&format!("{id}/date")));
            let row_of = s.messages.get(&number(c)).and_then(|l| l.get(&number(m)));
            let mut out = vec![];
            let mut facts = vec![];
            if let Some(r) = row_of {
                facts.push(row("", &format!("at:{}", r.time), if r.edited { "Sent, and edited later" } else { "Sent" }, "clock-bold", RowKind::Info));
                if r.views > 0 {
                    facts.push(row("", &r.views.to_string(), "Views", "eye", RowKind::Info));
                }
                if r.origin != 0 {
                    facts.push(link(&if r.origin > 0 { format!("person/{}", r.origin) } else { format!("at:{}/{}", r.origin, r.origin_message) }, &who(s, r.origin), "Wrote it first", &format!("face:{}", r.origin)));
                }
            }
            let when = match kind(read) {
                "messageReadDateRead" => Some(format!("at:{}", int(&read["read_date"]))),
                "messageReadDateUnread" => Some("Not read yet".into()),
                "messageReadDateUserPrivacyRestricted" => Some("They don't show when they read messages".into()),
                "messageReadDateMyPrivacyRestricted" => Some("Turn on \"Show when I read messages\" to see this".into()),
                _ => None,
            };
            if let Some(t) = when.filter(|_| row_of.is_some_and(|r| r.outgoing)) {
                facts.push(row("", &t, "Read", "checks-bold", RowKind::Info));
            }
            out.push(section("", "", facts));
            let rows: Vec<Row> = array(&hearts["reactions"]).iter().map(|r| {
                let u = sender_of(&r["sender_id"]);
                let emoji = text(&r["type"]["emoji"]);
                faced(u, &if u == s.me { "You".into() } else { who(s, u) }, format!("{} {}", if emoji.is_empty() { "⭐" } else { &emoji }, ago(int(&r["date"]))), &if u > 0 { format!("person/{u}") } else { format!("chat:{u}") })
            }).collect();
            if !rows.is_empty() {
                out.push(section("Reactions", "", rows));
            }
            let rows: Vec<Row> = array(&seen["viewers"]).iter().map(|r| { let u = int(&r["user_id"]); faced(u, &who(s, u), ago(int(&r["view_date"])), &format!("person/{u}")) }).collect();
            if !rows.is_empty() {
                out.push(section("Seen by", "", rows));
            }
            ("About this message".into(), out)
        }
        ["voters", ..] => {
            let rows: Vec<Row> = array(&get(id)["voters"]).iter().map(|v| { let u = sender_of(&v["voter_id"]); faced(u, &who(s, u), ago(int(&v["date"])), &if u > 0 { format!("person/{u}") } else { format!("chat:{u}") }) }).collect();
            ("Who chose this".into(), vec![section("", if rows.is_empty() { "Nobody, or the poll is anonymous." } else { "" }, rows)])
        }
        ["sets", "new"] | ["sets", "old"] | ["sets", "find", _] => {
            let rows: Vec<Row> = array(&get(id)["sets"]).iter().map(|v| {
                let on = v["is_installed"] == true && v["is_archived"] != true;
                action(&format!("sticker/{}/{}", if on { "off" } else { "on" }, text(&v["id"])), &text(&v["title"]), format!("{} stickers. {}", int(&v["size"]), if on { "Tap to remove" } else { "Tap to add" }), if on { "check-circle" } else { "plus" }, "", false)
            }).collect();
            let title = match parts[1] { "new" => "New stickers", "old" => "Put away", _ => "Found stickers" };
            (title.into(), vec![section("", if rows.is_empty() { "Nothing here." } else { "" }, rows)])
        }
        ["set", n] => {
            let v = array(&get("sets")["sets"]).iter().find(|v| text(&v["id"]) == *n).unwrap_or(&none);
            let name = text(&v["title"]);
            (if name.is_empty() { "Sticker set".into() } else { name.clone() }, vec![
                section("", "", vec![
                    action(&format!("sticker/top/{n}"), "Move to the top", "", "arrow-up", "", false),
                    link(&format!("copy:https://t.me/addstickers/{}", text(&v["name"])), "Copy the link", "", "link"),
                    action(&format!("sticker/away/{n}"), "Put away", "You can bring it back", "archive", "", false),
                    action(&format!("sticker/off/{n}"), "Remove", "", "trash", &format!("Remove {name} from your stickers?"), true),
                ]),
            ])
        }
        ["session", n] => {
            let v = array(&get("sessions")["sessions"]).iter().find(|v| text(&v["id"]) == *n).unwrap_or(&none);
            let name = text(&v["device_model"]);
            let mut rows = vec![
                row("", &format!("{} {}", text(&v["application_name"]), text(&v["application_version"])), "App", "device-mobile", RowKind::Info),
                row("", &format!("{} {}", text(&v["platform"]), text(&v["system_version"])).trim(), "System", "devices", RowKind::Info),
                row("", &text(&v["location"]), "Place, from its address", "globe", RowKind::Info),
                row("", &ago(int(&v["last_active_date"])), "Last used", "clock-bold", RowKind::Info),
            ];
            rows.retain(|r| !r.title.is_empty());
            let mut out = vec![section("", "", rows)];
            if v["is_unconfirmed"] == true {
                out.push(section("Was this you?", "", vec![action(&format!("{id}/mine"), "Yes, it was me", "", "check-circle", "", false)]));
            }
            out.push(section("", "", vec![
                toggle(&format!("{id}/calls"), "Takes calls", "", v["can_accept_calls"] == true),
                toggle(&format!("{id}/secret"), "Takes secret chats", "", v["can_accept_secret_chats"] == true),
            ]));
            out.push(section("", "", vec![action(&format!("end-session/{n}"), "Log this device out", "", "sign-out", &format!("Log out {name}?"), true)]));
            (if name.is_empty() { "Device".into() } else { name }, out)
        }
        ["except", what] => {
            let rules = get(&format!("privacy/{what}"));
            let of = |users: &str, chats: &str| {
                let mut all: Vec<i64> = vec![];
                for r in array(&rules["rules"]) {
                    if kind(r) == users { all.extend(array(&r["user_ids"]).iter().map(int)); }
                    if kind(r) == chats { all.extend(array(&r["chat_ids"]).iter().map(int)); }
                }
                all
            };
            let line = |key: &str, title: &str, icon: &str, all: Vec<i64>| row(&format!("{id}/{key}"), title, match all.len() { 0 => "Nobody".into(), 1 => who(s, all[0]), n => format!("{n} people or groups") }, icon, RowKind::Chats { selected: all });
            ("Exceptions".into(), vec![section("", "These go before the rule for everybody else. With a group, all its members are meant.", vec![
                line("always", "Always allow", "check-circle", of("userPrivacySettingRuleAllowUsers", "userPrivacySettingRuleAllowChatMembers")),
                line("never", "Never allow", "prohibit", of("userPrivacySettingRuleRestrictUsers", "userPrivacySettingRuleRestrictChatMembers")),
            ])])
        }
        ["storage-chats"] => {
            let mut all: Vec<(i64, i64)> = array(&get(id)["by_chat"]).iter().map(|v| (int(&v["chat_id"]), int(&v["size"]))).filter(|v| v.0 != 0 && v.1 > 0).collect();
            all.sort_by_key(|v| -v.1);
            let rows: Vec<Row> = all.iter().map(|(c, n)| Row { icon: format!("face:{c}"), ..action(&format!("clear-chat/{c}"), &who(s, *c), crate::settings::bytes(*n), "", &format!("Delete the downloaded files of {} from this device? They stay in Telegram's cloud.", who(s, *c)), false) }).collect();
            ("Space by chat".into(), vec![section("", if rows.is_empty() { "No files yet." } else { "Tap a chat to free its space." }, rows)])
        }
        ["folder-ideas"] => {
            let rows: Vec<Row> = array(&get(id)["chat_folders"]).iter().enumerate().map(|(i, f)| action(&format!("folder-idea/{i}"), &text(&f["folder"]["name"]["text"]["text"]), text(&f["description"]), "plus", "", false)).collect();
            ("Suggested folders".into(), vec![section("", if rows.is_empty() { "Telegram has no more ideas." } else { "" }, rows)])
        }
        ["folder-links", f] => {
            let mut rows = vec![];
            for l in array(&get(id)["invite_links"]) {
                let url = text(&l["invite_link"]);
                rows.push(link(&format!("copy:{url}"), &url, format!("{} chats", array(&l["chat_ids"]).len()), "copy"));
                rows.push(action(&format!("folder-link/{f}/off/{}", url.rsplit('/').next().unwrap_or_default()), "Turn off this link", "", "prohibit", "Turn off this link?", true));
            }
            ("Share this folder".into(), vec![
                section("", "People who open the link join the groups and channels of this folder. Only chats you may invite to can be shared.", vec![action(&format!("folder-link/{f}/new"), "Make a link", "", "plus", "", false)]),
                section("", "", rows),
            ])
        }
        ["my-channel"] => {
            let mut rows = vec![action("my-channel/0", "None", "", "x", "", false)];
            rows.extend(array(&get(id)["chat_ids"]).iter().map(int).map(|c| Row { icon: format!("face:{c}"), ..action(&format!("my-channel/{c}"), &who(s, c), "", "", "", false) }));
            ("Channel on my profile".into(), vec![section("", "People see it on your profile. It has to be a public channel of yours.", rows)])
        }
        _ => return None,
    })
}

/// Reads a page of several parts again from the start after something changed on it.
pub fn change(id: &str, values: &[String], s: &State, cache: &Cache) -> Option<Do> {
    let none = Value::Null;
    let get = |name: &str| cache.get(name).unwrap_or(&none);
    let v = |i: usize| values.get(i).map(|s| s.trim()).unwrap_or_default();
    let on = v(0) == "1";
    let one = |r: Value| Do::Ask(vec![r]);
    let parts: Vec<&str> = id.split('/').collect();
    let now = crate::demo::now();
    Some(match parts.as_slice() {
        ["chat", c, what] => {
            let chat = number(c);
            let group = super_of(chat);
            match *what {
                "title" if v(0).is_empty() => Do::Nothing,
                "title" => one(json!({"@type": "setChatTitle", "chat_id": chat, "title": v(0)})),
                "about" => one(json!({"@type": "setChatDescription", "chat_id": chat, "description": v(0)})),
                "username" => one(json!({"@type": "setSupergroupUsername", "supergroup_id": group, "username": v(0).trim_start_matches("https://").trim_start_matches("t.me/").trim_start_matches('@')})),
                "approve" => one(json!({"@type": "toggleSupergroupJoinByRequest", "supergroup_id": group, "join_by_request": on, "guard_bot_user_id": 0, "apply_to_invite_links": false})),
                "members-only" => one(json!({"@type": "toggleSupergroupJoinToSendMessages", "supergroup_id": group, "join_to_send_messages": on})),
                "protected" => one(json!({"@type": "toggleChatHasProtectedContent", "chat_id": chat, "has_protected_content": on})),
                "signed" => one(json!({"@type": "toggleSupergroupSignMessages", "supergroup_id": group, "sign_messages": on, "show_message_sender": false})),
                "forum" => one(json!({"@type": "toggleSupergroupIsForum", "supergroup_id": group, "is_forum": on, "has_forum_tabs": false, "has_forum_sidebar": false})),
                "history" => one(json!({"@type": "toggleSupergroupIsAllHistoryAvailable", "supergroup_id": group, "is_all_history_available": on})),
                "hidden" => one(json!({"@type": "toggleSupergroupHasHiddenMembers", "supergroup_id": group, "has_hidden_members": on})),
                "spam" => one(json!({"@type": "toggleSupergroupHasAggressiveAntiSpamEnabled", "supergroup_id": group, "has_aggressive_anti_spam_enabled": on})),
                "timer" => one(json!({"@type": "setChatMessageAutoDeleteTime", "chat_id": chat, "message_auto_delete_time": number(v(0))})),
                "reactions" => {
                    let few: Vec<Value> = ["❤", "👍", "🔥", "🎉", "😁", "👏"].iter().map(|e| json!({"@type": "reactionTypeEmoji", "emoji": e})).collect();
                    let which = match v(0) {
                        "all" => json!({"@type": "chatAvailableReactionsAll", "max_reaction_count": 11}),
                        "few" => json!({"@type": "chatAvailableReactionsSome", "reactions": few, "max_reaction_count": 11}),
                        _ => json!({"@type": "chatAvailableReactionsSome", "reactions": [], "max_reaction_count": 11}),
                    };
                    one(json!({"@type": "setChatAvailableReactions", "chat_id": chat, "available_reactions": which}))
                }
                "people" => {
                    let who: Vec<i64> = values.iter().map(|v| number(v)).filter(|v| *v > 0).collect();
                    match (who.is_empty(), group) {
                        (true, _) => Do::Nothing,
                        (_, 0) => Do::Ask(who.into_iter().map(|u| json!({"@type": "addChatMember", "chat_id": chat, "user_id": u, "forward_limit": 50})).collect()),
                        _ => one(json!({"@type": "addChatMembers", "chat_id": chat, "user_ids": who})),
                    }
                }
                "upgrade" => one(json!({"@type": "upgradeBasicGroupChatToSupergroupChat", "chat_id": chat})),
                "delete" => one(json!({"@type": "deleteChat", "chat_id": chat})),
                _ => Do::Nothing,
            }
        }
        ["perms", c, "slow"] => one(json!({"@type": "setChatSlowModeDelay", "chat_id": number(c), "slow_mode_delay": number(v(0))})),
        ["perms", c, what] => {
            // Without the present ones everything else would be forbidden by accident.
            let mut p = get(&format!("chat/{c}"))["permissions"].clone();
            if !p.is_object() || !PERMS.iter().any(|k| k.0 == *what) {
                return Some(Do::Nothing);
            }
            p[*what] = json!(on);
            one(json!({"@type": "setChatPermissions", "chat_id": number(c), "permissions": p}))
        }
        ["discuss", c, g] => one(json!({"@type": "setChatDiscussionGroup", "chat_id": number(c), "discussion_chat_id": number(g)})),
        ["find-member", c, what] => Do::Go(format!("members/{c}/{what}{}/0", if v(0).is_empty() { String::new() } else { format!(":{}", v(0).replace('/', " ")) })),
        ["member", c, u, rest @ ..] => {
            let (chat, user) = (number(c), number(u));
            let old = &get(&format!("member/{c}/{u}"))["status"];
            let set = |status: Value| one(json!({"@type": "setChatMemberStatus", "chat_id": chat, "member_id": sender(user), "status": status}));
            let all = |on: &dyn Fn(&str) -> bool| Value::Object(PERMS.iter().map(|(k, _)| ((*k).to_owned(), json!(on(k)))).collect());
            match rest {
                ["right", what] => {
                    let mut r = old["rights"].clone();
                    if !r.is_object() {
                        return Some(Do::Nothing);
                    }
                    r[*what] = json!(on);
                    r["can_manage_chat"] = json!(true);
                    set(json!({"@type": "chatMemberStatusAdministrator", "can_be_edited": true, "rights": r}))
                }
                ["perm", what] => {
                    let mut p = old["permissions"].clone();
                    if !p.is_object() {
                        return Some(Do::Nothing);
                    }
                    p[*what] = json!(on);
                    set(json!({"@type": "chatMemberStatusRestricted", "is_member": old["is_member"], "restricted_until_date": old["restricted_until_date"], "permissions": p}))
                }
                ["admin"] => {
                    // Nobody can give a right they do not have.
                    let give = |k: &str| s.may(chat, k) && !matches!(k, "can_promote_members" | "is_anonymous");
                    let mut r = Value::Object(RIGHTS.iter().map(|(k, ..)| ((*k).to_owned(), json!(give(k)))).collect());
                    (r["@type"], r["can_manage_chat"]) = (json!("chatAdministratorRights"), json!(true));
                    set(json!({"@type": "chatMemberStatusAdministrator", "can_be_edited": true, "rights": r}))
                }
                ["member"] => set(json!({"@type": "chatMemberStatusMember", "member_until_date": 0})),
                ["left"] => set(json!({"@type": "chatMemberStatusLeft"})),
                ["banned"] => set(json!({"@type": "chatMemberStatusBanned", "banned_until_date": 0})),
                ["limit"] if v(0).is_empty() => Do::Nothing,
                ["limit"] => {
                    let until = match number(v(0)) { 0 => 0, n => now + n };
                    let mut p = all(&|_| false);
                    p["@type"] = json!("chatPermissions");
                    set(json!({"@type": "chatMemberStatusRestricted", "is_member": true, "restricted_until_date": until, "permissions": p}))
                }
                ["tag"] => one(json!({"@type": "setChatMemberTag", "chat_id": chat, "user_id": user, "tag": v(0)})),
                ["owner"] => one(json!({"@type": "transferChatOwnership", "chat_id": chat, "user_id": user, "password": values.first().map(String::as_str).unwrap_or_default()})),
                _ => Do::Nothing,
            }
        }
        ["invite", c, "new"] => {
            let days = number(v(1));
            one(json!({"@type": "createChatInviteLink", "chat_id": number(c), "name": v(0), "expiration_date": if days > 0 { now + days * 86_400 } else { 0 }, "member_limit": number(v(2)).max(0), "creates_join_request": false}))
        }
        ["invite", c, what, short] => {
            let all = [get(&format!("invites/{c}")), get(&format!("invites/{c}/old"))];
            let Some(url) = all.iter().flat_map(|v| array(&v["invite_links"])).map(|l| text(&l["invite_link"])).find(|u| u.rsplit('/').next() == Some(short)) else { return Some(Do::Nothing) };
            one(match *what {
                "renew" => json!({"@type": "replacePrimaryChatInviteLink", "chat_id": number(c)}),
                "revoke" => json!({"@type": "revokeChatInviteLink", "chat_id": number(c), "invite_link": url}),
                _ => json!({"@type": "deleteRevokedChatInviteLink", "chat_id": number(c), "invite_link": url}),
            })
        }
        ["request", c, "all", yes] => one(json!({"@type": "processChatJoinRequests", "chat_id": number(c), "invite_link": "", "approve": *yes == "1"})),
        ["request", c, u, yes] => one(json!({"@type": "processChatJoinRequest", "chat_id": number(c), "user_id": number(u), "approve": *yes == "1"})),
        ["topic-new", _] if v(0).is_empty() => Do::Nothing,
        ["topic-new", c] => one(json!({"@type": "createForumTopic", "chat_id": number(c), "name": v(0), "is_name_implicit": false, "icon": {"@type": "forumTopicIcon", "color": 0x6FB9F0, "custom_emoji_id": 0}})),
        ["topic", c, t, what] => {
            let mut r = json!({"chat_id": number(c), "forum_topic_id": number(t)});
            r["@type"] = json!(match *what {
                "name" => { (r["name"], r["edit_icon_custom_emoji"]) = (json!(v(0)), json!(false)); "editForumTopic" }
                "pinned" => { r["is_pinned"] = json!(on); "toggleForumTopicIsPinned" }
                "closed" => { r["is_closed"] = json!(on); "toggleForumTopicIsClosed" }
                _ => "deleteForumTopic",
            });
            one(r)
        }
        ["later", c, m, what] => {
            let (chat, message) = (number(c), number(m));
            let all = array(&get(&format!("scheduled/{c}"))["messages"]);
            let at = all.iter().find(|v| int(&v["id"]) == message).map_or(0, |v| int(&v["scheduling_state"]["send_date"]));
            match *what {
                "now" => one(json!({"@type": "editMessageSchedulingState", "chat_id": chat, "message_id": message, "scheduling_state": null})),
                "wait" if number(v(0)) > 0 => one(json!({"@type": "editMessageSchedulingState", "chat_id": chat, "message_id": message, "scheduling_state": {"@type": "messageSchedulingStateSendAtDate", "send_date": at.max(now) + number(v(0)), "repeat_period": 0}})),
                "delete" => one(json!({"@type": "deleteMessages", "chat_id": chat, "message_ids": [message], "revoke": true})),
                _ => Do::Nothing,
            }
        }
        ["notify", c, what] => {
            let mut n = get(&format!("chat/{c}"))["notification_settings"].clone();
            if !n.is_object() {
                return Some(Do::Nothing);
            }
            let same = v(0) == "default";
            match *what {
                "mute" => {
                    n["use_default_mute_for"] = json!(same);
                    n["mute_for"] = json!(number(v(0)).min(FOREVER));
                }
                "sound" => {
                    n["use_default_sound"] = json!(same);
                    n["sound_id"] = json!(if v(0) == "0" { "0" } else { "-1" });
                }
                key @ ("show_preview" | "disable_pinned_message_notifications" | "disable_mention_notifications") => {
                    n[format!("use_default_{key}")] = json!(same);
                    n[key] = json!(on != key.starts_with("disable"));
                }
                _ => return Some(Do::Nothing),
            }
            one(json!({"@type": "setChatNotificationSettings", "chat_id": number(c), "notification_settings": n}))
        }
        ["speaker", c, "as"] => one(json!({"@type": "setChatMessageSender", "chat_id": number(c), "message_sender_id": sender(number(v(0)))})),
        ["someone", u, what] => {
            let user = number(u);
            match *what {
                "name" if v(0).is_empty() => Do::Nothing,
                "name" => {
                    let note = get(&format!("person/{u}"))["note"].clone();
                    one(json!({"@type": "addContact", "user_id": user, "share_phone_number": false, "contact": {"@type": "importedContact",
                        "phone_number": text(&get(&format!("user/{u}"))["phone_number"]), "first_name": v(0), "last_name": v(1), "note": note}}))
                }
                "note" => one(json!({"@type": "setUserNote", "user_id": user, "note": formatted(v(0))})),
                "close" => {
                    let mut all: Vec<i64> = s.users.iter().filter(|(i, k)| k.close && **i != user).map(|(i, _)| *i).collect();
                    if on {
                        all.push(user);
                    }
                    one(json!({"@type": "setCloseFriends", "user_ids": all}))
                }
                "phone" => one(json!({"@type": "sharePhoneNumber", "user_id": user})),
                "block" => one(json!({"@type": "setMessageSenderBlockList", "sender_id": sender(user), "block_list": ask("blockListMain")})),
                "unblock" => one(json!({"@type": "setMessageSenderBlockList", "sender_id": sender(user), "block_list": null})),
                "forget" => one(json!({"@type": "removeContacts", "user_ids": [user]})),
                _ => Do::Nothing,
            }
        }
        ["find-stickers"] if v(0).is_empty() => Do::Nothing,
        ["find-stickers"] => Do::Go(format!("sets/find/{}", v(0).replace('/', " "))),
        ["sticker", "top", n] => {
            let mut all: Vec<String> = array(&get("sets")["sets"]).iter().map(|v| text(&v["id"])).filter(|i| i != n).collect();
            all.insert(0, (*n).to_owned());
            one(json!({"@type": "reorderInstalledStickerSets", "sticker_type": regular(), "sticker_set_ids": all}))
        }
        ["sticker", what, n] => one(json!({"@type": "changeStickerSet", "set_id": n, "is_installed": *what != "off", "is_archived": *what == "away"})),
        ["session", n, what] => one(match *what {
            "calls" => json!({"@type": "toggleSessionCanAcceptCalls", "session_id": n, "can_accept_calls": on}),
            "secret" => json!({"@type": "toggleSessionCanAcceptSecretChats", "session_id": n, "can_accept_secret_chats": on}),
            _ => json!({"@type": "confirmSession", "session_id": n}),
        }),
        ["except", what, which] => {
            let rules = &get(&format!("privacy/{what}"))["rules"];
            let Some(setting) = crate::settings::privacy_setting(what).filter(|_| rules.is_array()) else { return Some(Do::Nothing) };
            let all: Vec<i64> = values.iter().map(|v| number(v)).filter(|v| *v != 0).collect();
            let (people, groups): (Vec<i64>, Vec<i64>) = all.into_iter().partition(|v| *v > 0);
            let word = if *which == "always" { "Allow" } else { "Restrict" };
            let (users, chats) = (format!("userPrivacySettingRule{word}Users"), format!("userPrivacySettingRule{word}ChatMembers"));
            let mut new = vec![];
            if !people.is_empty() {
                new.push(json!({"@type": users, "user_ids": people}));
            }
            if !groups.is_empty() {
                new.push(json!({"@type": chats, "chat_ids": groups}));
            }
            new.extend(array(rules).iter().filter(|r| kind(r) != users && kind(r) != chats).cloned());
            one(json!({"@type": "setUserPrivacySettingRules", "setting": ask(setting), "rules": {"@type": "userPrivacySettingRules", "rules": new}}))
        }
        ["clear-chat", c] => one(json!({"@type": "optimizeStorage", "size": 0, "ttl": 0, "count": 0, "immunity_delay": 0, "file_types": [], "chat_ids": [number(c)], "exclude_chat_ids": [], "return_deleted_file_statistics": false, "chat_limit": 0})),
        ["folder-idea", i] => {
            let f = array(&get("folder-ideas")["chat_folders"]).get(number(i) as usize).map(|f| f["folder"].clone());
            f.map_or(Do::Nothing, |f| one(json!({"@type": "createChatFolder", "folder": f})))
        }
        ["folder-link", f, "new"] => {
            let v = get(&format!("folder/{f}"));
            // Only groups and channels the user may invite people to can be in a link.
            let all: Vec<i64> = ["pinned_chat_ids", "included_chat_ids"].iter().flat_map(|k| array(&v[*k])).map(int).filter(|c| s.may(*c, "can_invite_users") || s.group(*c).is_some_and(|g| !text(&g["usernames"]["editable_username"]).is_empty())).collect();
            if all.is_empty() {
                return Some(Do::Say("This folder has no group or channel you may invite people to.".into()));
            }
            one(json!({"@type": "createChatFolderInviteLink", "chat_folder_id": number(f), "name": "", "chat_ids": all}))
        }
        ["folder-link", f, "off", short] => {
            let all = get(&format!("folder-links/{f}"));
            let url = array(&all["invite_links"]).iter().map(|l| text(&l["invite_link"])).find(|u| u.rsplit('/').next() == Some(short));
            url.map_or(Do::Nothing, |u| one(json!({"@type": "deleteChatFolderInviteLink", "chat_folder_id": number(f), "invite_link": u})))
        }
        ["my-channel", c] => one(json!({"@type": "setPersonalChat", "chat_id": number(c)})),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_right() {
        assert_eq!([0, 86_399, 951_782_400, 1_798_243_200].map(day), [(1970, 1, 1), (1970, 1, 1), (2000, 2, 29), (2026, 12, 26)]);
        assert_eq!(date(1_798_243_200), "26 Dec 2026");
    }

    #[test]
    fn chats_lead_to_their_group() {
        assert_eq!([-1_001_234_567_890, -55, 7].map(super_of), [1_234_567_890, 0, 7]);
    }

    #[test]
    fn permissions_are_never_written_without_the_old_ones() {
        let (s, mut c) = (State::default(), Cache::new());
        assert!(matches!(change("perms/-5/can_send_photos", &["1".into()], &s, &c), Some(Do::Nothing)));
        assert!(matches!(change("notify/5/mute", &["0".into()], &s, &c), Some(Do::Nothing)));
        assert!(matches!(change("member/-5/6/right/can_change_info", &["1".into()], &s, &c), Some(Do::Nothing)));
        c.insert("chat/-5".into(), json!({"permissions": {"can_send_photos": false, "can_send_polls": true}}));
        let Some(Do::Ask(r)) = change("perms/-5/can_send_photos", &["1".into()], &s, &c) else { panic!() };
        assert_eq!((r[0]["permissions"]["can_send_photos"].clone(), r[0]["permissions"]["can_send_polls"].clone()), (json!(true), json!(true)));
        assert!(matches!(change("perms/-5/anything", &["1".into()], &s, &c), Some(Do::Nothing)));
    }

    #[test]
    fn exceptions_keep_the_other_rules() {
        let c = Cache::from([("privacy/phone".into(), json!({"rules": [{"@type": "userPrivacySettingRuleRestrictUsers", "user_ids": [9]}, {"@type": "userPrivacySettingRuleAllowUsers", "user_ids": [1]}, {"@type": "userPrivacySettingRuleAllowContacts"}]}))]);
        let Some(Do::Ask(r)) = change("except/phone/always", &["4".into(), "-7".into()], &State::default(), &c) else { panic!() };
        let kinds: Vec<&str> = array(&r[0]["rules"]["rules"]).iter().map(kind).collect();
        assert_eq!(kinds, ["userPrivacySettingRuleAllowUsers", "userPrivacySettingRuleAllowChatMembers", "userPrivacySettingRuleRestrictUsers", "userPrivacySettingRuleAllowContacts"]);
        assert_eq!(r[0]["rules"]["rules"][0]["user_ids"], json!([4]));
    }
}
