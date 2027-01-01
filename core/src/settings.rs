//! Every settings page, as rows both apps can draw. Server settings are read from and written to the account,
//! so they are the same in all of its Telegram apps; appearance and downloads stay on this device.

use crate::manage;
use crate::model::{CatchRules, ChatKind, Looking, State};
use crate::outgoing::formatted;
use crate::parse::{int, kind, text};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Field {
    pub label: String,
    pub value: String,
    pub secret: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Pick {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum RowKind {
    /// Opens another page.
    Link { page: String },
    Toggle { on: bool },
    Choice { options: Vec<Pick>, selected: String },
    /// Opens a small form; the values go back in the same order.
    Form { fields: Vec<Field>, submit: String },
    /// Runs at once, or after the question in `confirm`.
    Action { confirm: String, danger: bool },
    Chats { selected: Vec<i64> },
    Info,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub detail: String,
    /// A Phosphor icon name, or empty.
    pub icon: String,
    /// 1 to 8 draws the icon white on a coloured tile; 0 leaves it plain.
    pub tint: u8,
    pub kind: RowKind,
}

/// One part of a ring that shows what takes how much.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Slice {
    pub label: String,
    pub value: i64,
    pub shown: String,
}

/// A setting the search found.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct SettingHit {
    pub page: String,
    pub row: String,
    pub title: String,
    /// The way to it, such as "Appearance, Text and bubbles".
    pub path: String,
    pub icon: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Section {
    pub title: String,
    pub note: String,
    /// Drawn as a ring above the rows.
    pub chart: Vec<Slice>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Page {
    pub id: String,
    pub title: String,
    /// Still waiting for the account's values.
    pub loading: bool,
    /// One sentence and a picture (an art name) that say what the page is for.
    pub intro: String,
    pub picture: String,
    pub sections: Vec<Section>,
}

pub type Prefs = BTreeMap<String, String>;
pub type Cache = HashMap<String, Value>;

/// What a changed row leads to.
pub enum Do {
    Ask(Vec<Value>),
    Pref(String, String),
    LogOut,
    TryCall,
    /// Asks whether there is a newer version.
    Look,
    GetUpdate,
    /// What is new in this version, or in the newer one.
    News(bool),
    /// Opens another page.
    Go(String),
    Say(String),
    Nothing,
}

const PRIVACY: [(&str, &str, &str, &str); 13] = [
    ("phone", "Phone number", "userPrivacySettingShowPhoneNumber", "phone"),
    ("find", "Finding me by number", "userPrivacySettingAllowFindingByPhoneNumber", "magnifying-glass"),
    ("status", "Last seen and online", "userPrivacySettingShowStatus", "clock-bold"),
    ("photo", "Profile photos", "userPrivacySettingShowProfilePhoto", "user-circle"),
    ("bio", "Bio", "userPrivacySettingShowBio", "info"),
    ("birthday", "Birthday", "userPrivacySettingShowBirthdate", "gift"),
    ("forwards", "Forwarded messages", "userPrivacySettingShowLinkInForwardedMessages", "arrow-bend-up-right"),
    ("calls", "Calls", "userPrivacySettingAllowCalls", "phone"),
    ("p2p", "Direct calls", "userPrivacySettingAllowPeerToPeerCalls", "link"),
    ("invites", "Invites to groups", "userPrivacySettingAllowChatInvites", "users-three"),
    ("voice", "Voice messages", "userPrivacySettingAllowPrivateVoiceAndVideoNoteMessages", "microphone"),
    ("music", "Music on my profile", "userPrivacySettingShowProfileAudio", "music-notes"),
    ("gifts", "Gifts on my profile", "userPrivacySettingAutosaveGifts", "gift"),
];

pub(crate) fn privacy_setting(id: &str) -> Option<&'static str> {
    PRIVACY.iter().find(|p| p.0 == id).map(|p| p.2)
}

fn option(name: &str) -> (String, Value) {
    (format!("option/{name}"), json!({"@type": "getOption", "name": name}))
}
const SCOPES: [(&str, &str, &str); 3] = [
    ("private", "Private chats", "notificationSettingsScopePrivateChats"),
    ("groups", "Groups", "notificationSettingsScopeGroupChats"),
    ("channels", "Channels", "notificationSettingsScopeChannelChats"),
];
/// Telegram's own seven, by number.
const ACCENTS: [(&str, &str); 7] = [("0", "Red"), ("1", "Orange"), ("2", "Purple"), ("3", "Green"), ("4", "Turquoise"), ("5", "Blue"), ("6", "Pink")];
/// What one tap on the heart next to a message gives.
const HEARTS: [(&str, &str); 6] = [("❤", "❤️ Heart"), ("👍", "👍 Thumbs up"), ("🔥", "🔥 Fire"), ("😁", "😁 Grin"), ("🎉", "🎉 Party"), ("🙏", "🙏 Thanks")];
const NIGHTS: [(&str, &str); 4] = [("18-6", "6 PM to 6 AM"), ("19-7", "7 PM to 7 AM"), ("21-7", "9 PM to 7 AM"), ("22-8", "10 PM to 8 AM")];
const CREDITS: [(&str, &str, &str); 7] = [
    ("telegram-mcp", "By Iddhi Sulakshana. The rules for AI assistants come from it", "https://github.com/iddhi-sulakshana/telegram-mcp"),
    ("TDLib", "Telegram's own library that talks to its servers", "https://github.com/tdlib/td"),
    ("GPUI", "By Zed Industries. It draws the desktop app", "https://gpui.rs"),
    ("GPUI Component", "By Longbridge. Text fields and scroll bars on the desktop", "https://github.com/longbridge/gpui-component"),
    ("NTgCalls", "Voice and video calls", "https://github.com/pytgcalls/ntgcalls"),
    ("Phosphor Icons", "Every small icon and the pictures behind the chats", "https://phosphoricons.com"),
    ("The makers of the fonts", "Onest, Inter, Nunito, Lora and Atkinson Hyperlegible", "https://fonts.google.com"),
];
pub(crate) const FOREVER: i64 = 2_000_000_000;

pub fn default(name: &str) -> &'static str {
    match name {
        "theme" => "lagoon",
        "mode" => "system",
        "text" => "100",
        "corners" => "20",
        "wallpaper" => "theme",
        "font" => "onest",
        "icon" => "neon",
        "lock-after" => "60",
        "bubbles" | "big-emoji" | "share" => "1",
        "clock" => "12",
        "night-hours" => "19-7",
        "speed" => "1",
        "get-photos-people" | "get-photos-groups" | "get-photos-channels" | "get-mobile" => "1",
        "get-size" => "20",
        "get-always" | "get-never" => "",
        "translate" => "en",
        "heart" => "❤",
        "double-click" => "reply",
        // People, groups and bots ask for attention; channels and muted chats only if the user wants that.
        "catch-up" | "catch-people" | "catch-groups" | "catch-bots" => "1",
        "catch-always" | "catch-never" => "",
        // On a phone the Enter key makes a new line, as in every other app there.
        "enter" if cfg!(target_os = "android") => "0",
        "enter" | "motion" | "autoplay" | "glass" | "markdown" | "background" | "previews" | "stickers" | "spam-tags" | "art" | "effects" | "updates" | "stay" => "1",
        _ => "0",
    }
}

pub fn pref(p: &Prefs, name: &str) -> String {
    p.get(name).cloned().unwrap_or_else(|| default(name).into())
}

pub fn chat_ids(list: &str) -> Vec<i64> {
    list.split(',').filter_map(|n| n.trim().parse().ok()).collect()
}

/// Which rules a chat follows.
pub fn scope_of(kind: ChatKind) -> &'static str {
    match kind {
        ChatKind::Group => "groups",
        ChatKind::Channel => "channels",
        _ => "people",
    }
}

/// Whether media of one kind may download by itself here. A single chat's own choice goes first.
pub fn downloads(p: &Prefs, chat: ChatKind, id: i64, what: &str, size: i64, mobile: bool) -> bool {
    let listed = |name: &str| chat_ids(&pref(p, name)).contains(&id);
    if listed("get-never") || (mobile && pref(p, "get-mobile") != "1") {
        return false;
    }
    let small = size <= pref(p, "get-size").parse::<i64>().unwrap_or(20) * 1_000_000;
    small && (listed("get-always") || pref(p, &format!("get-{what}-{}", scope_of(chat))) == "1")
}

pub fn catch_rules(p: &Prefs) -> CatchRules {
    let on = |name: &str| pref(p, name) == "1";
    CatchRules {
        people: on("catch-people"),
        groups: on("catch-groups"),
        channels: on("catch-channels"),
        bots: on("catch-bots"),
        muted: on("catch-muted"),
        always: chat_ids(&pref(p, "catch-always")),
        never: chat_ids(&pref(p, "catch-never")),
    }
}

/// Whether the app is dark now. `system` is what the device says, `hour` its local hour.
pub fn dark(p: &Prefs, system: bool, hour: u32) -> bool {
    match pref(p, "mode").as_str() {
        "light" => false,
        "dark" => true,
        "hours" => {
            let hours = pref(p, "night-hours");
            let (from, to) = hours.split_once('-').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))).unwrap_or((19, 7));
            if from > to { hour >= from || hour < to } else { (from..to).contains(&hour) }
        }
        _ => system,
    }
}

pub(crate) fn ask(kind: &str) -> Value {
    json!({"@type": kind})
}

