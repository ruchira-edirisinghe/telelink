//! Stickers to look through: all at once, by words, pack by pack, and what to do with one of them.

use super::*;

const REGULAR: &str = "stickerTypeRegular";
/// More than any account has. TDLib stops at what is there.
const ALL: i32 = 10_000;

#[uniffi::export]
impl Engine {
    /// Every sticker of every pack this account added, once `load_all_stickers` has fetched them.
    pub fn all_stickers(&self) -> Vec<Sticker> {
        let s = lock(&self.inner.state);
        s.all_stickers.iter().cloned().map(|x| s.sticker(x)).collect()
    }

    pub fn load_all_stickers(&self) {
        self.inner.load_all_stickers();
    }

    pub fn sticker_search(&self) -> StickerSearch {
        let s = lock(&self.inner.state);
        let mut f = s.sticker_search.clone();
        f.stickers = f.stickers.into_iter().map(|x| s.sticker(x)).collect();
        f.sets.iter_mut().for_each(|p| *p = s.pack(p));
        f
    }

    /// Looks for packs and single stickers: in the user's own packs first, then on all of Telegram.
    pub fn find_stickers(&self, words: String) {
        let words = words.trim().to_owned();
        {
            let mut s = lock(&self.inner.state);
            if s.sticker_search.words == words {
                return;
            }
            s.sticker_search = StickerSearch { looking: !words.is_empty(), words: words.clone(), ..Default::default() };
        }
        self.inner.emit(Change::Stickers);
        if words.is_empty() {
            return;
        }
        // A link to a pack, or its short name.
        let name = words.rsplit('/').next().unwrap_or_default().to_owned();
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            let of = words.clone();
            self.inner.call(json!({"@type": "searchStickerSet", "name": name, "ignore_cache": false}), move |me, v| me.found_sets(&of, std::slice::from_ref(v)));
        }
        for ask in [
            json!({"@type": "searchInstalledStickerSets", "sticker_type": {"@type": REGULAR}, "query": words, "limit": 50}),
            json!({"@type": "searchStickerSets", "sticker_type": {"@type": REGULAR}, "query": words}),
        ] {
            let of = words.clone();
            self.inner.call(ask, move |me, v| me.found_sets(&of, v["sets"].as_array().map_or(&[], Vec::as_slice)));
        }
        // Stickers belong to emoji, so words are turned into those first.
        let own: Vec<String> = crate::emoji::emoji_in(words.clone()).into_iter().map(|e| e.text).collect();
        let signs = if own.is_empty() { crate::emoji::find_emoji(words.clone()).into_iter().take(12).map(|e| e.text).collect() } else { own };
        let signs = signs.join(" ");
        let asks = [
            json!({"@type": "getStickers", "sticker_type": {"@type": REGULAR}, "query": if signs.is_empty() { &words } else { &signs }, "limit": 200, "chat_id": 0}),
            json!({"@type": "searchStickers", "sticker_type": {"@type": REGULAR}, "emojis": signs, "query": words, "input_language_codes": ["en"], "offset": 0, "limit": 100}),
        ];
        let left = Arc::new(std::sync::atomic::AtomicUsize::new(asks.len()));
        for ask in asks {
            let (of, left) = (words.clone(), left.clone());
            self.inner.call(ask, move |me, v| {
                me.absorb(v, 0);
                {
                    let mut s = lock(&me.state);
                    let f = &mut s.sticker_search;
                    // The user may have typed on.
                    if f.words != of {
                        return;
                    }
                    for one in sticker_list(v) {
                        if !f.stickers.iter().any(|o| o.file == one.file) {
                            f.stickers.push(one);
                        }
                    }
                    f.looking = left.fetch_sub(1, Ordering::Relaxed) > 1;
                }
                me.emit(Change::Stickers);
            });
        }
    }

    /// One whole pack, also one the user does not have, once `load_sticker_set` has fetched it.
    pub fn sticker_set(&self, id: i64) -> Option<StickerSet> {
        let s = lock(&self.inner.state);
        s.sticker_packs.get(&id).map(|p| s.pack(p))
    }

    pub fn has_sticker_set(&self, id: i64) -> bool {
        let s = lock(&self.inner.state);
        s.stickers.sets.iter().any(|p| p.id == id) || s.sticker_packs.get(&id).is_some_and(|p| p.installed)
    }

    /// Adds a pack to the user's own, or takes it out, on every device.
    pub fn add_sticker_set(&self, id: i64, on: bool) {
        self.inner.call(json!({"@type": "changeStickerSet", "set_id": id.to_string(), "is_installed": on, "is_archived": false}), move |me, v| {
            if kind(v) == "error" {
                return me.emit(Change::Problem { text: explain(&text(&v["message"])) });
            }
            let title = {
                let mut s = lock(&me.state);
                if !on {
                    s.stickers.sets.retain(|p| p.id != id);
                }
                s.sticker_packs.get_mut(&id).map(|p| {
                    p.installed = on;
                    p.title.clone()
                })
            };
            me.load_stickers();
            me.load_all_stickers();
            let name = title.unwrap_or("The pack".into());
            me.emit(Change::Said { text: if on { format!("{name} is with your stickers now") } else { format!("{name} was removed") } });
        });
    }

    pub fn is_favourite(&self, file: i64) -> bool {
        lock(&self.inner.state).stickers.favourites.iter().any(|f| f.file == file)
    }

    pub fn favourite_sticker(&self, file: i64, on: bool) {
        self.inner.sticker_deed(if on { "addFavoriteSticker" } else { "removeFavoriteSticker" }, file);
    }

    /// Takes a sticker out of the ones used lately.
    pub fn forget_sticker(&self, file: i64) {
        self.inner.sticker_deed("removeRecentSticker", file);
    }
}

