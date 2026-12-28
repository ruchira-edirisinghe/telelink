//! Turns TDLib's JSON into the few fields the apps show.

use crate::model::*;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

/// TDLib sends 64-bit numbers as text and smaller ones as numbers.
pub fn int(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0)
}

pub fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

pub fn kind(v: &Value) -> &str {
    v["@type"].as_str().unwrap_or_default()
}

pub fn bytes(v: &Value) -> Vec<u8> {
    STANDARD.decode(v.as_str().unwrap_or_default()).unwrap_or_default()
}

pub fn base64(v: &[u8]) -> String {
    STANDARD.encode(v)
}

fn small(v: &Value) -> u32 {
    int(v).max(0) as u32
}

/// Whether somebody is online, and when they were last: seconds since 1970, or -1 for lately, -2 for this week,
/// -3 for this month, and 0 if Telegram does not say.
pub fn status(v: &Value) -> (bool, i64) {
    match kind(v) {
        "userStatusOnline" => (true, 0),
        "userStatusOffline" => (false, int(&v["was_online"])),
        "userStatusRecently" => (false, -1),
        "userStatusLastWeek" => (false, -2),
        "userStatusLastMonth" => (false, -3),
        _ => (false, 0),
    }
}

pub fn user(v: &Value) -> UserRec {
    let (online, seen) = status(&v["status"]);
    let name = format!("{} {}", text(&v["first_name"]), text(&v["last_name"]));
    UserRec {
        name: name.trim().to_owned(),
        bot: kind(&v["type"]) == "userTypeBot",
        online,
        seen,
        contact: v["is_contact"] == true,
        close: v["is_close_friend"] == true,
        username: match text(&v["usernames"]["editable_username"]) {
            u if u.is_empty() => text(&v["usernames"]["active_usernames"][0]),
            u => u,
        },
        photo_file: int(&v["profile_photo"]["small"]["id"]),
        trusted: v["verification_status"]["is_verified"] == true || v["is_support"] == true,
        scam: v["verification_status"]["is_scam"] == true || v["verification_status"]["is_fake"] == true,
        verified: v["verification_status"]["is_verified"] == true,
        premium: v["is_premium"] == true,
        status: status_emoji(&v["emoji_status"]),
        accent: int(&v["accent_color_id"]) as i32,
    }
}

/// The buttons under a bot's message.
pub fn buttons(markup: &Value) -> Vec<Vec<Button>> {
    if !matches!(kind(markup), "replyMarkupInlineKeyboard" | "replyMarkupShowKeyboard") {
        return vec![];
    }
    let one = |b: &Value| {
        let t = &b["type"];
        let act = match kind(t) {
            "keyboardButtonTypeText" => ButtonAct::Say,
            "inlineKeyboardButtonTypeCallback" => ButtonAct::Call { data: text(&t["data"]) },
            // Without the login step the page opens like any other link.
            "inlineKeyboardButtonTypeUrl" | "inlineKeyboardButtonTypeLoginUrl" => {
                crate::safe_link(text(&t["url"])).map_or(ButtonAct::Other, |url| ButtonAct::Open { url })
            }
            _ => ButtonAct::Other,
        };
        Button { text: text(&b["text"]), act }
    };
    markup["rows"].as_array().into_iter().flatten().map(|r| r.as_array().into_iter().flatten().map(one).collect()).collect()
}

/// What a message says and carries.
#[derive(Debug, Default)]
pub struct Content {
    pub text: String,
    pub spans: Vec<Span>,
    pub spoiler: bool,
    pub above: bool,
    pub body: Option<Body>,
    pub seconds: u32,
    pub media: Option<Media>,
    pub link: Option<LinkCard>,
    pub poll: Option<Poll>,
}