/// The account values a page shows, each under the name it is kept by.
pub fn needs(page: &str) -> Vec<(String, Value)> {
    let one = |name: &str, request: Value| (name.to_owned(), request);
    match page {
        "profile" => vec![one("me", ask("getMe")), one("full", json!({"@type": "getUserFullInfo", "user_id": 0}))],
        p if p.starts_with("except/") => {
            let id = &p["except/".len()..];
            vec![one(&format!("privacy/{id}"), json!({"@type": "getUserPrivacySettingRules", "setting": ask(privacy_setting(id).unwrap_or(PRIVACY[0].2))}))]
        }
        "visible" | "excepts" => PRIVACY
            .iter()
            .map(|(id, _, setting, _)| one(&format!("privacy/{id}"), json!({"@type": "getUserPrivacySettingRules", "setting": ask(setting)})))
            .chain([one("read-date", ask("getReadDatePrivacySettings"))])
            .collect(),
        "privacy" => vec![one("password", ask("getPasswordState"))],
        "privacy-more" => vec![
            one("ttl", ask("getAccountTtl")),
            one("auto-delete", ask("getDefaultMessageAutoDeleteTime")),
            one("archive", ask("getArchiveChatListSettings")),
            option("disable_top_chats"),
            option("can_ignore_sensitive_content_restrictions"),
            option("ignore_sensitive_content_restrictions"),
        ],
        "password" => vec![one("password", ask("getPasswordState"))],
        "blocked" => vec![one(
            "blocked",
            json!({"@type": "getBlockedMessageSenders", "block_list": ask("blockListMain"), "offset": 0, "limit": 100}),
        )],
        "devices" => vec![one("sessions", ask("getActiveSessions"))],
        "websites" => vec![one("websites", ask("getConnectedWebsites"))],
        "notifications-more" => needs("notifications").into_iter().chain([option("disable_contact_registered_notifications")]).collect(),
        "notifications" => SCOPES
            .iter()
            .map(|(id, _, scope)| {
                one(&format!("scope/{id}"), json!({"@type": "getScopeNotificationSettings", "scope": ask(scope)}))
            })
            .collect(),
        "data" => vec![
            one("storage", ask("getStorageStatisticsFast")),
            one(SLOW, json!({"@type": "getStorageStatistics", "chat_limit": 0})),
            option("storage_max_files_size"),
            option("storage_max_time_from_last_access"),
        ],
        "network" => vec![one("network", json!({"@type": "getNetworkStatistics", "only_current": false}))],
        "proxy" => vec![one("proxies", ask("getProxies"))],
        "premium" => vec![one("me", ask("getMe")), one("full", json!({"@type": "getUserFullInfo", "user_id": 0})), one("new-chats", ask("getNewChatPrivacySettings"))],
        "stickers" => vec![one("sets", json!({"@type": "getInstalledStickerSets", "sticker_type": ask("stickerTypeRegular")}))],
        p => match p.strip_prefix("folder/") {
            Some(id) => vec![one(p, json!({"@type": "getChatFolder", "chat_folder_id": id.parse::<i32>().unwrap_or(0)}))],
            None => manage::needs(p),
        },
    }
}

/// Counting every file can take a while, so the page does not wait for it.
const SLOW: &str = "storage-kinds";

fn tinted(tint: u8, r: Row) -> Row {
    Row { tint, ..r }
}

pub(crate) fn row(id: &str, title: &str, detail: impl Into<String>, icon: &str, kind: RowKind) -> Row {
    Row { id: id.into(), title: title.into(), detail: detail.into(), icon: icon.into(), tint: 0, kind }
}

pub(crate) fn link(page: &str, title: &str, detail: impl Into<String>, icon: &str) -> Row {
    row(page, title, detail, icon, RowKind::Link { page: page.into() })
}

pub(crate) fn toggle(id: &str, title: &str, detail: &str, on: bool) -> Row {
    row(id, title, detail, "", RowKind::Toggle { on })
}

pub(crate) fn choice(id: &str, title: &str, icon: &str, options: &[(&str, &str)], selected: String) -> Row {
    let detail = options.iter().find(|(v, _)| *v == selected).map_or("", |(_, l)| l).to_owned();
    let options = options.iter().map(|(v, l)| Pick { value: (*v).into(), label: (*l).into() }).collect();
    row(id, title, detail, icon, RowKind::Choice { options, selected })
}

pub(crate) fn form(id: &str, title: &str, detail: impl Into<String>, icon: &str, submit: &str, fields: &[(&str, &str, bool)]) -> Row {
    let fields = fields.iter().map(|(l, v, s)| Field { label: (*l).into(), value: (*v).into(), secret: *s }).collect();
    row(id, title, detail, icon, RowKind::Form { fields, submit: submit.into() })
}

pub(crate) fn action(id: &str, title: &str, detail: impl Into<String>, icon: &str, confirm: &str, danger: bool) -> Row {
    row(id, title, detail, icon, RowKind::Action { confirm: confirm.into(), danger })
}

pub(crate) fn section(title: &str, note: &str, rows: Vec<Row>) -> Section {
    Section { title: title.into(), note: note.into(), chart: vec![], rows }
}

pub fn bytes(n: i64) -> String {
    let n = n.max(0) as f64;
    for (unit, size) in [("GB", 1e9), ("MB", 1e6), ("KB", 1e3)] {
        if n >= size {
            return format!("{:.1} {unit}", n / size);
        }
    }
    format!("{n} B")
}

/// Everybody, contacts or nobody, whichever the rules say for people without an exception.
fn audience(rules: &Value) -> &'static str {
    for r in rules["rules"].as_array().into_iter().flatten() {
        match kind(r) {
            "userPrivacySettingRuleAllowAll" => return "all",
            "userPrivacySettingRuleAllowContacts" => return "contacts",
            "userPrivacySettingRuleRestrictAll" => return "none",
            _ => {}
        }
    }
    "none"
}

