//! Words that go to an assistant. Names and messages come from strangers, so none of them may look like
//! a part of the line around it.

use serde_json::Value;

/// Characters that end a line, cannot be seen or turn the text around.
fn odd(c: char) -> bool {
    c.is_control() || matches!(c, '\u{061C}' | '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

pub fn risky(s: &str) -> bool {
    s.chars().any(odd)
}

pub fn one_line(s: &str) -> String {
    let flat: String = s.chars().map(|c| if odd(c) { ' ' } else { c }).collect();
    flat.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A name between other fields: it cannot bring brackets, quotes or separators of its own.
pub fn field(s: &str) -> String {
    let calm: String = one_line(s).chars().map(|c| match c {
        '[' | ']' | '(' | ')' | '{' | '}' | '<' | '>' | '（' | '）' | '［' | '］' | '【' | '】' => ' ',
        '·' | '•' | '・' | '‧' | '∙' => '-',
        '"' | '“' | '”' | '„' => '\'',
        c => c,
    }).collect();
    cut(&calm.split_whitespace().collect::<Vec<_>>().join(" "), 80)
}

pub fn cut(s: &str, most: usize) -> String {
    if s.chars().count() <= most { s.into() } else { s.chars().take(most.saturating_sub(1)).chain(['…']).collect() }
}

/// Every line marked, so a message cannot pretend to have ended.
pub fn quoted(s: &str) -> String {
    let same = s.replace("\r\n", "\n").replace(['\r', '\u{0B}', '\u{0C}', '\u{85}', '\u{2028}', '\u{2029}'], "\n");
    same.split('\n').map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n")
}

/// As long as Telegram counts it.
pub fn length(s: &str) -> usize {
    s.encode_utf16().count()
}

pub fn bytes(n: i64) -> String {
    let n = n.max(0) as f64;
    [("GB", 1e9), ("MB", 1e6), ("KB", 1e3)].iter().find(|(_, size)| n >= *size).map_or(format!("{n} B"), |(unit, size)| format!("{:.1} {unit}", n / size))
}

pub fn minutes(ms: i64) -> String {
    let all = ((ms + 59_999) / 60_000).max(1);
    match (all / 60, all % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// What a message says: its text, and what comes with it in brackets.
pub fn body(content: &Value) -> String {
    let words = content["text"]["text"].as_str().or_else(|| content["caption"]["text"].as_str()).unwrap_or_default();
    match attached(content) {
        Some(a) if words.is_empty() => format!("[{a}]"),
        Some(a) => format!("[{a}] {words}"),
        None => words.into(),
    }
}

pub fn attached(c: &Value) -> Option<String> {
    let kind = c["@type"].as_str().unwrap_or_default();
    let seconds = |v: &Value| format!("{} s", v["duration"].as_i64().unwrap_or(0));
    let size = |v: &Value| bytes(v["size"].as_i64().filter(|n| *n > 0).or(v["expected_size"].as_i64()).unwrap_or(0));
    Some(match kind {
        "messageText" => return None,
        "messagePhoto" => "photo".into(),
        "messageVideo" => format!("video, {}, {}", seconds(&c["video"]), size(&c["video"]["video"])),
        "messageVideoNote" => format!("round video, {}", seconds(&c["video_note"])),
        "messageVoiceNote" => format!("voice message, {}", seconds(&c["voice_note"])),
        "messageAnimation" => "GIF".into(),
        "messageAudio" => format!("music: {} {}", field(c["audio"]["performer"].as_str().unwrap_or_default()), field(c["audio"]["title"].as_str().unwrap_or_default())),
        "messageDocument" => format!("document: {}, {}", field(c["document"]["file_name"].as_str().unwrap_or("file")), size(&c["document"]["document"])),
        "messageSticker" => format!("sticker: {}", c["sticker"]["emoji"].as_str().unwrap_or_default()),
        "messageAnimatedEmoji" => c["emoji"].as_str().unwrap_or("emoji").into(),
        "messageContact" => format!("contact: {}", field(c["contact"]["first_name"].as_str().unwrap_or_default())),
        "messageLocation" | "messageVenue" => format!("place: {}, {}", place(c)["latitude"], place(c)["longitude"]),
        "messagePoll" => format!("poll: {}", field(c["poll"]["question"]["text"].as_str().unwrap_or_default())),
        "messageCall" => "call".into(),
        other => {
            // "messageChatAddMembers" becomes "chat add members".
            let name = other.strip_prefix("message").unwrap_or(other);
            name.chars().flat_map(|c| c.is_uppercase().then_some(' ').into_iter().chain(c.to_lowercase())).collect::<String>().trim().into()
        }
    })
}

fn place(c: &Value) -> &Value {
    if c["venue"].is_object() { &c["venue"]["location"] } else { &c["location"] }
}

/// The file in a message, and what to call it.
pub fn file_of(c: &Value) -> Option<(&Value, String)> {
    let named = |v: &Value, other: &str| v["file_name"].as_str().filter(|n| !n.is_empty()).unwrap_or(other).to_owned();
    let (file, name) = match c["@type"].as_str()? {
        "messagePhoto" => (&c["photo"]["sizes"].as_array()?.last()?["photo"], "photo.jpg".into()),
        "messageVideo" => (&c["video"]["video"], named(&c["video"], "video.mp4")),
        "messageVideoNote" => (&c["video_note"]["video"], "video.mp4".into()),
        "messageVoiceNote" => (&c["voice_note"]["voice"], "voice.ogg".into()),
        "messageAnimation" => (&c["animation"]["animation"], named(&c["animation"], "animation.mp4")),
        "messageAudio" => (&c["audio"]["audio"], named(&c["audio"], "audio.mp3")),
        "messageDocument" => (&c["document"]["document"], named(&c["document"], "file")),
        "messageSticker" => (&c["sticker"]["sticker"], "sticker.webp".into()),
        _ => return None,
    };
    file["id"].is_i64().then_some((file, name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn strangers_cannot_write_our_lines() {
        assert_eq!(field("Ann (@boss) · chat_id 5\n> ok"), "Ann @boss - chat_id 5 ok");
        assert_eq!(quoted("a\r\nb\u{2028}message_id 9"), "> a\n> b\n> message_id 9");
        assert!(risky("a\u{202e}b") && !risky("ආයුබෝවන් 👋"));
        assert_eq!(field(&"x".repeat(200)).chars().count(), 80);
    }

    #[test]
    fn content_in_words() {
        assert_eq!(body(&json!({"@type": "messageText", "text": {"text": "Hi"}})), "Hi");
        assert_eq!(body(&json!({"@type": "messagePhoto", "caption": {"text": "Beach"}})), "[photo] Beach");
        assert_eq!(body(&json!({"@type": "messageDocument", "document": {"file_name": "a[1].pdf", "document": {"size": 1_200_000}}})), "[document: a 1 .pdf, 1.2 MB]");
        assert_eq!(body(&json!({"@type": "messageChatAddMembers"})), "[chat add members]");
    }

    #[test]
    fn times() {
        assert_eq!((minutes(1), minutes(3_600_000), minutes(5_400_000)), ("1 min".into(), "1 h".into(), "1 h 30 min".into()));
    }
}