/// The styles and links of a text.
pub fn spans(v: &Value) -> Vec<Span> {
    let words: Vec<u16> = v["text"].as_str().unwrap_or_default().encode_utf16().collect();
    let one = |e: &Value| {
        let (start, end) = (small(&e["offset"]), small(&e["offset"]).saturating_add(small(&e["length"])));
        let said = String::from_utf16_lossy(words.get(start as usize..end as usize)?);
        let t = &e["type"];
        let mark = match kind(t) {
            "textEntityTypeBold" => Mark::Bold,
            "textEntityTypeItalic" => Mark::Italic,
            "textEntityTypeUnderline" => Mark::Underline,
            "textEntityTypeStrikethrough" => Mark::Strike,
            "textEntityTypeCode" => Mark::Code,
            "textEntityTypePre" => Mark::Block { language: String::new() },
            "textEntityTypePreCode" => Mark::Block { language: text(&t["language"]) },
            "textEntityTypeBlockQuote" | "textEntityTypeExpandableBlockQuote" => Mark::Quote,
            "textEntityTypeSpoiler" => Mark::Spoiler,
            "textEntityTypeUrl" => Mark::Link { url: crate::safe_link(if said.contains("://") { said } else { format!("https://{said}") })? },
            "textEntityTypeTextUrl" => Mark::Link { url: crate::safe_link(text(&t["url"]))? },
            "textEntityTypeEmailAddress" => Mark::Link { url: format!("mailto:{said}") },
            "textEntityTypePhoneNumber" => Mark::Link { url: format!("tel:{}", said.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect::<String>()) },
            "textEntityTypeMention" => Mark::Name { name: said.trim_start_matches('@').to_owned() },
            "textEntityTypeMentionName" => Mark::Person { user_id: int(&t["user_id"]) },
            "textEntityTypeHashtag" | "textEntityTypeCashtag" => Mark::Hashtag,
            "textEntityTypeBotCommand" => Mark::Command,
            "textEntityTypeCustomEmoji" => Mark::Emoji { id: int(&t["custom_emoji_id"]) },
            _ => return None,
        };
        Some(Span { start, end, mark })
    };
    v["entities"].as_array().into_iter().flatten().filter_map(one).collect()
}

/// The text with its styles written out, so it can be edited without losing them.
pub fn written(said: &str, spans: &[Span]) -> String {
    let words: Vec<u16> = said.encode_utf16().collect();
    // Ends come before starts at the same place, and inner marks close first.
    let mut cuts: Vec<(u32, bool, i64, String)> = Vec::new();
    for (i, s) in spans.iter().enumerate() {
        let (open, close) = match &s.mark {
            Mark::Bold => ("**".into(), "**".into()),
            Mark::Italic => ("__".into(), "__".into()),
            Mark::Strike => ("~~".into(), "~~".into()),
            Mark::Spoiler => ("||".into(), "||".into()),
            Mark::Code => ("`".into(), "`".into()),
            Mark::Block { language } => (format!("```{language}\n"), "```".into()),
            Mark::Person { user_id } => ("[".into(), format!("](tg://user?id={user_id})")),
            Mark::Link { url } => {
                let shown = String::from_utf16_lossy(words.get(s.start as usize..s.end as usize).unwrap_or_default());
                if url.contains(shown.trim_start_matches("https://")) {
                    continue;
                }
                ("[".into(), format!("]({url})"))
            }
            _ => continue,
        };
        cuts.push((s.start, true, i as i64 - s.end as i64 * 1000, open));
        cuts.push((s.end, false, -(s.start as i64 * 1000 + i as i64), close));
    }
    cuts.sort_by_key(|c| (c.0, c.1, c.2));
    let (mut out, mut at) = (String::new(), 0);
    for (place, _, _, mark) in cuts {
        let place = (place as usize).min(words.len()).max(at);
        out += &String::from_utf16_lossy(&words[at..place]);
        out += &mark;
        at = place;
    }
    out + &String::from_utf16_lossy(&words[at..])
}

