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

/// What Telegram takes in one message, counted in UTF-16 as it does.
const LETTERS: usize = 4096;
const CAPTION: usize = 1024;

fn long(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Cuts a text where a line or a word ends, so that every part fits.
fn parts(text: &str, most: usize) -> Vec<String> {
    let (mut out, mut rest) = (vec![], text.trim());
    while long(rest) > most {
        let mut room = most;
        let end = rest.char_indices().find(|(_, c)| {
            let fits = c.len_utf16() <= room;
            room = room.saturating_sub(c.len_utf16());
            !fits
        }).map_or(rest.len(), |(i, _)| i);
        let head = &rest[..end];
        // A gap near the beginning would leave a part with almost nothing in it.
        let gap = |c: char| head.rfind(c).filter(|i| *i > end / 2);
        let cut = gap('\n').or_else(|| gap(' ')).unwrap_or(end);
        out.push(rest[..cut].trim_end().to_owned());
        rest = rest[cut..].trim_start();
    }
    if !rest.is_empty() {
        out.push(rest.to_owned());
    }
    out
}

/// The messages it takes to send this. A long text becomes several, and a long caption follows its picture as a
/// text, so nothing that was written is refused and lost.
pub fn fitting(mut what: Outgoing, how: &SendOptions) -> Vec<(Outgoing, SendOptions)> {
    let words = match &mut what {
        Outgoing::Text { text } if long(text) > LETTERS => std::mem::take(text),
        Outgoing::Photo { caption, .. } | Outgoing::Video { caption, .. } | Outgoing::File { caption, .. } if long(caption) > CAPTION => std::mem::take(caption),
        _ => return vec![(what, how.clone())],
    };
    let mut emoji = how.emoji.clone();
    let mut out = vec![];
    if !matches!(what, Outgoing::Text { .. }) {
        out.push((what, SendOptions { emoji: vec![], ..how.clone() }));
    }
    for text in parts(&words, LETTERS) {
        // Each custom emoji goes with the part it stands in.
        let mut left = text.clone();
        let here = emoji.extract_if(.., |e| !e.emoji.is_empty() && left.find(&e.emoji).inspect(|at| left.replace_range(*at..*at + e.emoji.len(), "")).is_some()).collect();
        // Only the first one answers, and only one brings the effect.
        let first = out.is_empty();
        out.push((Outgoing::Text { text }, SendOptions { emoji: here, reply_to: if first { how.reply_to } else { 0 }, effect: if first { how.effect } else { 0 }, ..how.clone() }));
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(all: &[(Outgoing, SendOptions)]) -> Vec<&str> {
        all.iter().filter_map(|(o, _)| if let Outgoing::Text { text } = o { Some(text.as_str()) } else { None }).collect()
    }

    #[test]
    fn a_long_text_becomes_several_messages() {
        let how = SendOptions { reply_to: 7, ..Default::default() };
        assert_eq!(fitting(Outgoing::Text { text: "Hello".into() }, &how).len(), 1);
        let text = "one two three ".repeat(900);
        let all = fitting(Outgoing::Text { text: text.clone() }, &how);
        assert_eq!((all.len(), all[0].1.reply_to, all[1].1.reply_to), (4, 7, 0));
        assert!(texts(&all).iter().all(|t| long(t) <= LETTERS && !t.starts_with(' ')));
        assert_eq!(texts(&all).join(" "), text.trim());
        // Without any gaps, and with letters that count twice.
        let faces = "😀".repeat(3000);
        let all = fitting(Outgoing::Text { text: faces.clone() }, &how);
        assert_eq!(texts(&all).concat(), faces);
        assert!(texts(&all).iter().all(|t| long(t) <= LETTERS));
    }

    #[test]
    fn a_long_caption_follows_its_picture() {
        let words = "word ".repeat(400);
        let emoji = vec![CustomEmoji { id: 5, emoji: "🌊".into() }];
        let all = fitting(Outgoing::File { path: "a".into(), caption: format!("{words}🌊") }, &SendOptions { emoji, ..Default::default() });
        assert!(matches!(&all[0].0, Outgoing::File { caption, .. } if caption.is_empty()));
        assert_eq!((texts(&all).len(), all[1].1.emoji.len()), (1, 1));
    }
}
