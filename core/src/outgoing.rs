//! Builds the requests that send messages.

use crate::model::{CustomEmoji, Mark, MessageRow, Outgoing, Quote, SendOptions, Span};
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
            Outgoing::Photo { caption, .. } | Outgoing::Video { caption, .. } | Outgoing::File { caption, .. } | Outgoing::Audio { caption, .. } => c["caption"] = dressed(caption, &how.emoji),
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
        Outgoing::Audio { path, caption, title, artist, seconds } => json!({
            "@type": "inputMessageAudio", "caption": formatted(caption),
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
/// Everyone may write this much under a picture.
pub const CAPTION: usize = 1024;

pub fn long(s: &str) -> usize {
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
pub fn fitting(mut what: Outgoing, how: &SendOptions, most: usize) -> Vec<(Outgoing, SendOptions)> {
    let words = match &mut what {
        Outgoing::Text { text } if long(text) > LETTERS => std::mem::take(text),
        Outgoing::Photo { caption, .. } | Outgoing::Video { caption, .. } | Outgoing::File { caption, .. } | Outgoing::Audio { caption, .. } if long(caption) > most => std::mem::take(caption),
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

/// Telegram takes no longer ones.
const QUOTE: usize = 1024;

/// The part of a message from `start` to `end`, in UTF-16 units, for an answer to just that. Telegram compares it
/// with the message, styles included, so it is cut out exactly. Nothing if only spaces were chosen.
#[uniffi::export]
pub fn quote(m: &MessageRow, start: u32, end: u32) -> Option<Quote> {
    let words: Vec<u16> = m.text.encode_utf16().collect();
    let (mut from, mut to) = ((start.min(end) as usize).min(words.len()), (start.max(end) as usize).min(words.len()));
    let half = |at: usize| words.get(at).is_some_and(|w| (0xDC00..0xE000).contains(w));
    // Half a letter or half a custom emoji is not in the message.
    from -= half(from) as usize;
    to += half(to) as usize;
    for s in m.spans.iter().filter(|s| matches!(s.mark, Mark::Emoji { .. })) {
        let (a, b) = (s.start as usize, (s.end as usize).min(words.len()));
        from = if a < from && from < b { a } else { from };
        to = if a < to && to < b { b } else { to };
    }
    let blank = |w: &u16| char::from_u32(*w as u32).is_some_and(char::is_whitespace);
    let space = |from: usize, to: usize| words[from..to].iter().rev().take_while(|w| blank(w)).count();
    from += words[from..to].iter().take_while(|w| blank(w)).count();
    if to - from > QUOTE {
        to = from + QUOTE;
        to -= half(to) as usize;
        to = m.spans.iter().filter(|s| matches!(s.mark, Mark::Emoji { .. }) && (s.start as usize) < to && to < s.end as usize).map(|s| s.start as usize).min().unwrap_or(to);
    }
    to -= space(from, to);
    if from >= to {
        return None;
    }
    let kept = |mark: &Mark| matches!(mark, Mark::Bold | Mark::Italic | Mark::Underline | Mark::Strike | Mark::Spoiler | Mark::Emoji { .. });
    let spans = m.spans.iter().filter(|s| kept(&s.mark)).filter_map(|s| {
        let (a, b) = ((s.start as usize).max(from), (s.end as usize).min(to));
        (a < b).then(|| Span { start: (a - from) as u32, end: (b - from) as u32, mark: s.mark.clone() })
    });
    Some(Quote { text: String::from_utf16_lossy(&words[from..to]), at: from as u32, spans: spans.collect() })
}

fn quoted(q: &Quote) -> Value {
    let mut said = formatted(&q.text);
    let style = |mark: &Mark| match mark {
        Mark::Bold => json!({"@type": "textEntityTypeBold"}),
        Mark::Italic => json!({"@type": "textEntityTypeItalic"}),
        Mark::Underline => json!({"@type": "textEntityTypeUnderline"}),
        Mark::Strike => json!({"@type": "textEntityTypeStrikethrough"}),
        Mark::Spoiler => json!({"@type": "textEntityTypeSpoiler"}),
        Mark::Emoji { id } => json!({"@type": "textEntityTypeCustomEmoji", "custom_emoji_id": id.to_string()}),
        _ => Value::Null,
    };
    said["entities"] = q.spans.iter().map(|s| json!({"@type": "textEntity", "offset": s.start, "length": s.end - s.start, "type": style(&s.mark)})).filter(|e| !e["type"].is_null()).collect();
    json!({"@type": "inputTextQuote", "text": said, "position": q.at})
}

fn reply_to(how: &SendOptions) -> Value {
    if how.reply_to == 0 {
        return Value::Null;
    }
    json!({"@type": "inputMessageReplyToMessage", "message_id": how.reply_to, "quote": how.quote.as_ref().map(quoted)})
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
        "@type": "sendMessage", "chat_id": chat_id, "topic_id": thread, "reply_to": reply_to(how),
        "options": options(how), "input_message_content": content(what, how)
    })
}

/// Up to ten pictures, or ten files, that stay together.
pub fn album(chat_id: i64, thread: &Value, all: &[Outgoing], how: &SendOptions) -> Value {
    json!({
        "@type": "sendMessageAlbum", "chat_id": chat_id, "topic_id": thread, "reply_to": reply_to(how),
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
        assert_eq!(fitting(Outgoing::Text { text: "Hello".into() }, &how, CAPTION).len(), 1);
        let text = "one two three ".repeat(900);
        let all = fitting(Outgoing::Text { text: text.clone() }, &how, CAPTION);
        assert_eq!((all.len(), all[0].1.reply_to, all[1].1.reply_to), (4, 7, 0));
        assert!(texts(&all).iter().all(|t| long(t) <= LETTERS && !t.starts_with(' ')));
        assert_eq!(texts(&all).join(" "), text.trim());
        // Without any gaps, and with letters that count twice.
        let faces = "😀".repeat(3000);
        let all = fitting(Outgoing::Text { text: faces.clone() }, &how, CAPTION);
        assert_eq!(texts(&all).concat(), faces);
        assert!(texts(&all).iter().all(|t| long(t) <= LETTERS));
    }

    fn row(text: &str, spans: &[(u32, u32, Mark)]) -> MessageRow {
        let mut m = crate::demo::blank(1, 2, "Anna", false, 0);
        (m.text, m.spans) = (text.into(), spans.iter().map(|(start, end, mark)| Span { start: *start, end: *end, mark: mark.clone() }).collect());
        m
    }

    #[test]
    fn a_quote_is_an_exact_part_of_the_message() {
        // "🌊" counts twice, as Telegram counts.
        let m = row("Hi 🌊 meet at six, ok?", &[(6, 17, Mark::Bold), (11, 13, Mark::Link { url: "https://a.b".into() }), (14, 17, Mark::Spoiler)]);
        let q = quote(&m, 11, 19).unwrap();
        assert_eq!((q.text.as_str(), q.at), ("at six,", 11));
        assert_eq!(q.spans, [Span { start: 0, end: 6, mark: Mark::Bold }, Span { start: 3, end: 6, mark: Mark::Spoiler }]);
        // Backwards, with spaces around it, and beginning in the middle of the emoji.
        assert_eq!(quote(&m, 11, 5).map(|q| (q.text, q.at)), Some(("meet".into(), 6)));
        assert_eq!(quote(&m, 4, 10).map(|q| (q.text, q.at)), Some(("🌊 meet".into(), 3)));
        assert_eq!(quote(&m, 5, 6), None);
        assert_eq!(quote(&m, 900, 950), None);
        let v = reply_to(&SendOptions { reply_to: 7, quote: Some(q), ..Default::default() });
        assert_eq!((&v["message_id"], &v["quote"]["position"], &v["quote"]["text"]["text"]), (&json!(7), &json!(11), &json!("at six,")));
        assert_eq!(v["quote"]["text"]["entities"][1], json!({"@type": "textEntity", "offset": 3, "length": 3, "type": {"@type": "textEntityTypeSpoiler"}}));
        assert_eq!(reply_to(&SendOptions { reply_to: 7, ..Default::default() })["quote"], Value::Null);
        assert_eq!(reply_to(&SendOptions { quote: quote(&m, 0, 2), ..Default::default() }), Value::Null);
    }

    #[test]
    fn a_custom_emoji_is_quoted_whole_and_a_long_quote_is_cut() {
        let m = row("a 👨‍👩‍👧 b", &[(2, 10, Mark::Emoji { id: 9 })]);
        let q = quote(&m, 4, 12).unwrap();
        assert_eq!((q.at, q.spans[0].clone()), (2, Span { start: 0, end: 8, mark: Mark::Emoji { id: 9 } }));
        assert_eq!(q.text, "👨‍👩‍👧 b");
        let long = row(&"😀".repeat(900), &[]);
        assert_eq!(quote(&long, 0, 1800).unwrap().text.encode_utf16().count(), QUOTE);
        assert_eq!(quote(&row(&format!("a{}", "😀".repeat(900)), &[]), 0, 1801).unwrap().text.encode_utf16().count(), QUOTE - 1);
    }

    #[test]
    fn a_long_caption_follows_its_picture() {
        let words = "word ".repeat(400);
        let emoji = vec![CustomEmoji { id: 5, emoji: "🌊".into() }];
        let all = fitting(Outgoing::File { path: "a".into(), caption: format!("{words}🌊") }, &SendOptions { emoji, ..Default::default() }, CAPTION);
        assert!(matches!(&all[0].0, Outgoing::File { caption, .. } if caption.is_empty()));
        assert_eq!((texts(&all).len(), all[1].1.emoji.len()), (1, 1));
    }

    #[test]
    fn music_takes_its_caption_along() {
        let song = Outgoing::Audio { path: "a.mp3".into(), caption: "🌊 for you".into(), title: "a".into(), artist: String::new(), seconds: 1 };
        assert_eq!(content(&song, &SendOptions::default())["caption"]["text"], "🌊 for you");
        let how = SendOptions { emoji: vec![CustomEmoji { id: 5, emoji: "🌊".into() }], ..Default::default() };
        assert_eq!(content(&song, &how)["caption"]["entities"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn a_caption_may_be_longer_with_premium() {
        let one = |n: usize| Outgoing::File { path: "a".into(), caption: "a".repeat(n) };
        let count = |n, most| fitting(one(n), &SendOptions::default(), most).len();
        assert_eq!((count(1024, CAPTION), count(1025, CAPTION)), (1, 2));
        assert_eq!((count(1025, 2048), count(2049, 2048)), (1, 2));
    }
}