/// A file that has `width`, `height`, `mime_type` and perhaps a `thumbnail` next to it.
fn media(owner: &Value, file: &Value) -> Media {
    Media {
        file: int(&file["id"]),
        size: int(&file["size"]).max(int(&file["expected_size"])),
        thumb_file: int(&owner["thumbnail"]["file"]["id"]),
        width: small(&owner["width"]),
        height: small(&owner["height"]),
        name: text(&owner["file_name"]),
        mime: text(&owner["mime_type"]),
        ..Default::default()
    }
}

/// The largest size that is still reasonable for a phone screen, with the smallest as its placeholder.
fn photo(v: &Value) -> Option<Media> {
    let sizes = v["sizes"].as_array()?;
    let edge = |s: &&Value| int(&s["width"]).max(int(&s["height"]));
    let best = sizes.iter().filter(|s| edge(s) <= 1280).max_by_key(edge).or_else(|| sizes.iter().min_by_key(edge))?;
    let least = sizes.iter().min_by_key(edge)?;
    let mut m = media(best, &best["photo"]);
    m.thumb_file = int(&least["photo"]["id"]);
    Some(m)
}

pub fn sticker(v: &Value) -> Sticker {
    Sticker {
        file: int(&v["sticker"]["id"]),
        path: None,
        thumb_file: int(&v["thumbnail"]["file"]["id"]),
        thumb: None,
        width: small(&v["width"]),
        height: small(&v["height"]),
        emoji: text(&v["emoji"]),
        format: match kind(&v["format"]) {
            "stickerFormatTgs" => "tgs",
            "stickerFormatWebm" => "webm",
            _ => "webp",
        }
        .into(),
        custom: int(&v["full_type"]["custom_emoji_id"]),
        plain: v["full_type"]["needs_repainting"] == true,
        premium: v["full_type"]["premium_animation"].is_object(),
        tone: 0,
        set: int(&v["set_id"]),
    }
}

/// An emoji as Telegram draws it.
pub fn animated(v: &Value) -> Option<Sticker> {
    v["sticker"].is_object().then(|| Sticker { tone: small(&v["fitzpatrick_type"]) as u8, ..sticker(&v["sticker"]) })
}

pub fn status_emoji(v: &Value) -> i64 {
    match kind(&v["type"]) {
        "emojiStatusTypeUpgradedGift" => int(&v["type"]["model_custom_emoji_id"]),
        _ => int(&v["type"]["custom_emoji_id"]),
    }
}

fn sticker_media(v: &Value) -> Media {
    let s = sticker(v);
    Media {
        file: s.file,
        thumb_file: s.thumb_file,
        width: s.width,
        height: s.height,
        mime: s.format,
        name: s.emoji,
        effect: int(&v["full_type"]["premium_animation"]["id"]),
        plain: s.plain,
        set: s.set,
        ..Default::default()
    }
}

fn link(v: &Value) -> Option<LinkCard> {
    Some(LinkCard {
        url: crate::safe_link(text(&v["url"]))?,
        site: text(&v["site_name"]),
        title: text(&v["title"]),
        text: text(&v["description"]["text"]),
        article: int(&v["instant_view_version"]) > 0,
    })
}

fn poll(v: &Value) -> Poll {
    Poll {
        question: text(&v["question"]["text"]),
        options: v["options"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|o| PollOption {
                text: text(&o["text"]["text"]),
                percent: small(&o["vote_percentage"]),
                chosen: o["is_chosen"] == true || o["is_being_chosen"] == true,
            })
            .collect(),
        voters: small(&v["total_voter_count"]),
        closed: v["is_closed"] == true,
        multiple: v["allows_multiple_answers"] == true,
    }
}