impl Inner {
    pub(super) fn load_all_stickers(&self) {
        self.call(json!({"@type": "getStickers", "sticker_type": {"@type": REGULAR}, "query": "", "limit": ALL, "chat_id": 0}), |me, v| {
            if kind(v) == "error" {
                return;
            }
            me.absorb(v, 0);
            lock(&me.state).all_stickers = sticker_list(v);
            me.emit(Change::Stickers);
        });
    }

    fn sticker_deed(&self, what: &str, file: i64) {
        self.call(json!({"@type": what, "is_attached": false, "sticker": {"@type": "inputFileId", "id": file}}), |me, v| {
            if kind(v) == "error" {
                return me.emit(Change::Problem { text: explain(&text(&v["message"])) });
            }
            me.load_stickers();
        });
    }

    fn found_sets(&self, words: &str, sets: &[Value]) {
        {
            let mut s = lock(&self.state);
            if s.sticker_search.words != words {
                return;
            }
            for v in sets.iter().filter(|v| kind(v) != "error" && kind(&v["sticker_type"]) != "stickerTypeCustomEmoji") {
                let one = pack(v);
                if one.id != 0 && !s.sticker_search.sets.iter().any(|o| o.id == one.id) {
                    s.sticker_search.sets.push(one);
                }
            }
        }
        sets.iter().for_each(|v| self.absorb(v, 0));
        self.emit(Change::Stickers);
    }

    /// Says why a message did not go out. A file whose key at Telegram ran out is asked for again and sent once more.
    pub(super) fn send_failed(&self, v: &Value) {
        let why = text(&v["error"]["message"]);
        let (chat, id) = (int(&v["message"]["chat_id"]), int(&v["message"]["id"]));
        let sticker = &v["message"]["content"]["sticker"];
        let set = int(&sticker["set_id"]);
        let file = int(&sticker["sticker"]["id"]);
        if why.starts_with("FILE_REFERENCE") && set != 0 && lock(&self.state).sent_again.insert(file) {
            return self.call(json!({"@type": "getStickerSetName", "set_id": set.to_string()}), move |me, v| {
                me.call(json!({"@type": "searchStickerSet", "name": v["text"], "ignore_cache": true}), move |me, _| {
                    me.ask("send", json!({"@type": "resendMessages", "chat_id": chat, "message_ids": [id], "quote": null, "paid_message_star_count": 0}));
                });
            });
        }
        if !why.is_empty() {
            self.emit(Change::Problem { text: format!("Not sent. {}", explain(&why)) });
        }
    }
}

/// A pack as Telegram tells about it, with all of its stickers or only the first few.
pub(super) fn pack(v: &Value) -> StickerSet {
    let list = if v["stickers"].is_array() { sticker_list(v) } else { v["covers"].as_array().into_iter().flatten().map(parse::sticker).collect() };
    StickerSet { id: int(&v["id"]), title: text(&v["title"]), count: (int(&v["size"]).max(0) as u32).max(list.len() as u32), installed: v["is_installed"] == true, stickers: list }
}
