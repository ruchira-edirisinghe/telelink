//! Every emoji by group, with names to search for. Made by tools/emoji.py from Unicode's own list.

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
    fn groups_and_search() {
        let all = super::emoji_groups();
        assert_eq!((all.len(), all[0].name.as_str(), all[0].all[0].text.as_str()), (9, "Smileys", "😀"));
        assert!(all.iter().all(|g| g.all.len() > 50));
        let find = |w: &str| super::find_emoji(w.into()).into_iter().map(|e| e.text).collect::<Vec<_>>();
        assert!(find("heart").contains(&"❤️".to_owned()) && find(" red HEA").contains(&"❤️".to_owned()));
        assert!(find("").is_empty() && find("qqq").is_empty());
    }
}