pub fn content(v: &Value) -> Content {
    let caption = text(&v["caption"]["text"]);
    let of = |body: Body, text: String, seconds: &Value, media: Option<Media>| Content {
        // Only a caption or a message's own text has styles; labels made here do not.
        spans: match &text {
            t if t.is_empty() => vec![],
            t if v["caption"]["text"] == t.as_str() => spans(&v["caption"]),
            t if v["text"]["text"] == t.as_str() => spans(&v["text"]),
            _ => vec![],
        },
        spoiler: v["has_spoiler"] == true,
        above: v["show_caption_above_media"] == true,
        text,
        body: Some(body),
        seconds: small(seconds),
        media,
        ..Default::default()
    };
    let none = &Value::Null;
    match kind(v) {
        "messageText" => Content { link: link(&v["link_preview"]), ..of(Body::Text, text(&v["text"]["text"]), none, None) },
        "messagePhoto" => of(Body::Photo, caption, none, photo(&v["photo"])),
        "messageVideo" => {
            let f = &v["video"];
            of(Body::Video, caption, &f["duration"], Some(media(f, &f["video"])))
        }
        "messageAnimation" => {
            let f = &v["animation"];
            of(Body::Gif, caption, &f["duration"], Some(media(f, &f["animation"])))
        }
        "messageVoiceNote" => {
            let f = &v["voice_note"];
            let m = Media { waveform: waveform(&bytes(&f["waveform"])), ..media(f, &f["voice"]) };
            of(Body::Voice, caption, &f["duration"], Some(m))
        }
        "messageVideoNote" => {
            let f = &v["video_note"];
            let side = small(&f["length"]);
            let m = Media { width: side, height: side, ..media(f, &f["video"]) };
            of(Body::VideoNote, String::new(), &f["duration"], Some(m))
        }
        "messageSticker" => of(Body::Sticker, String::new(), none, Some(sticker_media(&v["sticker"]))),
        "messageAnimatedEmoji" => {
            let art = &v["animated_emoji"];
            let m = art["sticker"].is_object().then(|| Media { tone: small(&art["fitzpatrick_type"]) as u8, ..sticker_media(&art["sticker"]) });
            of(Body::Emoji, text(&v["emoji"]), none, m)
        }
        "messageDocument" => {
            let f = &v["document"];
            of(Body::File, caption, none, Some(media(f, &f["document"])))
        }
        "messageAudio" => {
            let f = &v["audio"];
            let mut m = media(f, &f["audio"]);
            m.thumb_file = int(&f["album_cover_thumbnail"]["file"]["id"]);
            let title = text(&f["title"]);
            if !title.is_empty() {
                m.name = title;
            }
            m.detail = text(&f["performer"]);
            of(Body::Audio, caption, &f["duration"], Some(m))
        }
        k @ ("messageLocation" | "messageVenue") => {
            let venue = &v["venue"];
            let at = if k == "messageVenue" { &venue["location"] } else { &v["location"] };
            of(Body::Location, String::new(), none, Some(Media {
                latitude: at["latitude"].as_f64().unwrap_or(0.0),
                longitude: at["longitude"].as_f64().unwrap_or(0.0),
                name: text(&venue["title"]),
                detail: text(&venue["address"]),
                ..Default::default()
            }))
        }
        "messageContact" => {
            let c = &v["contact"];
            of(Body::Contact, String::new(), none, Some(Media {
                name: format!("{} {}", text(&c["first_name"]), text(&c["last_name"])).trim().into(),
                detail: text(&c["phone_number"]),
                user_id: int(&c["user_id"]),
                ..Default::default()
            }))
        }
        "messagePoll" => Content {
            poll: Some(poll(&v["poll"])),
            ..of(Body::Poll, text(&v["poll"]["question"]["text"]), none, None)
        },
        "messageCall" => {
            let label = match (missed(v), v["is_video"] == true) {
                (true, true) => "Missed video call",
                (true, false) => "Missed call",
                (false, true) => "Video call",
                (false, false) => "Voice call",
            };
            of(Body::Call, label.into(), &v["duration"], None)
        }
        "messageDice" => match int(&v["value"]) {
            n if [&v["final_state"], &v["initial_state"]].iter().any(|s| s["sticker"].is_object()) => {
                let state = if n > 0 && v["final_state"]["sticker"].is_object() { &v["final_state"] } else { &v["initial_state"] };
                of(Body::Emoji, text(&v["emoji"]), &v["value"], Some(sticker_media(&state["sticker"])))
            }
            0 => of(Body::Text, text(&v["emoji"]), none, None),
            n => of(Body::Text, format!("{} {n}", text(&v["emoji"])), none, None),
        },
        "messageLiveLocation" => {
            let at = &v["location"]["location"];
            let at = if at.is_object() { at } else { &v["location"] };
            of(Body::Location, String::new(), none, Some(Media {
                latitude: at["latitude"].as_f64().unwrap_or(0.0),
                longitude: at["longitude"].as_f64().unwrap_or(0.0),
                name: if int(&v["expires_in"]) > 0 { "Live location" } else { "Live location, ended" }.into(),
                ..Default::default()
            }))
        }
        "messageChecklist" => {
            let list = &v["list"];
            let tasks = list["tasks"].as_array().into_iter().flatten().map(|t| {
                format!("\n{} {}", if int(&t["completion_date"]) > 0 { "☑" } else { "☐" }, text(&t["text"]["text"]))
            });
            of(Body::Text, text(&list["title"]["text"]) + &tasks.collect::<String>(), none, None)
        }
        "messageGame" => of(Body::Text, format!("🎮 {}\n{}", text(&v["game"]["title"]), text(&v["game"]["description"])).trim_end().into(), none, None),
        "messageInvoice" => of(Body::Text, format!("🧾 {}\nPayments only work in Telegram's own app.", text(&v["product_info"]["title"])), none, None),
        "messagePaidMedia" => of(Body::Text, format!("⭐ Paid media, {} Stars. It can be opened in Telegram's own app.\n{caption}", int(&v["star_count"])).trim_end().into(), none, None),
        "messageStory" => of(Body::Text, "Shared a story".into(), none, None),
        "messageGiveaway" => of(Body::Text, "🎁 Giveaway. Join it in Telegram's own app.".into(), none, None),
        "messageGiveawayWinners" => of(Body::Text, format!("🎁 {} people won the giveaway", int(&v["winner_count"])), none, None),
        "messageGift" | "messageUpgradedGift" => of(Body::Notice, "Sent a gift".into(), none, None),
        "messageGiftedPremium" | "messagePremiumGiftCode" => of(Body::Notice, "Gave Telegram Premium".into(), none, None),
        "messageGiftedStars" => of(Body::Notice, format!("Gave {} Stars", int(&v["star_count"])), none, None),
        "messageGroupCall" => of(Body::Call, if v["was_missed"] == true { "Missed group call" } else { "Group call" }.into(), &v["duration"], None),
        "messageVideoChatScheduled" => of(Body::Notice, "Planned a video chat".into(), none, None),
        "messageVideoChatStarted" => of(Body::Notice, "Started a video chat".into(), none, None),
        "messageVideoChatEnded" => of(Body::Notice, "The video chat ended".into(), none, None),
        "messageInviteVideoChatParticipants" => of(Body::Notice, "Invited people to the video chat".into(), none, None),
        "messageChatDeletePhoto" => of(Body::Notice, "Removed the photo".into(), none, None),
        "messageChatOwnerChanged" => of(Body::Notice, "The group has a new owner".into(), none, None),
        "messageChatOwnerLeft" => of(Body::Notice, "The owner left".into(), none, None),
        "messageChatUpgradeTo" | "messageChatUpgradeFrom" => of(Body::Notice, "The group was upgraded".into(), none, None),
        "messageChatSetBackground" => of(Body::Notice, "Changed the wallpaper".into(), none, None),
        "messageChatSetTheme" => of(Body::Notice, "Changed the chat theme".into(), none, None),
        "messageChatBoost" => of(Body::Notice, "Boosted the group".into(), none, None),
        "messageChatHasProtectedContentToggled" => of(Body::Notice, if v["new_has_protected_content"] == true { "Turned off saving and forwarding" } else { "Allowed saving and forwarding" }.into(), none, None),
        "messageForumTopicCreated" => of(Body::Notice, format!("Started the topic {}", text(&v["name"])), none, None),
        "messageForumTopicEdited" => of(Body::Notice, "Changed the topic".into(), none, None),
        "messageForumTopicIsClosedToggled" => of(Body::Notice, if v["is_closed"] == true { "Closed the topic" } else { "Opened the topic again" }.into(), none, None),
        "messageForumTopicIsHiddenToggled" => of(Body::Notice, if v["is_hidden"] == true { "Hid the topic" } else { "Showed the topic again" }.into(), none, None),
        "messageSuggestProfilePhoto" => of(Body::Notice, "Suggested a profile picture".into(), none, None),
        "messageSuggestBirthdate" => of(Body::Notice, "Suggested a birthday".into(), none, None),
        "messageCustomServiceAction" => of(Body::Notice, text(&v["text"]), none, None),
        "messageGameScore" => of(Body::Notice, format!("Scored {} in the game", int(&v["score"])), none, None),
        "messagePollOptionAdded" => of(Body::Notice, format!("Added the answer {}", text(&v["text"]["text"])), none, None),
        "messagePollOptionDeleted" => of(Body::Notice, format!("Removed the answer {}", text(&v["text"]["text"])), none, None),
        "messageChecklistTasksDone" => of(Body::Notice, "Changed what is done on the list".into(), none, None),
        "messageChecklistTasksAdded" => of(Body::Notice, "Added to the list".into(), none, None),
        "messageBotWriteAccessAllowed" => of(Body::Notice, "Allowed the bot to write".into(), none, None),
        "messageProximityAlertTriggered" => of(Body::Notice, format!("Is {} m away now", int(&v["distance"])), none, None),
        "messagePaymentSuccessful" => of(Body::Notice, "Paid".into(), none, None),
        "messageContactRegistered" => of(Body::Notice, "Joined Telegram".into(), none, None),
        "messagePinMessage" => of(Body::Notice, "Pinned a message".into(), none, None),
        "messageChatAddMembers" => of(Body::Notice, "Added a member".into(), none, None),
        "messageChatJoinByLink" | "messageChatJoinByRequest" => of(Body::Notice, "Joined the group".into(), none, None),
        "messageChatDeleteMember" => of(Body::Notice, "A member left".into(), none, None),
        "messageChatChangeTitle" => of(Body::Notice, format!("Changed the name to {}", text(&v["title"])), none, None),
        "messageChatChangePhoto" => of(Body::Notice, "Changed the photo".into(), none, None),
        "messageBasicGroupChatCreate" | "messageSupergroupChatCreate" => {
            of(Body::Notice, "Created the group".into(), none, None)
        }
        "messageChatSetMessageAutoDeleteTime" => of(Body::Notice, "Changed the auto-delete timer".into(), none, None),
        "messageExpiredPhoto" => of(Body::Notice, "The photo has disappeared".into(), none, None),
        "messageExpiredVideo" | "messageExpiredVideoNote" => of(Body::Notice, "The video has disappeared".into(), none, None),
        "messageExpiredVoiceNote" => of(Body::Notice, "The voice message has disappeared".into(), none, None),
        "messageScreenshotTaken" => of(Body::Notice, "Took a screenshot".into(), none, None),
        _ => of(Body::Other, "This message can't be shown here yet".into(), none, None),
    }
}

