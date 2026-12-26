//! Builds the requests that send messages.

use crate::model::{CustomEmoji, Outgoing, SendOptions};
use crate::parse;
use serde_json::{Value, json};

pub fn formatted(text: &str) -> Value {
    json!({"@type": "formattedText", "text": text, "entities": []})
}

/// The text with its custom emoji marked. Each takes the first place of its emoji that is still free,
/// so they may have been put in anywhere, and other text may have changed around them.
pub fn dressed(text: &str, emoji: &[CustomEmoji]) -> Value {
    let mut v = formatted(text);
    let (mut marks, mut taken) = (vec![], std::collections::HashSet::new());
    for e in emoji.iter().filter(|e| !e.emoji.is_empty()) {
        let Some((start, _)) = text.match_indices(&e.emoji).find(|(at, _)| taken.insert(*at)) else { continue };
        marks.push(json!({"@type": "textEntity", "offset": text[..start].encode_utf16().count(), "length": e.emoji.encode_utf16().count(),
            "type": {"@type": "textEntityTypeCustomEmoji", "custom_emoji_id": e.id.to_string()}}));
    }
    v["entities"] = json!(marks);
    v
}

fn local(path: &str) -> Value {
    json!({"@type": "inputFileLocal", "path": path})
}

/// Telegram rolls these when they are sent by themselves.
const DICE: [&str; 6] = ["🎲", "🎯", "🏀", "⚽", "🎳", "🎰"];

pub fn content(what: &Outgoing, how: &SendOptions) -> Value {
    let mut c = plain(what);
    if !how.emoji.is_empty() {
        match what {
            Outgoing::Text { text } if c["@type"] == "inputMessageText" => c["text"] = dressed(text, &how.emoji),
            Outgoing::Photo { caption, .. } | Outgoing::Video { caption, .. } | Outgoing::File { caption, .. } => c["caption"] = dressed(caption, &how.emoji),
            _ => {}
        }
    }
    if matches!(what, Outgoing::Photo { .. } | Outgoing::Video { .. } | Outgoing::Gif { .. }) {
        c["has_spoiler"] = json!(how.spoiler);
        c["show_caption_above_media"] = json!(how.above);
    }
    if how.vanish != 0 && matches!(what, Outgoing::Photo { .. } | Outgoing::Video { .. }) {
        c["self_destruct_type"] = if how.vanish < 0 { json!({"@type": "messageSelfDestructTypeImmediately"}) } else { json!({"@type": "messageSelfDestructTypeTimer", "self_destruct_time": how.vanish}) };
    }
    if how.bare && matches!(what, Outgoing::Text { .. }) {
        c["link_preview_options"] = json!({"@type": "linkPreviewOptions", "is_disabled": true});
    }
    c
}

fn plain(what: &Outgoing) -> Value {
    match what {
        Outgoing::Text { text } if DICE.contains(&text.trim_end_matches('\u{fe0f}')) => {
            json!({"@type": "inputMessageDice", "emoji": text.trim_end_matches('\u{fe0f}'), "clear_draft": true})
        }
        Outgoing::Text { text } => {
            json!({"@type": "inputMessageText", "text": formatted(text), "clear_draft": true})
        }
        Outgoing::Photo { path, caption, width, height } => json!({
            "@type": "inputMessagePhoto", "caption": formatted(caption),
            "photo": {"@type": "inputPhoto", "photo": local(path), "width": width, "height": height}
        }),
        Outgoing::Video { path, caption, seconds, width, height } => json!({
            "@type": "inputMessageVideo", "caption": formatted(caption),
            "video": {"@type": "inputVideo", "video": local(path), "duration": seconds, "width": width,
                "height": height, "supports_streaming": true}
        }),
        Outgoing::VideoNote { path, seconds, length } => json!({
            "@type": "inputMessageVideoNote",
            "video_note": {"@type": "inputVideoNote", "video_note": local(path), "duration": seconds, "length": length}
        }),
        Outgoing::Voice { path, seconds, waveform } => json!({
            "@type": "inputMessageVoiceNote", "caption": formatted(""),
            "voice_note": {"@type": "inputVoiceNote", "voice_note": local(path), "duration": seconds,
                "waveform": parse::base64(&parse::pack_waveform(waveform))}
        }),
        Outgoing::Audio { path, title, artist, seconds } => json!({
            "@type": "inputMessageAudio", "caption": formatted(""),
            "audio": {"@type": "inputAudio", "audio": local(path), "duration": seconds, "title": title, "performer": artist}
        }),
        Outgoing::File { path, caption } => json!({
            "@type": "inputMessageDocument", "caption": formatted(caption),
            "document": {"@type": "inputDocument", "document": local(path), "disable_content_type_detection": false}
        }),
        Outgoing::Sticker { file, width, height, emoji } => json!({
            "@type": "inputMessageSticker", "emoji": emoji,
            "sticker": {"@type": "inputSticker", "sticker": {"@type": "inputFileId", "id": file}, "width": width, "height": height}
        }),
        Outgoing::Gif { file, width, height, seconds } => json!({
            "@type": "inputMessageAnimation", "caption": formatted(""),
            "animation": {"@type": "inputAnimation", "animation": {"@type": "inputFileId", "id": file}, "duration": seconds, "width": width, "height": height}
        }),
        Outgoing::Location { latitude, longitude } => json!({
            "@type": "inputMessageLocation",
            "location": {"@type": "location", "latitude": latitude, "longitude": longitude, "horizontal_accuracy": 0.0}
        }),
        Outgoing::Contact { phone, first_name, last_name, user_id } => json!({
            "@type": "inputMessageContact",
            "contact": {"@type": "contact", "phone_number": phone, "first_name": first_name, "last_name": last_name,
                "vcard": "", "user_id": user_id}
        }),
        Outgoing::Poll { question, options, multiple, anonymous } => json!({
            "@type": "inputMessagePoll", "question": formatted(question),
            "options": options.iter().filter(|o| !o.trim().is_empty())
                .map(|o| json!({"@type": "inputPollOption", "text": formatted(o.trim())})).collect::<Vec<_>>(),
            "is_anonymous": anonymous, "allows_multiple_answers": multiple, "allows_revoting": true,
            "type": {"@type": "inputPollTypeRegular", "allow_adding_options": false}
        }),
    }
}

pub fn reply_to(message_id: i64) -> Value {
    if message_id == 0 {
        return Value::Null;
    }
    json!({"@type": "inputMessageReplyToMessage", "message_id": message_id})
}

fn options(how: &SendOptions) -> Value {
    let when = if how.at == 0 {
        Value::Null
    } else {
        json!({"@type": "messageSchedulingStateSendAtDate", "send_date": how.at, "repeat_period": 0})
    };
    json!({"@type": "messageSendOptions", "disable_notification": how.silent, "scheduling_state": when, "effect_id": how.effect.to_string()})
}

pub fn request(chat_id: i64, thread: &Value, what: &Outgoing, how: &SendOptions) -> Value {
    json!({
        "@type": "sendMessage", "chat_id": chat_id, "topic_id": thread, "reply_to": reply_to(how.reply_to),
        "options": options(how), "input_message_content": content(what, how)
    })
}

/// Up to ten pictures, or ten files, that stay together.
pub fn album(chat_id: i64, thread: &Value, all: &[Outgoing], how: &SendOptions) -> Value {
    json!({
        "@type": "sendMessageAlbum", "chat_id": chat_id, "topic_id": thread, "reply_to": reply_to(how.reply_to),
        "options": options(how), "input_message_contents": all.iter().map(|w| content(w, how)).collect::<Vec<_>>()
    })
}
