//! Every emoji by group, with names to search for. Made by tools/emoji.py from Unicode's own list.

use std::collections::HashSet;
use std::sync::OnceLock;

const LIST: &str = include_str!("emoji.txt");

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Emoji {
    pub text: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct EmojiGroup {
    pub name: String,
    pub all: Vec<Emoji>,
}

fn every() -> &'static [EmojiGroup] {
    static ALL: OnceLock<Vec<EmojiGroup>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut out: Vec<EmojiGroup> = vec![];
        for line in LIST.lines() {
            match (line.strip_prefix('#'), line.split_once('\t'), out.last_mut()) {
                (_, Some((text, name)), Some(g)) => g.all.push(Emoji { text: text.into(), name: name.into() }),
                (Some(name), ..) => out.push(EmojiGroup { name: name.into(), all: vec![] }),
                _ => {}
            }
        }
        out
    })
}

/// Whether a text is one emoji and nothing else.
pub fn is_one(said: &str) -> bool {
    let said = said.trim().trim_end_matches('\u{fe0f}');
    !said.is_empty() && every().iter().flat_map(|g| &g.all).any(|e| e.text.trim_end_matches('\u{fe0f}') == said)
}

/// An emoji in a text, in UTF-16 units like Telegram's own marks.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct EmojiSpot {
    pub start: u32,
    pub end: u32,
    pub text: String,
}

/// Where the emoji in a text are, so an app can put pictures in their places.
#[uniffi::export]
pub fn emoji_in(text: String) -> Vec<EmojiSpot> {
    static ALL: OnceLock<HashSet<String>> = OnceLock::new();
    // The sign that asks for colours and the skin tones make no other emoji.
    let bare = |c: &char| !matches!(*c as u32, 0xFE0F | 0x1F3FB..=0x1F3FF);
    let (mut out, mut at) = (vec![], 0);
    if text.is_ascii() {
        return out;
    }
    let all = ALL.get_or_init(|| every().iter().flat_map(|g| &g.all).map(|e| e.text.chars().filter(bare).collect()).collect());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let mut long = 0;
        let mut shown = String::new();
        // The longest one: families and flags are made of several others.
        for (n, c) in chars[i..].iter().take(12).enumerate() {
            if bare(c) {
                shown.push(*c);
            }
            // Letters and signs that are older than emoji are pictures only when they say so.
            let old = shown.chars().count() == 1 && (chars[i] as u32) < 0x2300 && *c != '\u{fe0f}';
            if !old && all.contains(&shown) {
                long = n + 1;
            }
        }
        let used = long.max(1);
        let units: usize = chars[i..i + used].iter().map(|c| c.len_utf16()).sum();
        if long > 0 {
            out.push(EmojiSpot { start: at as u32, end: (at + units) as u32, text: chars[i..i + used].iter().collect() });
        }
        at += units;
        i += used;
    }
    out
}

#[uniffi::export]
pub fn emoji_groups() -> Vec<EmojiGroup> {
    every().to_vec()
}

/// Every word has to begin a word of the name. Names that begin with the search come first.
#[uniffi::export]
pub fn find_emoji(words: String) -> Vec<Emoji> {
    let low = words.trim().to_lowercase();
    if low.is_empty() {
        return vec![];
    }
    let fits = |e: &&Emoji| {
        let name = e.name.to_lowercase();
        low.split_whitespace().all(|w| name.split(|c: char| !c.is_alphanumeric()).any(|n| n.starts_with(w)))
    };
    let mut out: Vec<Emoji> = every().iter().flat_map(|g| &g.all).filter(fits).cloned().collect();
    out.sort_by_key(|e| !e.name.to_lowercase().starts_with(&low));
    out.truncate(120);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_emoji_between_words() {
        let of = |t: &str| super::emoji_in(t.into()).into_iter().map(|e| (e.start, e.end, e.text)).collect::<Vec<_>>();
        assert_eq!(of("ok 👍🏽, a❤️b"), [(3, 7, "👍🏽".into()), (10, 12, "❤️".into())]);
        assert_eq!(of("👨‍👩‍👧🇱🇰"), [(0, 8, "👨‍👩‍👧".into()), (8, 12, "🇱🇰".into())]);
        assert_eq!(of("😀😀").len(), 2);
        assert!(of("1 # © සුභ දවසක් → plain").is_empty() && of("1️⃣").len() == 1);
    }

    #[test]
    fn groups_and_search() {
        let all = super::emoji_groups();
        assert_eq!((all.len(), all[0].name.as_str(), all[0].all[0].text.as_str()), (9, "Smileys", "😀"));
        assert!(all.iter().all(|g| g.all.len() > 50));
        let find = |w: &str| super::find_emoji(w.into()).into_iter().map(|e| e.text).collect::<Vec<_>>();
        assert!(find("heart").contains(&"❤️".to_owned()) && find(" red HEA").contains(&"❤️".to_owned()));
        assert!(find("").is_empty() && find("qqq").is_empty());
    }
}