/// One line for the chat list, notifications and quotes.
pub fn summary(c: &Content) -> String {
    let name = c.media.as_ref().map(|m| m.name.as_str()).unwrap_or_default();
    let label = match c.body.unwrap_or(Body::Other) {
        Body::Photo => "Photo".into(),
        Body::Video => "Video".into(),
        Body::Gif => "GIF".into(),
        Body::Voice => "Voice message".into(),
        Body::VideoNote => "Video message".into(),
        Body::Sticker => format!("{name} Sticker").trim().to_owned(),
        Body::File if name.is_empty() => "File".into(),
        Body::Audio if name.is_empty() => "Music".into(),
        Body::File | Body::Audio => name.to_owned(),
        Body::Location => "Location".into(),
        Body::Contact => format!("Contact: {name}"),
        Body::Poll => format!("Poll: {}", c.text),
        Body::Emoji if c.seconds > 0 => return format!("{} {}", c.text, c.seconds),
        _ => return c.text.clone(),
    };
    if c.text.is_empty() || c.body == Some(Body::Poll) { label } else { c.text.clone() }
}

/// Telegram packs the bars of a voice message as 5-bit numbers.
pub fn waveform(packed: &[u8]) -> Vec<u8> {
    (0..packed.len() * 8 / 5)
        .map(|i| {
            let (byte, shift) = (i * 5 / 8, i * 5 % 8);
            let pair = packed[byte] as u16 | (packed.get(byte + 1).copied().unwrap_or(0) as u16) << 8;
            (pair >> shift & 31) as u8
        })
        .collect()
}