fn exceptions(rules: &Value) -> usize {
    rules["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| r["user_ids"].as_array().map_or(0, Vec::len) + r["chat_ids"].as_array().map_or(0, Vec::len))
        .sum()
}

pub(crate) fn array(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn birthday(v: &Value) -> String {
    let (d, m, y) = (int(&v["day"]), int(&v["month"]), int(&v["year"]));
    match (d, y) {
        (0, _) => String::new(),
        (_, 0) => format!("{d:02}-{m:02}"),
        _ => format!("{d:02}-{m:02}-{y}"),
    }
}

const FOLDER_FLAGS: [(&str, &str); 8] = [
    ("include_contacts", "Contacts"),
    ("include_non_contacts", "People who are not contacts"),
    ("include_groups", "Groups"),
    ("include_channels", "Channels"),
    ("include_bots", "Bots"),
    ("exclude_muted", "Leave out muted chats"),
    ("exclude_read", "Leave out read chats"),
    ("exclude_archived", "Leave out archived chats"),
];

pub fn page(id: &str, s: &State, cache: &Cache, prefs: &Prefs) -> Page {
    let none = Value::Null;
    let get = |name: &str| cache.get(name).unwrap_or(&none);
    let p = |name: &str| pref(prefs, name);
    let on = |name: &str| pref(prefs, name) == "1";
    let phone = cfg!(target_os = "android");
    let loading = needs(id).iter().any(|(name, _)| name != SLOW && !cache.contains_key(name));
    let (title, sections) = match id {
        "profile" => {
            let (me, full) = (get("me"), get("full"));
            let (first, last) = (text(&me["first_name"]), text(&me["last_name"]));
            let user = text(&me["usernames"]["editable_username"]);
            let phone = text(&me["phone_number"]);
            let bio = text(&full["bio"]["text"]);
            let born = birthday(&full["birthdate"]);
            ("My profile", vec![
                section("", "", vec![
                    form("name", "Name", format!("{first} {last}").trim(), "user-circle", "Save", &[("First name", &first, false), ("Last name", &last, false)]),
                    form("username", "Username", if user.is_empty() { "None".into() } else { format!("@{user}") }, "at", "Save", &[("Username", &user, false)]),
                    row("", "Phone number", if phone.is_empty() { phone } else { format!("+{phone}") }, "phone", RowKind::Info),
                ]),
                section("", "People can see these depending on your privacy settings.", vec![
                    form("bio", "Bio", if bio.is_empty() { "Add a few words about you" } else { &bio }, "info", "Save", &[("Bio", &bio, false)]),
                    form("birthday", "Birthday", if born.is_empty() { "Not set" } else { &born }, "gift", "Save", &[("Day-month-year, for example 21-05-1998", &born, false)]),
                    link("my-channel", "Channel on my profile", match int(&full["personal_chat_id"]) { 0 => "None".into(), c => s.chats.get(&c).map(|c| c.title.clone()).unwrap_or_default() }, "screencast"),
                ]),
            ])
        }
        "look" => ("Appearance", vec![
            section("", "", vec![
                choice("pref/mode", "Light or dark", "moon", &[("system", "Automatic"), ("light", "Light"), ("dark", "Dark"), ("hours", "Evening")], p("mode")),
            ].into_iter().chain((p("mode") == "hours").then(|| choice("pref/night-hours", "Dark from", "clock-bold", &NIGHTS, p("night-hours")))).collect()),
            section("Text", "", vec![
                choice("pref/font", "Font", "text-aa", &FONTS, p("font")),
                choice("pref/text", "Text size", "text-aa", &SIZES, p("text")),
            ]),
            section("Background", "", vec![
                link("wallpaper", "Chat background", "Every theme has its own. You can pick another", "image"),
                link("wallpaper/home", "Home screen background", "Behind your chats and calls", "device-mobile"),
            ]),
            section("", "", vec![link("look-more", "More", "Chat style, clock, animations, app icon", "sliders-horizontal")]),
        ]),
        "look-more" => ("More looks", vec![
            section("", "", vec![
                choice("pref/bubbles", "Chat style", "article", &[("1", "Bubbles"), ("0", "Plain list")], p("bubbles")),
                choice("pref/corners", "Bubble corners", "chat-circle", &[("6", "Sharp"), ("14", "Soft"), ("20", "Round")], p("corners")),
                choice("pref/clock", "Time", "clock-bold", &[("12", "2:30 PM"), ("24", "14:30")], p("clock")),
                toggle("pref/big-emoji", "Large emoji", "When a message is nothing but emoji", on("big-emoji")),
                toggle("pref/art", "Telegram's own emoji", "Off uses the emoji of this device", on("art")),
                toggle("pref/share", "Quick share", "A forward button next to posts in channels", on("share")),
                choice("pref/icon", "App icon", "squares-four", &[("neon", "Neon"), ("light", "Daylight"), ("sunset", "Sunset"), ("mono", "Mono")], p("icon")),
            ]),
            section("", "Turning these off helps on older devices and saves battery.", vec![
                toggle("pref/motion", "Animations", "", on("motion")),
                toggle("pref/effects", "Reactions over the whole screen", "When somebody holds one down", on("effects")),
                toggle("pref/glass", "Glass bars", "Bars let the chat shine through", on("glass")),
                toggle("pref/autoplay", "Play GIFs and stickers by themselves", "", on("autoplay")),
            ]),
        ]),
        "chats" => ("Chats", vec![
            section("Sort your chats", "", vec![
                link("folders", "Folders", "Tabs above your chats, on every device", "folder"),
                link("tags", "Tags", "Your own words, such as Work or Family", "tag"),
                link("catch-up", "Catch-up card", "What is new, in one place", "envelope-simple-open"),
                link("starred", "Starred messages", "What you marked to find again", "star"),
            ]),
            section("Writing", "", [
                toggle("pref/enter", "Enter sends the message", "", on("enter")),
                toggle("pref/markdown", "Style as I type", "**bold**, __italic__ and `code`", on("markdown")),
                toggle("pref/stickers", "Suggest stickers for emoji", "", on("stickers")),
            ].into_iter()
                // On a phone two taps always react, and a swipe replies.
                .chain((!phone).then(|| choice("pref/double-click", "Double click a message", "arrow-bend-up-left", &[("reply", "Reply"), ("react", "React")], p("double-click"))))
                .chain((phone || p("double-click") == "react").then(|| choice("pref/heart", "Quick reaction", "heart", &HEARTS, p("heart"))))
                .chain([link("quick", "Quick replies", "Short texts you send often", "lightning")])
                .collect()),
            section("", "", vec![
                link("stickers", "Stickers and reactions", "", "sticker"),
                choice("pref/translate", "Translate messages to", "translate", &[("en", "English"), ("si", "Sinhala"), ("ta", "Tamil"), ("hi", "Hindi"), ("es", "Spanish"), ("fr", "French"), ("de", "German"), ("ar", "Arabic"), ("ja", "Japanese")], p("translate")),
            ]),
        ]),
        "premium" if s.premium() => {
            let (me, full, new) = (get("me"), get("full"), get("new-chats"));
            ("Telegram Premium", vec![
                section("How others see you", "", vec![
                    link("status:", "Emoji next to my name", "Pick one of Telegram's or your own", "smiley"),
                    choice("accent", "Colour of my name", "palette", &ACCENTS, s.accents.get(&(int(&me["accent_color_id"]) as i32)).map_or(int(&me["accent_color_id"]), |a| i64::from(*a)).to_string()),
                ]),
                section("Quiet", "", vec![
                    toggle("ads", "Hide sponsored messages", "In channels", full["has_sponsored_messages_enabled"] != true),
                    toggle("new-chats", "Only people I know can write first", "Contacts, and others with Premium", new["allow_new_chats_from_unknown_users"] == false),
                    link("visible", "Who may send voice messages", "", "microphone"),
                ]),
                section("Works everywhere in the app", "Telegram also gives your account longer texts and larger files. Buying or changing Premium is only possible in Telegram's own app.", vec![
                    row("", "Custom emoji", "In the emoji panel, for texts and reactions", "smiley", RowKind::Info),
                    row("", "Several reactions to one message", "", "heart", RowKind::Info),
                    row("", "Voice messages as text", "In the menu of a voice message", "article", RowKind::Info),
                    row("", "Reactions as labels", "In Saved messages", "tag", RowKind::Info),
                ]),
            ])
        }
        "premium" => ("Telegram Premium", vec![section("", "This account does not have it. You still see everything people with Premium send: custom emoji, large stickers and effects. TeleLink never sells anything; Premium is only sold in Telegram's own app.", vec![])]),
        "tags" => ("Tags", vec![]),
        "starred" => {
            let rows: Vec<_> = s.stars.iter().map(|x| {
                let chat = s.chats.get(&x.chat).map(|c| s.title(c)).unwrap_or_default();
                link(&format!("at:{}/{}", x.chat, x.message), &x.text, if x.who == chat || chat.is_empty() { x.who.clone() } else { format!("{} in {chat}", x.who) }, "star")
            }).filter(|r| !r.title.is_empty()).collect();
            ("Starred messages", vec![section("", if rows.is_empty() { "Open the menu of a message and choose Star. Nobody else sees it." } else { "Only on this device. Nobody else sees them." }, rows)])
        }
        "quick" => ("Quick replies", vec![
            section("", "They are in the attachment menu of every chat.", vec![form("quick/new", "New quick reply", "", "plus", "Save", &[("What it says", "", false)])]),
            section("", "", quick(prefs).iter().enumerate().map(|(i, t)| action(&format!("quick/{i}"), t, "Tap to remove", "lightning", "Remove this quick reply?", true)).collect()),
        ]),
        "catch-up" => {
            let rules = catch_rules(prefs);
            let chats = |id: &str, title: &str, icon: &str, all: Vec<i64>| {
                // Chats of the user's other accounts stay in the list, but are not counted here.
                let n = all.iter().filter(|c| s.chats.contains_key(c)).count();
                let detail = match n { 0 => "None".into(), 1 => "1 chat".into(), n => format!("{n} chats") };
                row(id, title, detail, icon, RowKind::Chats { selected: all })
            };
            let mut all = vec![section("", "The card above your chats that says how much is new.", vec![
                toggle("pref/catch-up", "Show the catch-up message", "", on("catch-up")),
            ])];
            if on("catch-up") {
                all.push(section("Unread messages from", "", vec![
                    toggle("pref/catch-people", "People", "", rules.people),
                    toggle("pref/catch-groups", "Groups", "", rules.groups),
                    toggle("pref/catch-channels", "Channels", "", rules.channels),
                    toggle("pref/catch-bots", "Bots", "", rules.bots),
                    toggle("pref/catch-muted", "Muted chats", "", rules.muted),
                ]));
                all.push(section("Single chats", "These go before the choices above. A chat in both lists is left out.", vec![
                    chats("catch/never", "Always leave out", "prohibit", rules.never),
                    chats("catch/always", "Always include", "check-circle", rules.always),
                ]));
            }
            ("Catch-up message", all)
        }
        "wallpaper" => ("Chat wallpaper", vec![]),
        "wallpaper/home" => ("Home screen wallpaper", vec![]),
        w if w.starts_with("wallpaper/") => ("Wallpaper for this chat", vec![]),
        "privacy" => {
            let password = get("password")["has_password"] == true;
            let mut mine = vec![toggle("app-lock", "App lock", "Ask for this device's fingerprint, face or PIN", on("app-lock"))];
            if on("app-lock") {
                mine.push(choice("pref/lock-after", "Lock when I'm away for", "timer", &[("0", "No time at all"), ("60", "1 minute"), ("300", "5 minutes"), ("3600", "1 hour")], p("lock-after")));
            }
            mine.push(toggle("pref/no-capture", "Hide from screenshots", "Other apps can't record or photograph the screen", on("no-capture")));
            mine.push(toggle("pref/private-keys", "Private keyboard", "Asks the keyboard not to learn from what you type", on("private-keys")));
            ("Privacy", vec![
                section("On this device", if on("app-lock") { "" } else { "Off. TeleLink never asks for a password unless you turn this on." }, mine),
                section("Your account", "", vec![
                    link("visible", "Who can see and reach me", "Last seen, photo, number, calls", "eye"),
                    link("password", "Two-step password", if password { "On" } else { "Off" }, "key"),
                    link("devices", "Devices", "Where you are logged in", "devices"),
                    link("blocked", "Blocked people", "", "prohibit"),
                ]),
                section("", "", vec![link("privacy-more", "More", "Self-deleting messages, strangers, websites", "sliders-horizontal")]),
            ])
        }
        "visible" => {
            let who = PRIVACY.iter().map(|(id, title, _, icon)| {
                let rules = get(&format!("privacy/{id}"));
                let all = [("all", "Everybody"), ("contacts", "Contacts"), ("none", "Nobody")];
                // Telegram has no "nobody" for finding someone by number.
                let mut r = choice(&format!("privacy/{id}"), title, icon, if *id == "find" { &all[..2] } else { &all }, audience(rules).into());
                let n = exceptions(rules);
                r.detail = if n > 0 { format!("{n} exceptions") } else { String::new() };
                r
            });
            ("Who can see me", vec![
                section("", "", who.collect()),
                section("", "", vec![link("excepts", "Exceptions", "Always or never allow single people and groups", "user-focus")]),
                section("", "When this is off, you can't see other people's read times either.", vec![
                    toggle("read-date", "Show when I read messages", "", get("read-date")["show_read_date"] == true),
                ]),
            ])
        }
        "excepts" => ("Exceptions", vec![section("", "Choose what the exceptions are for.", PRIVACY.iter().map(|(id, title, _, icon)| {
            link(&format!("except/{id}"), title, match exceptions(get(&format!("privacy/{id}"))) { 0 => "None".to_owned(), 1 => "1 exception".into(), n => format!("{n} exceptions") }, icon)
        }).collect())]),
        "privacy-more" => ("More privacy", vec![
            section("Messages", "", vec![
                choice("auto-delete", "Delete messages in new chats", "timer", &[("0", "Never"), ("86400", "After 1 day"), ("604800", "After 1 week"), ("2678400", "After 1 month")], int(&get("auto-delete")["time"]).to_string()),
            ]),
            section("Strangers", "The SPAM tag is a guess made on this device. It goes away when you save the person, and you can take it off by holding the chat.", vec![
                toggle("pref/spam-tags", "Mark likely spam", "", on("spam-tags")),
                toggle("archive", "Archive and mute new chats from strangers", "", get("archive")["archive_and_mute_new_chats_from_unknown_users"] == true),
            ]),
            section("Search and content", "", [
                Some(toggle("option/!disable_top_chats", "Suggest people I write to often", "", get("option/disable_top_chats")["value"] != true)),
                (get("option/can_ignore_sensitive_content_restrictions")["value"] == true).then(|| toggle("option/ignore_sensitive_content_restrictions", "Show 18+ content", "In public channels", get("option/ignore_sensitive_content_restrictions")["value"] == true)),
            ].into_iter().flatten().collect()),
            section("Account", "", vec![
                link("websites", "Logged-in websites", "", "globe"),
                choice("ttl", "Delete my account if I'm away for", "hourglass", &[("30", "1 month"), ("90", "3 months"), ("180", "6 months"), ("365", "1 year"), ("548", "18 months"), ("730", "2 years")], int(&get("ttl")["days"]).to_string()),
                action("clear-contacts", "Delete synced contacts", "", "address-book", "Delete the contacts this account has uploaded to Telegram?", true),
                action("clear-calls", "Delete the call history", "", "phone", "Delete your list of calls? The people you called keep theirs.", true),
                action("clear-drafts", "Delete all drafts", "", "note-pencil", "Delete every unsent draft?", true),
                link("open:https://my.telegram.org/auth?to=delete", "Delete my Telegram account", "On Telegram's own page", "warning-circle-bold"),
            ]),
        ]),
        "password" => {
            let v = get("password");
            let has = v["has_password"] == true;
            let rows = if has {
                vec![
                    form("password/change", "Change password", format!("Hint: {}", text(&v["password_hint"])), "key", "Change", &[("Current password", "", true), ("New password", "", true), ("Hint", "", false)]),
                    form("password/off", "Turn off", "", "lock-open", "Turn off", &[("Current password", "", true)]),
                ]
            } else {
                vec![form("password/on", "Set a password", "", "key", "Turn on", &[("Password", "", true), ("Hint", "", false), ("Recovery email", "", false)])]
            };
            ("Two-step password", vec![section("", "This is a Telegram password, not the one of this device. You are asked for it when you log in on a new device, after the code.", rows)])
        }
        "blocked" => {
            let rows: Vec<_> = array(&get("blocked")["senders"]).iter().map(|v| {
                let (id, name) = match int(&v["user_id"]) {
                    0 => (int(&v["chat_id"]), s.chats.get(&int(&v["chat_id"])).map(|c| c.title.clone())),
                    u => (u, s.users.get(&u).map(|u| u.name.clone())),
                };
                let name = name.unwrap_or_else(|| "Someone".into());
                action(&format!("unblock/{}/{id}", if v["user_id"].is_null() { "chat" } else { "user" }), &name, "Unblock", "user-circle", &format!("Unblock {name}?"), false)
            }).collect();
            ("Blocked people", vec![section("", if rows.is_empty() { "You haven't blocked anyone." } else { "" }, rows)])
        }
        "devices" => {
            let all = array(&get("sessions")["sessions"]);
            let line = |v: &Value| format!("{} {}, {}", text(&v["application_name"]), text(&v["application_version"]), text(&v["location"]));
            let mine = all.iter().filter(|v| v["is_current"] == true)
                .map(|v| row("", &text(&v["device_model"]), line(v), "device-mobile", RowKind::Info)).collect();
            let rest: Vec<_> = all.iter().filter(|v| v["is_current"] != true).map(|v| {
                let name = text(&v["device_model"]);
                let detail = if v["is_unconfirmed"] == true { format!("New. Was this you? {}", line(v)) } else { line(v) };
                link(&format!("session/{}", text(&v["id"])), &name, detail, "devices")
            }).collect();
            let mut out = vec![section("This device", "", mine)];
            if !rest.is_empty() {
                out.push(section("Other devices", "Tap a device to see more or to log it out.", rest));
                out.push(section("", "", vec![action("end-others", "Log out all other devices", "", "sign-out", "Log out every device except this one?", true)]));
            }
            out.push(section("", "", vec![choice("session-ttl", "Log out devices not used for", "hourglass", &[("7", "1 week"), ("30", "1 month"), ("90", "3 months"), ("180", "6 months"), ("365", "1 year")], int(&get("sessions")["inactive_session_ttl_days"]).to_string())]));
            ("Devices", out)
        }
        "websites" => {
            let rows: Vec<_> = array(&get("websites")["websites"]).iter().map(|v| {
                let name = text(&v["domain_name"]);
                action(&format!("end-website/{}", text(&v["id"])), &name, text(&v["location"]), "globe", &format!("Log out of {name}?"), true)
            }).collect();
            ("Logged-in websites", vec![section("", if rows.is_empty() { "You haven't logged in to any website with Telegram." } else { "" }, rows)])
        }
        "notifications" => {
            let scopes = SCOPES.iter().map(|(id, title, _)| toggle(&format!("scope/{id}/on"), title, "", int(&get(&format!("scope/{id}"))["mute_for"]) == 0)).collect();
            ("Notifications", vec![
                section("Tell me about new messages in", "To quiet one chat, hold it and choose Mute.", scopes),
                section("This device", HERE, vec![
                    if cfg!(target_os = "android") {
                        toggle("pref/background", "Stay connected in the background", "", on("background"))
                    } else {
                        toggle("pref/stay", "Keep running when closed", "Messages and calls keep coming", on("stay"))
                    },
                    toggle("pref/previews", "Show the text of messages", "Off shows only that there is one", on("previews")),
                    choice("pref/quiet", "Quiet hours", "moon", &[("0", "Off"), ("22-7", "10 PM to 7 AM"), ("23-8", "11 PM to 8 AM"), ("0-9", "Midnight to 9 AM"), ("9-17", "9 AM to 5 PM")], p("quiet")),
                ]),
                section("", "", vec![
                    link("exceptions", "Chats with their own settings", "", "chat-circle"),
                    link("notifications-more", "More", "Sounds, mentions, pinned messages", "sliders-horizontal"),
                    action("try-call", "Try an incoming call", "Rings in 5 seconds", "phone", "Ring this device in 5 seconds? Nobody else is called.", false),
                ]),
            ])
        }
        "notifications-more" => {
            let mut out: Vec<_> = SCOPES.iter().map(|(id, title, _)| {
                let v = get(&format!("scope/{id}"));
                section(title, "", vec![
                    toggle(&format!("scope/{id}/sound"), "Sound", "", text(&v["sound_id"]) != "0"),
                    toggle(&format!("scope/{id}/show_preview"), "Show the message text", "", v["show_preview"] == true),
                    toggle(&format!("scope/{id}/mentions"), "Mentions", "Even when the chat is muted", v["disable_mention_notifications"] != true),
                    toggle(&format!("scope/{id}/pins"), "Pinned messages", "", v["disable_pinned_message_notifications"] != true),
                ])
            }).collect();
            let hearts = get("hearts");
            if hearts.is_object() {
                let from = |key: &str| match kind(&hearts[key]) { "reactionNotificationSourceAll" => "all", "reactionNotificationSourceContacts" => "contacts", _ => "none" }.to_owned();
                let all = [("all", "Everybody"), ("contacts", "Contacts"), ("none", "Nobody")];
                out.push(section("Reactions and votes", "", vec![
                    choice("hearts/message_reaction_source", "Reactions to my messages", "heart", &all, from("message_reaction_source")),
                    choice("hearts/poll_vote_source", "Votes in my polls", "check-circle", &all, from("poll_vote_source")),
                ]));
            }
            out.push(section("", "", vec![toggle("option/!disable_contact_registered_notifications", "A contact joined Telegram", "", get("option/disable_contact_registered_notifications")["value"] != true)]));
            out.push(section("", "", vec![action("reset-notifications", "Reset all notifications", "", "arrow-counter-clockwise", "Undo every custom notification setting?", true)]));
            ("More notifications", out)
        }
        "data" => {
            let v = get("storage");
            let kinds = file_kinds(get(SLOW));
            let known: i64 = kinds.iter().map(|k| k.1).sum();
            let mut chart: Vec<_> = kinds;
            if chart.is_empty() {
                chart.push(("Media and files", int(&v["files_size"])));
            }
            chart.push(("Messages", int(&v["database_size"])));
            let mut space = section("", "Cleared files stay in Telegram's cloud. You can open them again any time.", vec![
                action("clear-cache", "Free up space", bytes(known.max(int(&v["files_size"]))), "trash", "Delete the downloaded files from this device? They stay in Telegram's cloud.", false),
            ]);
            space.chart = chart.into_iter().filter(|k| k.1 > 0).map(|(label, value)| Slice { label: label.into(), value, shown: bytes(value) }).collect();
            let kept = |kind: &str| ["photos", "videos", "files"].iter().filter(|w| p(&format!("get-{w}-{kind}")) == "1").count();
            let what = match SCOPE_NAMES.iter().map(|(k, ..)| kept(k)).sum::<usize>() { 0 => "Off", 9 => "On for everything", _ => "On for some" };
            ("Data and storage", vec![
                space,
                section("Tidy up by itself", "Files are only deleted from this device, never from Telegram.", vec![
                    choice("option/storage_max_time_from_last_access", "Keep files I don't open for", "hourglass", &[("259200", "3 days"), ("604800", "1 week"), ("2592000", "1 month"), ("2000000000", "Ever")], near(int(&get("option/storage_max_time_from_last_access")["value"]), &[259_200, 604_800, 2_592_000, 2_000_000_000], 2_000_000_000)),
                    choice("option/storage_max_files_size", "Use at most", "hard-drives", &[("5000000000", "5 GB"), ("20000000000", "20 GB"), ("50000000000", "50 GB"), ("9000000000000", "Everything")], near(int(&get("option/storage_max_files_size")["value"]), &[5_000_000_000, 20_000_000_000, 50_000_000_000, 9_000_000_000_000], 9_000_000_000_000)),
                ]),
                section("", "", vec![
                    link("storage-chats", "Space by chat", "Free the space of single chats", "chat-circle"),
                    link("downloads", "Automatic downloads", what, "download-simple"),
                    link("network", "Network", "Data used, proxy", "wifi-high"),
                ]),
            ])
        }
        "downloads" => {
            let mut out: Vec<_> = SCOPE_NAMES.iter().map(|(id, title, _)| section(title, "", [("photos", "Photos", "image"), ("videos", "Videos and GIFs", "video-camera"), ("files", "Files and music", "file")].iter().map(|(what, name, icon)| {
                let id = format!("get-{what}-{id}");
                Row { icon: (*icon).into(), ..toggle(&format!("pref/{id}"), name, "", on(&id)) }
            }).collect())).collect();
            let chats = |id: &str, title: &str, icon: &str| {
                let all = chat_ids(&p(id));
                // Chats of the user's other accounts stay in the list, but are not counted here.
                let n = all.iter().filter(|c| s.chats.contains_key(c)).count();
                row(&format!("chats/{id}"), title, match n { 0 => "None".into(), 1 => "1 chat".into(), n => format!("{n} chats") }, icon, RowKind::Chats { selected: all })
            };
            out.push(section("Single chats", "These go before the choices above. You can also set this inside a chat, on its profile.", vec![
                chats("get-always", "Always download in", "check-circle"),
                chats("get-never", "Never download in", "prohibit"),
            ]));
            out.push(section("Limits", "Everything else waits until you tap it. Voice messages and stickers always arrive.", vec![
                toggle("pref/get-mobile", "Also on mobile data", "", on("get-mobile")),
                choice("pref/get-size", "Largest file", "hard-drives", &[("5", "5 MB"), ("20", "20 MB"), ("100", "100 MB")], p("get-size")),
            ]));
            ("Automatic downloads", out)
        }
        "network" => {
            let (mut down, mut up) = (0, 0);
            for e in array(&get("network")["entries"]) {
                down += int(&e["received_bytes"]);
                up += int(&e["sent_bytes"]);
            }
            let mut used = section("Data used", "", vec![action("reset-network", "Start counting again", "", "arrow-counter-clockwise", "Start counting from zero?", false)]);
            used.chart = [("Received", down), ("Sent", up)].into_iter().filter(|k| k.1 > 0).map(|(label, value)| Slice { label: label.into(), value, shown: bytes(value) }).collect();
            ("Network", vec![used, section("", "", vec![link("proxy", "Proxy", "For networks that block Telegram", "shield-check")])])
        }
        "proxy" => {
            let all = array(&get("proxies")["proxies"]);
            let used = all.iter().find(|v| v["is_enabled"] == true).map_or("0".into(), |v| int(&v["id"]).to_string());
            let mut options = vec![("0".to_owned(), "No proxy".to_owned())];
            options.extend(all.iter().map(|v| (int(&v["id"]).to_string(), format!("{}:{}", text(&v["proxy"]["server"]), int(&v["proxy"]["port"])))));
            let options: Vec<_> = options.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            let mut out = vec![
                section("", "A proxy helps when a network blocks or slows Telegram.", vec![choice("proxy/use", "Use", "shield-check", &options, used)]),
                section("Add", "", vec![
                    form("proxy/mtproto", "MTProto proxy", "", "plus", "Add", &[("Server", "", false), ("Port", "443", false), ("Secret", "", true)]),
                    form("proxy/socks5", "SOCKS5 proxy", "", "plus", "Add", &[("Server", "", false), ("Port", "1080", false), ("User name", "", false), ("Password", "", true)]),
                ]),
            ];
            if !all.is_empty() {
                out.push(section("Remove", "", all.iter().map(|v| {
                    let name = text(&v["proxy"]["server"]);
                    action(&format!("proxy/remove/{}", int(&v["id"])), &name, "", "trash", &format!("Remove {name}?"), true)
                }).collect()));
            }
            ("Proxy", out)
        }
        "stickers" => {
            let sets: Vec<_> = array(&get("sets")["sets"]).iter().map(|v| {
                let name = text(&v["title"]);
                link(&format!("set/{}", text(&v["id"])), &name, format!("{} stickers", int(&v["size"])), "sticker")
            }).collect();
            ("Stickers and reactions", vec![
                section("", "", vec![choice("reaction", "Double tap to react with", "heart", &REACTIONS, text(&get("reaction")["emoji"]))]),
                section("Find more", "", vec![
                    form("find-stickers", "Search all stickers", "", "magnifying-glass", "Search", &[("What they show", "", false)]),
                    link("sets/new", "New stickers", "What others like now", "fire-fill"),
                    link("sets/old", "Put away", "Sets you don't use now", "archive"),
                ]),
                section("My stickers", if sets.is_empty() { "No sticker sets yet." } else { "The same sets as in your other Telegram apps." }, sets),
                section("", "", vec![action("clear-stickers", "Clear recent stickers", "", "clock-bold", "Forget which stickers you used last?", false)]),
            ])
        }
        "folders" => {
            let rows: Vec<_> = s.folders.iter().map(|f| link(&format!("folder/{}", f.id), &f.name, "", "folder")).collect();
            ("Chat folders", vec![
                section("", if rows.is_empty() { "Folders put chats in their own tab, on every device." } else { "" }, rows),
                section("", "", vec![form("folder/new", "New folder", "", "plus", "Create", &[("Name", "", false)]), link("folder-ideas", "Suggested folders", "", "sparkle")]),
            ])
        }
        // The engine knows the number and fills it in.
        "api" => return api_page(0),
        "about" => ("About TeleLink", vec![
            section("", "TeleLink is a free, open source and independent app that uses the Telegram API. It is not made by Telegram.", vec![
                row("version", "Version", env!("CARGO_PKG_VERSION").to_owned(), "info", RowKind::Info),
                link(&format!("open:{MAKER}"), "Made by Ruchira Edirisinghe", "ruchiraedirisinghe.is-a.dev", "user-circle"),
            ]),
            section("Your rights", "", vec![
                link(&format!("open:{}", crate::paper("PRIVACY".into())), "Privacy policy", "What TeleLink keeps, and where", "shield-check"),
                link(&format!("open:{}", crate::paper("TERMS".into())), "Terms of use", "", "file"),
            ]),
            section("Thanks to", "TeleLink stands on the work of these people. Every other library is in the open source licences.", CREDITS.iter().map(|(name, what, at)| link(&format!("open:{at}"), name, *what, "heart")).collect()),
            section("Open source", "", vec![
                link(&format!("open:{REPO}"), "Source code", "Free for everyone under the GPL", "code"),
                link(&format!("open:{REPO}/blob/main/NOTICE"), "Making your own version?", "You may. It has to credit TeleLink and its maker", "heart"),
                link(&format!("open:{REPO}/blob/main/THIRD-PARTY-NOTICES.txt"), "Open source licences", "The work TeleLink is built on", "article"),
            ]),
        ]),
        "updates" => ("Updates", {
            let new = crate::updates::known(prefs);
            let said = match (s.looking, &new) {
                (Looking::Now, _) => "Looking",
                (Looking::Failed, _) => "That did not work. Is this device online?",
                (_, Some(_)) => "There is a newer version",
                _ if p("update-looked") == "0" => "",
                _ => "You have the newest version",
            };
            let mut all = vec![section("", "", vec![
                row("version", "Your version", crate::updates::MINE, "info", RowKind::Info),
                action("news/mine", "What is new in this version", "", "sparkle", "", false),
                action("look-for-update", "Search for updates", said, "magnifying-glass", "", false),
            ])];
            if let Some(u) = new {
                use crate::updates::UpdateStep;
                let (title, detail) = match crate::updates::step() {
                    UpdateStep::Idle if u.digest.is_empty() => (format!("Download TeleLink {}", u.version), "Opens in your browser".to_owned()),
                    UpdateStep::Idle => (format!("Download TeleLink {}", u.version), format!("{} MB", u.size.div_ceil(1_000_000))),
                    UpdateStep::Loading { percent } => (format!("Loading TeleLink {}", u.version), format!("{percent} percent")),
                    // A Mac and Linux packages are not installed by TeleLink itself, it only opens them.
                    UpdateStep::Ready if [".dmg", ".deb", ".rpm", ".gz"].iter().any(|e| u.file.ends_with(e)) => (format!("Install TeleLink {}", u.version), "Opens it, and you put it in place".to_owned()),
                    UpdateStep::Ready => (format!("Install TeleLink {}", u.version), "TeleLink closes for a moment".to_owned()),
                    UpdateStep::Failed { why } => ("Try the download again".to_owned(), why),
                };
                all.insert(0, section("New", "Your chats and settings stay as they are.", vec![
                    tinted(1, action("get-update", &title, detail, "download-simple", "", false)),
                    action("news/next", "What is new", u.notes.iter().find(|n| !n.title).map(|n| n.short.clone()).unwrap_or_default(), "article", "", false),
                ]));
            }
            all.push(section("", "Once a day TeleLink asks GitHub for the newest version. Nothing about you or your chats is sent.", vec![toggle("pref/updates", "Tell me about new versions", "", on("updates"))]));
            all
        }),
        "carry" => ("Settings file", {
            let mut all = vec![section("", "The file has how TeleLink looks and behaves, and your quick replies. It has no chats, contacts, keys or passwords. To get it to your phone or computer, send it to yourself in Saved messages. App lock, and what only a phone or only a computer has, stay as they are.", vec![
                action("settings-save", "Save my settings to a file", "", "download-simple", "", false),
                action("settings-load", "Use the settings from a file", "", "file", "", false),
            ]),
            section("With the AI assistants", "The same file with your Claude key, your own server and its key, and the rules, names and guides of the assistants. That part is locked with a password you make up now. Without it nobody can read it, and TeleLink can't bring it back.", vec![
                form("settings-save-ai", "Save the AI assistants too", "Locked with a password", "robot", "Save", &[("Password for this file", "", true), ("The same once more", "", true)]),
            ])];
            if !prefs.get(crate::engine::carry::WAITING).is_none_or(String::is_empty) {
                all.insert(0, section("One more step", "The file you used has AI assistants in it.", vec![
                    form("settings-open-ai", "Take over the AI assistants", "With the password of the file", "robot", "Take over", &[("Password of the file", "", true)]),
                    action("settings-drop-ai", "Leave them out", "", "x", "", false),
                ]));
            }
            all
        }),
        "help" => ("Help and about", vec![
            section("", "To report a message, hold it and choose Report. To report a person, group or channel, open its profile.", vec![
                link("open:https://telegram.org/faq", "Questions about Telegram", "", "question"),
                link(&format!("open:{REPO}/issues"), "Tell us about a problem", "", "chat-circle"),
                link(&format!("open:{REPO}/blob/main/SECURITY.md"), "Report a security problem", "In private", "shield-check"),
            ]),
            section("", "", vec![
                link("about", "About TeleLink", "Version, privacy policy, terms of use", "info"),
                link("api", "Your Telegram API", "The details TeleLink logs in with", "key"),
                link("open:https://telegram.org/privacy", "Telegram's privacy policy", "", "file"),
                link("open:https://telegram.org/tos", "Telegram's terms of service", "", "file"),
            ]),
        ]),
        f if f.starts_with("folder/") => {
            let v = get(f);
            let name = text(&v["name"]["text"]["text"]);
            let ids = |k: &str| array(&v[k]).iter().map(int).collect::<Vec<_>>();
            let count = ids("included_chat_ids").len() + ids("pinned_chat_ids").len();
            let mut chosen = ids("pinned_chat_ids");
            chosen.extend(ids("included_chat_ids"));
            let flag = |(k, label): &(&str, &str)| toggle(&format!("{f}/{k}"), label, "", v[*k] == true);
            ("Folder", vec![
                section("", "", vec![
                    form(&format!("{f}/name"), "Name", name.as_str(), "folder", "Save", &[("Name", &name, false)]),
                    row(&format!("{f}/chats"), "Chosen chats", count.to_string(), "chat-circle", RowKind::Chats { selected: chosen }),
                ]),
                section("Include", "", FOLDER_FLAGS[..5].iter().map(flag).collect()),
                section("Leave out", "", FOLDER_FLAGS[5..].iter().map(flag).collect()),
                section("", "", [
                    (s.folders.first().is_some_and(|x| format!("folder/{}", x.id) != f)).then(|| action(&format!("{f}/up"), "Move it further to the front", "", "arrow-up", "", false)),
                    Some(link(&format!("folder-links/{}", &f["folder/".len()..]), "Share this folder", "A link that opens it for others", "link")),
                ].into_iter().flatten().collect()),
                section("", "The chats themselves stay.", vec![action(&format!("{f}/delete"), "Delete folder", "", "trash", "Delete this folder?", true)]),
            ])
        }
        other if manage::page(other, s, cache).is_some() => {
            let (title, sections) = manage::page(other, s, cache).unwrap_or_default();
            return Page { id: id.into(), title, loading, intro: String::new(), picture: String::new(), sections };
        }
        _ => ("Settings", vec![
            section("", "", vec![
                tinted(1, link("look", "Appearance", "Themes, fonts, backgrounds", "palette")),
                tinted(2, link("chats", "Chats", "Folders, tags, writing", "chat-circle")),
                tinted(3, link("notifications", "Notifications", "What you hear about", "bell")),
                tinted(4, link("privacy", "Privacy", "App lock, who sees what", "lock")),
                tinted(5, link("data", "Data and storage", "Space, automatic downloads", "hard-drives")),
            ]),
            section("", "", s.premium().then(|| tinted(7, link("premium", "Telegram Premium", "Emoji status, name colour, no ads", "star"))).into_iter().chain([
                tinted(1, link("updates", "Updates", crate::updates::known(prefs).map_or(format!("Version {}", crate::updates::MINE), |u| format!("Version {} is here", u.version)), "download-simple")),
                tinted(5, link("carry", "Settings file", "The same settings on your other devices", "file")),
                tinted(6, link("help", "Help and about", "", "question")),
                tinted(8, action("log-out", "Log out", "", "sign-out", "Log out of this device? Your chats stay in Telegram's cloud. Secret chats are lost.", true)),
            ]).collect()),
        ]),
    };
    let (intro, picture) = intro(id);
    Page { id: id.into(), title: title.into(), loading, intro: intro.into(), picture: picture.into(), sections }
}

/// What a page is for, in one sentence, and the picture above it.
fn intro(id: &str) -> (&'static str, &'static str) {
    match id {
        "chats" => ("Keep the chats that matter within reach.", "art_empty"),
        "notifications" => ("Choose what may interrupt you.", "art_bell"),
        "privacy" => ("Your chats are encrypted on this device. Everything here is up to you.", "art_private"),
        "visible" => ("Choose for each thing who may see it.", "art_private"),
        "password" => ("A second password for your Telegram account keeps others out, even with your phone number.", "art_code"),
        "downloads" => ("Choose what is ready before you open a chat.", "art_media"),
        "catch-up" => ("A card above your chats says how much is new.", "art_fast"),
        "devices" => ("Everywhere your account is open. Log out what you don't know.", "art_ready"),
        "updates" => ("New versions bring new features and fix problems.", "art_ready"),
        "network" => ("What TeleLink sent and received on this device.", "art_fast"),
        "help" => ("Something is not clear, or does not work? Start here.", "art_welcome"),
        _ => ("", ""),
    }
}

/// How much of each kind is stored, the largest first.
fn file_kinds(v: &Value) -> Vec<(&'static str, i64)> {
    let mut sums = BTreeMap::new();
    for k in array(&v["by_chat"]).iter().flat_map(|c| array(&c["by_file_type"])) {
        let name = match kind(&k["file_type"]) {
            "fileTypePhoto" | "fileTypeThumbnail" | "fileTypeProfilePhoto" | "fileTypeSecretThumbnail" | "fileTypeWallpaper" => "Photos",
            "fileTypeVideo" | "fileTypeVideoNote" | "fileTypeAnimation" | "fileTypeVideoStory" | "fileTypePhotoStory" => "Videos",
            "fileTypeVoiceNote" | "fileTypeAudio" => "Voice and music",
            "fileTypeSticker" => "Stickers",
            _ => "Files",
        };
        *sums.entry(name).or_insert(0) += int(&k["size"]);
    }
    let mut all: Vec<_> = sums.into_iter().filter(|k| k.1 > 0).collect();
    all.sort_by_key(|k| std::cmp::Reverse(k.1));
    all
}

/// What the first switch under "This device" does. On a computer: how TeleLink ends when closing its window does not.
const HERE: &str = if cfg!(target_os = "android") {
    "Stay connected keeps messages and calls coming in without Google services."
} else if cfg!(windows) {
    "To quit TeleLink, right-click its icon next to the clock."
} else if cfg!(target_os = "macos") {
    "To quit TeleLink, press Cmd+Q."
} else {
    "To quit TeleLink, press Ctrl+Q."
};

/// Words people look for that are not in the titles.
const ALSO: [(&str, &str); 25] = [
    ("updates", "update version new upgrade check download"),
    ("pref/mode", "night theme black white"), ("pref/font", "typeface letters"), ("pref/text", "bigger smaller zoom letters"),
    ("look", "theme themes color colour colours"), ("wallpaper", "wallpaper picture photo doodle"), ("pref/motion", "battery power slow effects transitions"),
    ("pref/glass", "blur transparent liquid"), ("pref/autoplay", "battery power video"), ("app-lock", "password passcode fingerprint face pin security biometric hello"),
    ("password", "two factor 2fa verification cloud password security"), ("devices", "sessions computers log out"), ("blocked", "block unblock"),
    ("visible", "last seen online phone number profile photo hide forward invite"), ("clear-cache", "cache delete storage space clean"),
    ("downloads", "auto download media photos videos files wifi mobile data"), ("proxy", "vpn mtproto socks blocked"), ("notifications", "mute sound alerts ring"), ("pref/stay", "background quit exit tray taskbar window minimise"),
    ("log-out", "sign out leave"), ("api", "api id hash developer"), ("about", "version licence open source terms"), ("pref/translate", "language"), ("folders", "tabs sort"),
    ("pref/double-click", "quick reaction heart answer mouse"),
];

/// Every setting that can be reached from the first page, with the way to it.
pub fn search(words: &str, s: &State, prefs: &Prefs) -> Vec<SettingHit> {
    let words: Vec<String> = words.to_lowercase().split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return vec![];
    }
    let empty = Cache::new();
    let mut found: Vec<(usize, SettingHit)> = Vec::new();
    // Folders and proxies of the account are its own, not settings, so their pages stay out.
    let mut todo = vec![("root".to_owned(), String::new(), String::new())];
    let mut at = 0;
    while at < todo.len() {
        let (id, way, picture) = todo[at].clone();
        at += 1;
        for part in page(&id, s, &empty, prefs).sections {
            for r in part.rows.into_iter().filter(|r| !r.id.is_empty() && !r.id.starts_with("folder/")) {
                let icon = if r.icon.is_empty() { picture.clone() } else { r.icon.clone() };
                if let RowKind::Link { page: to } = &r.kind
                    && !to.starts_with("open:")
                    && !todo.iter().any(|t| t.0 == *to)
                {
                    todo.push((to.clone(), if way.is_empty() { r.title.clone() } else { format!("{way}, {}", r.title) }, icon.clone()));
                }
                let title = r.title.to_lowercase();
                let about = format!("{} {} {}", part.title, r.detail, ALSO.iter().find(|a| a.0 == r.id).map_or("", |a| a.1)).to_lowercase();
                let score = |w: &String| {
                    if title.starts_with(w.as_str()) { Some(0) } else if title.split(' ').any(|t| t.starts_with(w.as_str())) { Some(1) }
                    else if about.split([' ', ',']).any(|t| t.starts_with(w.as_str())) { Some(2) } else { None }
                };
                let Some(score) = words.iter().map(score).sum::<Option<usize>>() else { continue };
                // The same name can be there for several kinds of chat.
                let place = if part.title.is_empty() { way.clone() } else if way.is_empty() { part.title.clone() } else { format!("{way}, {}", part.title) };
                found.push((score, SettingHit { page: id.clone(), row: r.id, title: r.title, path: place, icon }));
            }
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).take(30).collect()
}

/// The hash is never shown again: whoever sees the screen could use it.
pub fn api_page(id: i32) -> Page {
    let shown = if id > 0 { id.to_string() } else { "Not added yet. The login screen asks for it.".into() };
    let sections = vec![
        section("", "TeleLink logs in with an app of your own, made at my.telegram.org. The details are kept encrypted on this device and go to Telegram only.", vec![
            row("api-id", "Your API ID", shown, "key", RowKind::Info),
            link("open:https://my.telegram.org/apps", "Open my.telegram.org", "See your app and its details", "globe"),
        ]),
        section("", "To use other details, log out first. You can change them before you log in again.", vec![]),
    ];
    Page { id: "api".into(), title: "Your Telegram API".into(), loading: false, intro: String::new(), picture: String::new(), sections }
}

const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const MAKER: &str = "https://ruchiraedirisinghe.is-a.dev/";

const SCOPE_NAMES: [(&str, &str, &str); 3] = [("people", "Private chats", "user"), ("groups", "Groups", "users-three"), ("channels", "Channels", "screencast")];
/// The apps carry the files of all of these but the last one.
const FONTS: [(&str, &str); 6] = [("onest", "Onest"), ("inter", "Inter"), ("nunito", "Nunito"), ("lora", "Lora"), ("atkinson", "Easy to read"), ("system", "System")];
const SIZES: [(&str, &str); 5] = [("85", "Small"), ("100", "Normal"), ("115", "Large"), ("130", "Larger"), ("150", "Largest")];
const REACTIONS: [(&str, &str); 6] = [("❤", "❤"), ("👍", "👍"), ("🔥", "🔥"), ("🎉", "🎉"), ("😁", "😁"), ("😢", "😢")];

/// The settings that make sense on every device, each with the values it can have. App lock and what else protects a
/// device are left out: a file must not turn them off.
pub fn carried() -> BTreeMap<String, Vec<String>> {
    const PAGES: [&str; 7] = ["look", "look-more", "chats", "notifications", "catch-up", "downloads", "updates"];
    const OWN: [&str; 5] = ["enter", "background", "stay", "icon", "double-click"];
    // Some settings only show while another one is on.
    let all = Prefs::from([("mode".into(), "hours".into()), ("catch-up".into(), "1".into()), ("double-click".into(), "react".into())]);
    PAGES.iter().flat_map(|p| page(p, &State::default(), &Cache::new(), &all).sections).flat_map(|s| s.rows).filter_map(|r| {
        let name = r.id.strip_prefix("pref/").filter(|n| !OWN.contains(n))?;
        let values = match r.kind {
            RowKind::Toggle { .. } => vec!["0".into(), "1".into()],
            RowKind::Choice { options, .. } => options.into_iter().map(|o| o.value).collect(),
            _ => return None,
        };
        Some((name.to_owned(), values))
    }).collect()
}

pub fn quick(p: &Prefs) -> Vec<String> {
    serde_json::from_str(&pref(p, "quick")).unwrap_or_default()
}

/// The choice closest to a value somebody else may have set.
fn near(now: i64, all: &[i64], none: i64) -> String {
    let now = if now <= 0 { none } else { now };
    all.iter().min_by_key(|v| (**v - now).abs()).copied().unwrap_or(none).to_string()
}

pub fn change(id: &str, values: &[String], state: &State, cache: &Cache, prefs: &Prefs) -> Do {
    if let Some(what) = id.strip_prefix("quick/") {
        let mut all = quick(prefs);
        match (what.parse::<usize>(), values.first().map(|v| v.trim()).filter(|v| !v.is_empty())) {
            (Ok(i), _) if i < all.len() => drop(all.remove(i)),
            (Err(_), Some(text)) => all.push(text.to_owned()),
            _ => return Do::Nothing,
        }
        return Do::Pref("quick".into(), serde_json::to_string(&all).unwrap_or_default());
    }
    if let Some(what) = manage::change(id, values, state, cache) {
        return what;
    }
    let none = Value::Null;
    let get = |name: &str| cache.get(name).unwrap_or(&none);
    let v = |i: usize| values.get(i).map(|s| s.trim()).unwrap_or_default();
    // Passwords are taken exactly as typed.
    let raw = |i: usize| values.get(i).map(String::as_str).unwrap_or_default();
    let on = v(0) == "1";
    let one = |r: Value| Do::Ask(vec![r]);
    let parts: Vec<&str> = id.split('/').collect();
    match parts.as_slice() {
        ["pref", name] => Do::Pref((*name).into(), v(0).into()),
        ["app-lock"] => Do::Pref("app-lock".into(), v(0).into()),
        ["chats", name @ ("get-always" | "get-never")] => Do::Pref((*name).into(), values.join(",")),
        ["catch", name] => Do::Pref(format!("catch-{name}"), values.join(",")),
        ["log-out"] => Do::LogOut,
        ["try-call"] => Do::TryCall,
        ["name"] => one(json!({"@type": "setName", "first_name": v(0), "last_name": v(1)})),
        ["username"] => one(json!({"@type": "setUsername", "username": v(0).trim_start_matches('@')})),
        ["bio"] => one(json!({"@type": "setBio", "bio": v(0)})),
        ["birthday"] => {
            let n: Vec<i32> = v(0).split(['-', '/', '.']).filter_map(|p| p.trim().parse().ok()).collect();
            let date = match n[..] {
                [d, m] => json!({"@type": "birthdate", "day": d, "month": m, "year": 0}),
                [d, m, y] => json!({"@type": "birthdate", "day": d, "month": m, "year": y}),
                _ => Value::Null,
            };
            one(json!({"@type": "setBirthdate", "birthdate": date}))
        }
        ["privacy", name] => {
            let Some((_, _, setting, _)) = PRIVACY.iter().find(|p| p.0 == *name) else { return Do::Nothing };
            let base = match v(0) {
                "all" => "userPrivacySettingRuleAllowAll",
                "contacts" => "userPrivacySettingRuleAllowContacts",
                _ => "userPrivacySettingRuleRestrictAll",
            };
            // The first matching rule wins, so people with an exception stay in front.
            let mut rules: Vec<Value> = array(&get(id)["rules"]).iter().filter(|r| {
                r["user_ids"].is_array() || r["chat_ids"].is_array()
            }).cloned().collect();
            rules.push(ask(base));
            one(json!({"@type": "setUserPrivacySettingRules", "setting": ask(setting), "rules": {"@type": "userPrivacySettingRules", "rules": rules}}))
        }
        ["accent"] => one(json!({"@type": "setAccentColor", "accent_color_id": v(0).parse::<i32>().unwrap_or(0), "background_custom_emoji_id": "0"})),
        ["ads"] => one(json!({"@type": "toggleHasSponsoredMessagesEnabled", "has_sponsored_messages_enabled": !on})),
        ["new-chats"] => {
            let mut s = get("new-chats").clone();
            s["@type"] = json!("newChatPrivacySettings");
            s["allow_new_chats_from_unknown_users"] = json!(!on);
            one(json!({"@type": "setNewChatPrivacySettings", "settings": s}))
        }
        ["read-date"] => one(json!({"@type": "setReadDatePrivacySettings", "settings": {"@type": "readDatePrivacySettings", "show_read_date": on}})),
        ["archive"] => {
            let mut s = get("archive").clone();
            s["@type"] = json!("archiveChatListSettings");
            s["archive_and_mute_new_chats_from_unknown_users"] = json!(on);
            one(json!({"@type": "setArchiveChatListSettings", "settings": s}))
        }
        ["ttl"] => one(json!({"@type": "setAccountTtl", "ttl": {"@type": "accountTtl", "days": v(0).parse::<i32>().unwrap_or(365)}})),
        ["auto-delete"] => one(json!({"@type": "setDefaultMessageAutoDeleteTime", "message_auto_delete_time": {"@type": "messageAutoDeleteTime", "time": v(0).parse::<i32>().unwrap_or(0)}})),
        ["option", name] => {
            let (name, turn) = name.strip_prefix('!').map_or((*name, false), |n| (n, true));
            let value = if name.starts_with("storage") { json!({"@type": "optionValueInteger", "value": v(0)}) } else { json!({"@type": "optionValueBoolean", "value": on != turn}) };
            let mut all = vec![json!({"@type": "setOption", "name": name, "value": value})];
            if name.starts_with("storage") {
                all.push(json!({"@type": "setOption", "name": "use_storage_optimizer", "value": {"@type": "optionValueBoolean", "value": true}}));
            }
            Do::Ask(all)
        }
        ["hearts", key @ ("message_reaction_source" | "poll_vote_source")] => {
            let mut s = get("hearts").clone();
            if !s.is_object() {
                return Do::Nothing;
            }
            s[*key] = ask(match v(0) { "all" => "reactionNotificationSourceAll", "contacts" => "reactionNotificationSourceContacts", _ => "reactionNotificationSourceNone" });
            one(json!({"@type": "setReactionNotificationSettings", "notification_settings": s}))
        }
        ["look-for-update"] => Do::Look,
        ["get-update"] => Do::GetUpdate,
        ["news", which] => Do::News(*which == "mine"),
        ["clear-calls"] => one(json!({"@type": "deleteAllCallMessages", "revoke": false})),
        ["clear-stickers"] => one(json!({"@type": "clearRecentStickers", "is_attached": false})),
        ["clear-contacts"] => one(ask("clearImportedContacts")),
        ["clear-drafts"] => one(json!({"@type": "clearAllDraftMessages", "exclude_secret_chats": false})),
        ["password", "on"] => one(json!({"@type": "setPassword", "old_password": "", "new_password": raw(0), "new_hint": v(1), "set_recovery_email_address": !v(2).is_empty(), "new_recovery_email_address": v(2)})),
        ["password", "change"] => one(json!({"@type": "setPassword", "old_password": raw(0), "new_password": raw(1), "new_hint": v(2), "set_recovery_email_address": false, "new_recovery_email_address": ""})),
        ["password", "off"] => one(json!({"@type": "setPassword", "old_password": raw(0), "new_password": "", "new_hint": "", "set_recovery_email_address": false, "new_recovery_email_address": ""})),
        ["unblock", who, n] => {
            let sender = if *who == "user" {
                json!({"@type": "messageSenderUser", "user_id": n.parse::<i64>().unwrap_or(0)})
            } else {
                json!({"@type": "messageSenderChat", "chat_id": n.parse::<i64>().unwrap_or(0)})
            };
            one(json!({"@type": "setMessageSenderBlockList", "sender_id": sender, "block_list": null}))
        }
        ["end-session", n] => one(json!({"@type": "terminateSession", "session_id": n})),
        ["end-others"] => one(ask("terminateAllOtherSessions")),
        ["session-ttl"] => one(json!({"@type": "setInactiveSessionTtl", "inactive_session_ttl_days": v(0).parse::<i32>().unwrap_or(180)})),
        ["end-website", n] => one(json!({"@type": "disconnectWebsite", "website_id": n})),
        ["scope", name, what] => {
            let Some((_, _, scope)) = SCOPES.iter().find(|s| s.0 == *name) else { return Do::Nothing };
            let mut s = get(&format!("scope/{name}")).clone();
            if !s.is_object() {
                return Do::Nothing;
            }
            match *what {
                "on" => s["mute_for"] = json!(if on { 0 } else { FOREVER }),
                "sound" => s["sound_id"] = json!(if on { "-1" } else { "0" }),
                "pins" => s["disable_pinned_message_notifications"] = json!(!on),
                "mentions" => s["disable_mention_notifications"] = json!(!on),
                key => s[key] = json!(on),
            }
            one(json!({"@type": "setScopeNotificationSettings", "scope": ask(scope), "notification_settings": s}))
        }
        ["reset-notifications"] => one(ask("resetAllNotificationSettings")),
        ["clear-cache"] => one(json!({"@type": "optimizeStorage", "size": 0, "ttl": 0, "count": 0, "immunity_delay": 0, "file_types": [], "chat_ids": [], "exclude_chat_ids": [], "return_deleted_file_statistics": false, "chat_limit": 0})),
        ["reset-network"] => one(ask("resetNetworkStatistics")),
        ["proxy", "use"] => match v(0).parse::<i32>().unwrap_or(0) {
            0 => one(ask("disableProxy")),
            n => one(json!({"@type": "enableProxy", "proxy_id": n})),
        },
        ["proxy", "remove", n] => one(json!({"@type": "removeProxy", "proxy_id": n.parse::<i32>().unwrap_or(0)})),
        ["proxy", what] => {
            let how = if *what == "mtproto" {
                json!({"@type": "proxyTypeMtproto", "secret": raw(2)})
            } else {
                json!({"@type": "proxyTypeSocks5", "username": raw(2), "password": raw(3)})
            };
            one(json!({"@type": "addProxy", "enable": true, "comment": "", "proxy": {"@type": "proxy", "server": v(0), "port": v(1).parse::<i32>().unwrap_or(0), "type": how}}))
        }
        ["reaction"] => one(json!({"@type": "setDefaultReactionType", "reaction_type": {"@type": "reactionTypeEmoji", "emoji": v(0)}})),
        ["folder", "new"] => one(json!({"@type": "createChatFolder", "folder": {
            "@type": "chatFolder", "name": folder_name(v(0)), "color_id": -1, "include_contacts": true, "include_non_contacts": true
        }})),
        ["folder", n, what] => {
            let id: i32 = n.parse().unwrap_or(0);
            if *what == "delete" {
                return one(json!({"@type": "deleteChatFolder", "chat_folder_id": id, "leave_chat_ids": []}));
            }
            if *what == "up" {
                let mut all: Vec<i32> = state.folders.iter().map(|f| f.id).collect();
                let Some(at) = all.iter().position(|f| *f == id).filter(|at| *at > 0) else { return Do::Nothing };
                all.swap(at, at - 1);
                return one(json!({"@type": "reorderChatFolders", "chat_folder_ids": all, "main_chat_list_position": 0}));
            }
            let mut f = get(&format!("folder/{n}")).clone();
            if !f.is_object() {
                return Do::Nothing;
            }
            match *what {
                "name" => f["name"] = folder_name(v(0)),
                "chats" => {
                    let chosen: Vec<i64> = values.iter().filter_map(|v| v.parse().ok()).collect();
                    let pinned: Vec<i64> = array(&f["pinned_chat_ids"]).iter().map(int).filter(|i| chosen.contains(i)).collect();
                    f["included_chat_ids"] = json!(chosen.into_iter().filter(|i| !pinned.contains(i)).collect::<Vec<_>>());
                    f["pinned_chat_ids"] = json!(pinned);
                }
                key => f[key] = json!(on),
            }
            one(json!({"@type": "editChatFolder", "chat_folder_id": id, "folder": f}))
        }
        _ => Do::Nothing,
    }
}

fn folder_name(name: &str) -> Value {
    json!({"@type": "chatFolderName", "text": formatted(name), "animate_custom_emoji": false})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(d: Do) -> Value {
        match d {
            Do::Ask(v) => v[0].clone(),
            _ => panic!("expected a request"),
        }
    }

    #[test]
    fn privacy_keeps_exceptions_in_front() {
        let cache = Cache::from([("privacy/phone".into(), json!({"rules": [
            {"@type": "userPrivacySettingRuleAllowUsers", "user_ids": [9]}, {"@type": "userPrivacySettingRuleAllowAll"}
        ]}))]);
        let r = asked(change("privacy/phone", &["none".into()], &State::default(), &cache, &Prefs::new()));
        assert_eq!(r["rules"]["rules"][0]["user_ids"][0], 9);
        assert_eq!(r["rules"]["rules"][1]["@type"], "userPrivacySettingRuleRestrictAll");
        assert_eq!(r["rules"]["rules"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn unloaded_values_are_never_written_back() {
        for id in ["scope/groups/on", "folder/3/include_bots"] {
            assert!(matches!(change(id, &["1".into()], &State::default(), &Cache::new(), &Prefs::new()), Do::Nothing));
        }
    }

    #[test]
    fn settings_are_found_by_what_people_call_them() {
        let (s, p) = (State::default(), Prefs::new());
        let first = |w: &str| search(w, &s, &p).first().map(|h| h.row.clone()).unwrap_or_default();
        for (words, row) in [("font", "pref/font"), ("dark", "pref/mode"), ("fingerprint", "app-lock"), ("cache", "clear-cache"), ("theme", "look"), ("auto down", "downloads"), ("last seen", "privacy/status"), ("sign out", "log-out"), ("proxy", "proxy")] {
            assert_eq!(first(words), row, "{words}: {:?}", search(words, &s, &p));
        }
        assert!(search("photos groups", &s, &p).iter().any(|h| h.row == "pref/get-photos-groups" && h.path.contains("Automatic downloads")));
        assert!(search("zzz", &s, &p).is_empty() && search(" ", &s, &p).is_empty());
    }

    #[test]
    fn one_chat_goes_before_its_kind() {
        let mut p = Prefs::new();
        let may = |p: &Prefs, id: i64, what: &str, size: i64, mobile: bool| downloads(p, ChatKind::Group, id, what, size, mobile);
        assert!(may(&p, 1, "photos", 0, true) && !may(&p, 1, "videos", 0, false));
        p.extend([("get-photos-groups".into(), "0".into()), ("get-always".into(), "1,2".into()), ("get-never".into(), "2".into())]);
        assert!(!may(&p, 3, "photos", 0, false) && may(&p, 1, "videos", 5_000_000, false) && !may(&p, 2, "photos", 0, false));
        assert!(!may(&p, 1, "files", 30_000_000, false), "too large");
        p.insert("get-mobile".into(), "0".into());
        assert!(!may(&p, 1, "photos", 0, true) && may(&p, 1, "photos", 0, false));
    }

    #[test]
    fn dark_in_the_evening() {
        let at = |mode: &str, system, hour| super::dark(&[("mode".to_owned(), mode.to_owned())].into(), system, hour);
        assert!(at("system", true, 12) && !at("system", false, 23));
        assert!(at("hours", false, 19) && at("hours", false, 3) && !at("hours", true, 7) && !at("hours", true, 18));
    }

    #[test]
    fn a_double_click_answers_or_reacts() {
        let shown = |p: &Prefs| -> Vec<String> { page("chats", &State::default(), &Cache::new(), p).sections.into_iter().flat_map(|s| s.rows).map(|r| r.id).collect() };
        let has = |p: &Prefs, id: &str| shown(p).iter().any(|r| r == id);
        let mut p = Prefs::new();
        assert_eq!(pref(&p, "double-click"), "reply");
        assert!(has(&p, "pref/double-click") && !has(&p, "pref/heart"), "the heart does nothing then");
        p.insert("double-click".into(), "react".into());
        assert!(has(&p, "pref/double-click") && has(&p, "pref/heart"));
        assert!(search("reaction", &State::default(), &Prefs::new()).iter().any(|h| h.row == "pref/double-click"));
        let all = carried();
        assert!(all.contains_key("heart") && !all.contains_key("double-click"), "the phone has the heart, but no double click: {all:?}");
    }

    #[test]
    fn every_link_leads_to_a_page() {
        let (s, c, p) = (State::default(), Cache::new(), Prefs::new());
        let mut seen = vec!["root".to_owned()];
        let mut i = 0;
        while i < seen.len() {
            for row in page(&seen[i], &s, &c, &p).sections.into_iter().flat_map(|s| s.rows) {
                if let RowKind::Link { page: to } = row.kind
                    && !to.starts_with("open:")
                    && !seen.contains(&to)
                {
                    assert_ne!(page(&to, &s, &c, &p).title, "Settings", "{to}");
                    seen.push(to);
                }
            }
            i += 1;
        }
        assert!(seen.len() >= 15, "{seen:?}");
    }
}
