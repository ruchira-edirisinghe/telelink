//! Turns TDLib's JSON into the few fields the apps show.

use crate::model::*;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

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
        username: match text(&v["usernames"]["editable_username"]) {
            u if u.is_empty() => text(&v["usernames"]["active_usernames"][0]),
            u => u,
        },
        photo_file: int(&v["profile_photo"]["small"]["id"]),
        trusted: v["verification_status"]["is_verified"] == true || v["is_support"] == true,
        scam: v["verification_status"]["is_scam"] == true || v["verification_status"]["is_fake"] == true,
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
    pub body: Option<Body>,
    pub seconds: u32,
    pub media: Option<Media>,
    pub link: Option<LinkCard>,
    pub poll: Option<Poll>,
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
        "messageAnimatedEmoji" => of(Body::Text, text(&v["emoji"]), none, None),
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
        .filter(|r| kind(&r["type"]) == "reactionTypeEmoji")
        .map(|r| Reaction {
            emoji: text(&r["type"]["emoji"]),
            count: small(&r["total_count"]),
            mine: r["is_chosen"] == true,
        })
        .collect()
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

pub fn activity(v: &Value) -> Option<String> {
    let said = match kind(v) {
        "chatActionTyping" => "typing",
        "chatActionRecordingVoiceNote" | "chatActionUploadingVoiceNote" => "recording a voice message",
        "chatActionRecordingVideo" | "chatActionRecordingVideoNote" => "recording a video",
        "chatActionUploadingPhoto" => "sending a photo",
        "chatActionUploadingVideo" | "chatActionUploadingVideoNote" => "sending a video",
        "chatActionUploadingDocument" => "sending a file",
        "chatActionChoosingSticker" => "choosing a sticker",
        "chatActionChoosingLocation" => "choosing a place",
        "chatActionChoosingContact" => "choosing a contact",
        _ => return None,
    };
    Some(said.into())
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