pub fn pack_waveform(bars: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; (bars.len() * 5).div_ceil(8)];
    for (i, bar) in bars.iter().enumerate() {
        let (byte, shift) = (i * 5 / 8, i * 5 % 8);
        let v = ((*bar).min(31) as u16) << shift;
        out[byte] |= v as u8;
        if v > 255 {
            out[byte + 1] |= (v >> 8) as u8;
        }
    }
    out
}

pub fn reactions(info: &Value) -> Vec<Reaction> {
    info["reactions"]["reactions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let key = reaction_key(&r["type"]);
            Reaction {
                emoji: match kind(&r["type"]) {
                    "reactionTypeEmoji" => key.clone(),
                    "reactionTypePaid" => "⭐".into(),
                    _ => "💟".into(),
                },
                count: small(&r["total_count"]),
                mine: r["is_chosen"] == true,
                paid: kind(&r["type"]) == "reactionTypePaid",
                key,
            }
        })
        .collect()
}

pub fn reaction_key(v: &Value) -> String {
    match kind(v) {
        "reactionTypeCustomEmoji" => int(&v["custom_emoji_id"]).to_string(),
        "reactionTypePaid" => "⭐".into(),
        _ => text(&v["emoji"]),
    }
}

pub fn reaction(key: &str) -> Value {
    match key.parse::<i64>() {
        Ok(id) => json!({"@type": "reactionTypeCustomEmoji", "custom_emoji_id": id.to_string()}),
        Err(_) => json!({"@type": "reactionTypeEmoji", "emoji": key}),
    }
}

pub fn missed(call: &Value) -> bool {
    kind(&call["discard_reason"]) == "callDiscardReasonMissed"
}

pub fn delivery(message: &Value) -> Delivery {
    if !message["is_outgoing"].as_bool().unwrap_or(false) {
        return Delivery::Received;
    }
    match kind(&message["sending_state"]) {
        "messageSendingStatePending" => Delivery::Sending,
        "messageSendingStateFailed" => Delivery::Failed,
        _ => Delivery::Sent,
    }
}

/// The words are Telegram's own.
pub fn activity(v: &Value) -> Option<(Act, String)> {
    let (act, said) = match kind(v) {
        "chatActionTyping" => (Act::Type, "typing"),
        "chatActionRecordingVoiceNote" => (Act::Speak, "recording a voice message"),
        "chatActionUploadingVoiceNote" => (Act::Send, "sending a voice message"),
        "chatActionRecordingVideo" => (Act::Film, "recording a video"),
        "chatActionRecordingVideoNote" => (Act::Film, "recording a video message"),
        "chatActionUploadingVideo" => (Act::Send, "sending a video"),
        "chatActionUploadingVideoNote" => (Act::Send, "sending a video message"),
        "chatActionUploadingPhoto" => (Act::Send, "sending a photo"),
        "chatActionUploadingDocument" => (Act::Send, "sending a file"),
        "chatActionChoosingSticker" => (Act::Sticker, "choosing a sticker"),
        "chatActionChoosingLocation" => (Act::Type, "picking a location"),
        "chatActionChoosingContact" => (Act::Type, "selecting a contact"),
        "chatActionStartPlayingGame" => (Act::Play, "playing a game"),
        "chatActionWatchingAnimations" => return Some((Act::Play, format!("enjoying {} animations", text(&v["emoji"])))),
        _ => return None,
    };
    Some((act, said.into()))
}

pub fn live_call(v: &Value) -> CallStage {
    match kind(v) {
        "callStatePending" => CallStage::Waiting { ringing: v["is_received"] == true },
        "callStateExchangingKeys" => CallStage::Securing,
        "callStateReady" => CallStage::Ready {
            servers: v["servers"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| {
                    let t = &s["type"];
                    let reflector = kind(t) == "callServerTypeTelegramReflector";
                    CallServer {
                        id: int(&s["id"]),
                        ipv4: text(&s["ip_address"]),
                        ipv6: text(&s["ipv6_address"]),
                        port: int(&s["port"]) as i32,
                        username: t["username"].as_str().map(Into::into),
                        password: t["password"].as_str().map(Into::into),
                        turn: reflector || t["supports_turn"] == true,
                        stun: t["supports_stun"] == true,
                        tcp: t["is_tcp"] == true,
                        peer_tag: reflector.then(|| bytes(&t["peer_tag"])),
                    }
                })
                .collect(),
            key: bytes(&v["encryption_key"]),
            versions: v["protocol"]["library_versions"].as_array().into_iter().flatten().map(text).collect(),
            p2p: v["allow_p2p"] == true,
            parameters: text(&v["custom_parameters"]),
        },
        "callStateError" => CallStage::Ended { reason: text(&v["error"]["message"]) },
        _ => CallStage::Ended {
            reason: match kind(&v["reason"]) {
                "callDiscardReasonMissed" => "No answer",
                "callDiscardReasonDeclined" => "Declined",
                "callDiscardReasonDisconnected" => "Connection lost",
                _ => "Call ended",
            }
            .into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn waveform_survives_packing() {
        let bars: Vec<u8> = (0..64).map(|i| i % 32).collect();
        assert_eq!(waveform(&pack_waveform(&bars)), bars);
    }

    #[test]
    fn picks_a_photo_size_for_the_screen() {
        let size = |id: i64, w: i64| json!({"photo": {"id": id}, "width": w, "height": w / 2});
        let v = json!({"@type": "messagePhoto", "caption": {"text": ""}, "photo": {"sizes": [size(1, 90), size(2, 1280), size(3, 2560)]}});
        let c = content(&v);
        let m = c.media.as_ref().unwrap();
        assert_eq!((m.file, m.thumb_file, m.width, m.height), (2, 1, 1280, 640));
        assert_eq!(summary(&c), "Photo");
    }

    #[test]
    fn reads_the_servers_of_a_ready_call() {
        let v = json!({"@type": "callStateReady", "encryption_key": "AQID", "allow_p2p": true, "custom_parameters": "",
            "protocol": {"library_versions": ["9.0.0"]},
            "servers": [
                {"id": "77", "ip_address": "1.2.3.4", "ipv6_address": "", "port": 5,
                 "type": {"@type": "callServerTypeTelegramReflector", "peer_tag": "BAU=", "is_tcp": true}},
                {"id": "78", "ip_address": "1.2.3.5", "ipv6_address": "", "port": 6,
                 "type": {"@type": "callServerTypeWebrtc", "username": "u", "password": "p", "supports_turn": false, "supports_stun": true}}
            ]});
        let CallStage::Ready { servers, key, versions, p2p, .. } = live_call(&v) else { panic!("not ready") };
        assert_eq!((key, versions, p2p), (vec![1, 2, 3], vec!["9.0.0".to_owned()], true));
        assert_eq!((servers[0].id, servers[0].peer_tag.clone(), servers[0].tcp), (77, Some(vec![4, 5]), true));
        assert_eq!((servers[1].username.as_deref(), servers[1].turn, servers[1].stun), (Some("u"), false, true));
    }
}
