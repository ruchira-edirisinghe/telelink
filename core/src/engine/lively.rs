//! Telegram's own drawings of emoji, custom emoji, what a reaction sets off, and what comes with Premium.

use super::*;
use std::collections::HashSet;

/// How many custom emoji one request may ask for.
const AT_ONCE: usize = 200;
/// Telegram's own pack with a drawing of nearly every emoji there is.
const OTHERS: &str = "RestrictedEmoji";
/// An effect that arrives later than this would only surprise.
const LATE: Duration = Duration::from_secs(8);

/// The emoji without the sign that only asks for its coloured form.
fn bare(emoji: &str) -> &str {
    emoji.trim_end_matches('\u{fe0f}')
}

/// What plays when somebody reacts with an emoji.
#[derive(Clone, Default)]
struct Show {
    around: Option<Sticker>,
    over: Option<Sticker>,
}

#[derive(Default)]
pub(super) struct Art {
    /// By emoji, or by the number of a custom one.
    known: HashMap<String, Sticker>,
    asked: HashSet<String>,
    wanted: Vec<String>,
    /// What `OTHERS` has, by emoji, and those that wait for it.
    others: Option<HashMap<String, Sticker>>,
    left: Vec<String>,
    shows: HashMap<String, Show>,
    /// Plays around custom emoji, which have nothing of their own.
    sparks: Vec<Sticker>,
    /// Effects whose file is on its way.
    waiting: Vec<(Instant, Change)>,
    /// Reactions to the user's messages that were seen already.
    seen: HashMap<(i64, i64), Vec<String>>,
    effect_ids: Vec<i64>,
    effects: HashMap<i64, (MessageEffect, Option<Sticker>)>,
    choices: HashMap<(i64, i64), Choices>,
    statuses: Vec<i64>,
}

#[uniffi::export]
impl Engine {
    /// The picture of an emoji, or of the custom one with this number, once it is on this device.
    /// Asking for it fetches it; `Change::Stickers` says when to ask again.
    pub fn art(&self, key: String) -> Option<Sticker> {
        let known = lock(&self.inner.art).known.get(&key).cloned();
        match known {
            Some(s) => {
                let s = lock(&self.inner.state).sticker(s);
                if s.path.is_none() {
                    self.inner.fetch(s.file, 12);
                }
                s.path.is_some().then_some(s)
            }
            None => {
                self.inner.want_art([key]);
                None
            }
        }
    }

    /// What this message can be answered with, once `Change::Choices` came.
    pub fn choices(&self, chat_id: i64, message_id: i64) -> Option<Choices> {
        lock(&self.inner.art).choices.get(&(chat_id, message_id)).cloned()
    }

    pub fn load_choices(&self, chat_id: i64, message_id: i64) {
        let ask = json!({"@type": "getMessageAvailableReactions", "chat_id": chat_id, "message_id": message_id, "row_size": 8});
        self.inner.call(ask, move |me, v| {
            if kind(v) == "error" {
                return;
            }
            let premium = lock(&me.state).premium();
            let mut keys: Vec<String> = vec![];
            for r in ["top_reactions", "recent_reactions", "popular_reactions"].iter().flat_map(|k| v[*k].as_array().into_iter().flatten()) {
                let key = parse::reaction_key(&r["type"]);
                if kind(&r["type"]) != "reactionTypePaid" && (premium || r["needs_premium"] != true) && !keys.contains(&key) {
                    keys.push(key);
                }
            }
            // The first ones are the likeliest, so what they set off should be ready.
            for key in keys.iter().take(8) {
                me.with_show(key.clone(), |me, show| [&show.around, &show.over].into_iter().flatten().for_each(|s| me.fetch(s.file, 6)));
            }
            me.want_art(keys.iter().cloned());
            let found = Choices { keys, custom: premium && v["allow_custom_emoji"] == true, tags: v["are_tags"] == true };
            lock(&me.art).choices.insert((chat_id, message_id), found);
            me.emit(Change::Choices { chat_id, message_id });
        });
    }

    /// The user tapped a large emoji, a sticker or a message with an effect: it plays, for the other side too.
    pub fn tapped(&self, chat_id: i64, message_id: i64) {
        let Some((body, said, media, effect)) = ({
            let s = lock(&self.inner.state);
            s.messages.get(&chat_id).and_then(|l| l.get(&message_id)).map(|m| (m.body, m.text.clone(), m.media.clone(), m.effect))
        }) else { return };
        match body {
            // Like in Telegram, it bursts out of the emoji instead of filling the window.
            Body::Emoji if self.inner.config.demo => self.inner.with_show(said, move |me, show| {
                if let Some(s) = &show.over {
                    me.when_here(s.clone(), chat_id, message_id, String::new(), false);
                }
            }),
            Body::Emoji => self.inner.call(json!({"@type": "clickAnimatedEmojiMessage", "chat_id": chat_id, "message_id": message_id}), move |me, v| {
                if kind(v) == "sticker" {
                    me.absorb(v, 0);
                    me.when_here(parse::sticker(v), chat_id, message_id, String::new(), false);
                }
            }),
            Body::Sticker if media.as_ref().is_some_and(|m| m.effect != 0) => self.inner.over_sticker(chat_id, message_id, media),
            _ if effect != 0 => self.inner.play_effect(chat_id, message_id, effect),
            _ => {}
        }
    }

    // Premium

    /// Whether this account has Telegram Premium. Nothing here can be bought or got around.
    pub fn is_premium(&self) -> bool {
        lock(&self.inner.state).premium()
    }

    /// The custom emoji this account added, set by set.
    pub fn emoji_shelf(&self) -> Vec<StickerSet> {
        lock(&self.inner.state).emoji_shelf()
    }

    pub fn load_emoji_shelf(&self) {
        self.inner.load_emoji_shelf();
    }

    /// Custom emoji that can stand next to the user's name.
    pub fn statuses(&self) -> Vec<i64> {
        lock(&self.inner.art).statuses.clone()
    }

    pub fn load_statuses(&self) {
        self.inner.call(json!({"@type": "getThemedEmojiStatuses"}), |me, v| {
            let ids = |v: &Value| v["custom_emoji_ids"].as_array().into_iter().flatten().map(int).collect::<Vec<_>>();
            let first = ids(v);
            me.call(json!({"@type": "getDefaultEmojiStatuses"}), move |me, v| {
                let mut all = first;
                for id in ids(v) {
                    if !all.contains(&id) {
                        all.push(id);
                    }
                }
                me.want_art(all.iter().map(i64::to_string));
                lock(&me.art).statuses = all;
                me.emit(Change::Stickers);
            });
        });
    }

    /// The custom emoji next to the user's name; 0 takes it away. `until` is in seconds since 1970, or 0 for good.
    pub fn set_status(&self, custom: i64, until: i64) {
        let status = if custom == 0 { Value::Null } else {
            json!({"@type": "emojiStatus", "type": {"@type": "emojiStatusTypeCustomEmoji", "custom_emoji_id": custom.to_string()}, "expiration_date": until})
        };
        self.inner.call(json!({"@type": "setEmojiStatus", "emoji_status": status}), move |me, v| {
            if kind(v) == "error" {
                return me.emit(Change::Problem { text: explain(&text(&v["message"])) });
            }
            {
                let mut s = lock(&me.state);
                let id = s.me;
                if let Some(u) = s.users.get_mut(&id) {
                    u.status = custom;
                }
            }
            me.emit(Change::Settings);
            me.emit(Change::Chats);
        });
    }

    /// Effects a message can arrive with. The ones for Premium are left out where they can't be used.
    pub fn message_effects(&self) -> Vec<MessageEffect> {
        let premium = self.is_premium();
        let a = lock(&self.inner.art);
        a.effect_ids.iter().filter_map(|id| a.effects.get(id)).map(|e| e.0.clone()).filter(|e| premium || !e.premium).collect()
    }

    pub fn load_message_effects(&self) {
        let missing: Vec<i64> = {
            let a = lock(&self.inner.art);
            a.effect_ids.iter().copied().filter(|id| !a.effects.contains_key(id)).collect()
        };
        for id in missing {
            self.inner.with_effect(id, |me, _| me.emit(Change::Stickers));
        }
    }

    /// Shows what an effect looks like before it is sent.
    pub fn try_effect(&self, chat_id: i64, effect: i64) {
        self.inner.play_effect(chat_id, 0, effect);
    }
}

impl Inner {
    pub(super) fn fetch(&self, file: i64, priority: i32) {
        let new = {
            let mut s = lock(&self.state);
            s.files.get_mut(&file).is_some_and(|f| f.path.is_none() && !std::mem::replace(&mut f.active, true))
        };
        if new {
            self.download(file, priority);
        }
    }

    pub(super) fn want_art(&self, keys: impl IntoIterator<Item = String>) {
        {
            let mut a = lock(&self.art);
            for key in keys {
                if !key.is_empty() && key != "0" && a.asked.insert(key.clone()) {
                    a.wanted.push(key);
                }
            }
        }
        // There is no loop that would do it later.
        if self.config.demo {
            self.fetch_art();
        }
    }

    /// Asks for everything wanted since the last time, custom emoji many at once.
    pub(super) fn fetch_art(&self) {
        let wanted = std::mem::take(&mut lock(&self.art).wanted);
        if wanted.is_empty() {
            return;
        }
        let (custom, plain): (Vec<String>, Vec<String>) = wanted.into_iter().partition(|k| k.parse::<i64>().is_ok());
        for some in custom.chunks(AT_ONCE) {
            self.call(json!({"@type": "getCustomEmojiStickers", "custom_emoji_ids": some}), |me, v| {
                me.absorb(v, 0);
                me.keep_art(sticker_list(v).into_iter().map(|s| (s.custom.to_string(), s)).collect());
            });
        }
        for key in plain {
            self.call(json!({"@type": "getAnimatedEmoji", "emoji": key}), move |me, v| {
                me.absorb(v, 0);
                if let Some(s) = parse::animated(v) {
                    return me.keep_art(vec![(key, s)]);
                }
                if v["code"] == 404 {
                    return me.more_art(key);
                }
                // No connection, perhaps. The next time it is on the screen it is asked for again.
                lock(&me.art).asked.remove(&key);
            });
        }
    }

    /// Emoji outside of the set that moves in chats: Telegram has drawn those too, in a pack of custom emoji.
    fn more_art(&self, key: String) {
        let first = {
            let mut a = lock(&self.art);
            if let Some(all) = &a.others {
                let found = all.get(bare(&key)).cloned();
                drop(a);
                return if let Some(s) = found { self.keep_art(vec![(key, s)]) };
            }
            a.left.push(key);
            a.left.len() == 1
        };
        if !first {
            return;
        }
        self.call(json!({"@type": "searchStickerSet", "name": OTHERS, "ignore_cache": false}), |me, v| {
            me.absorb(v, 0);
            let left = {
                let mut a = lock(&me.art);
                let left = std::mem::take(&mut a.left);
                if kind(v) == "error" {
                    a.asked.retain(|k| !left.contains(k));
                    return;
                }
                a.others = Some(sticker_list(v).into_iter().map(|s| (bare(&s.emoji).to_owned(), Sticker { custom: 0, ..s })).collect());
                left
            };
            left.into_iter().for_each(|k| me.more_art(k));
        });
    }

    fn keep_art(&self, new: Vec<(String, Sticker)>) {
        let files: Vec<i64> = new.iter().map(|(_, s)| s.file).collect();
        lock(&self.art).known.extend(new);
        files.into_iter().for_each(|f| self.fetch(f, 12));
        self.emit(Change::Stickers);
    }

    /// Runs `then` with what a reaction sets off, asking Telegram the first time.
    fn with_show(&self, key: String, then: impl FnOnce(&Inner, &Show) + Send + 'static) {
        let known = lock(&self.art).shows.get(&key).cloned();
        if let Some(show) = known {
            return then(self, &show);
        }
        if let Ok(id) = key.parse::<i64>() {
            return self.call(json!({"@type": "getCustomEmojiReactionAnimations"}), move |me, v| {
                me.absorb(v, 0);
                let show = {
                    let mut a = lock(&me.art);
                    a.sparks = sticker_list(v);
                    let one = (!a.sparks.is_empty()).then(|| a.sparks[id.unsigned_abs() as usize % a.sparks.len()].clone());
                    let show = Show { around: one, over: None };
                    a.shows.insert(key, show.clone());
                    show
                };
                then(me, &show);
            });
        }
        self.call(json!({"@type": "getEmojiReaction", "emoji": key}), move |me, v| {
            if kind(v) == "error" {
                return;
            }
            me.absorb(v, 0);
            let of = |name: &str| v[name].is_object().then(|| parse::sticker(&v[name]));
            let show = Show { around: of("around_animation"), over: of("effect_animation") };
            lock(&me.art).shows.insert(key, show.clone());
            then(me, &show);
        });
    }

    /// Plays what belongs to a reaction: at the message, and over everything if it is a big one.
    pub(super) fn play(&self, chat_id: i64, message_id: i64, key: &str, big: bool) {
        let name = key.to_owned();
        self.with_show(name.clone(), move |me, show| {
            if let Some(s) = &show.around {
                me.when_here(s.clone(), chat_id, message_id, name.clone(), false);
            }
            if let Some(s) = show.over.as_ref().filter(|_| big) {
                me.when_here(s.clone(), chat_id, message_id, name, true);
            }
        });
    }

    /// Tells the app to play something as soon as its file is here.
    pub(super) fn when_here(&self, sticker: Sticker, chat_id: i64, message_id: i64, key: String, full: bool) {
        let sticker = lock(&self.state).sticker(sticker);
        let (file, here) = (sticker.file, sticker.path.is_some());
        let change = Change::Effect { chat_id, message_id, key, sticker, full };
        if here {
            return self.emit(change);
        }
        lock(&self.art).waiting.push((Instant::now(), change));
        self.fetch(file, 32);
    }

    /// A file moved; effects that waited for it can play now.
    pub(super) fn arrived(&self, file: i64) {
        if lock(&self.art).waiting.is_empty() {
            return;
        }
        let Some(path) = lock(&self.state).files.get(&file).and_then(|f| f.path.clone()) else { return };
        let mut ready = vec![];
        lock(&self.art).waiting.retain_mut(|(since, change)| match change {
            Change::Effect { sticker, .. } if sticker.file == file => {
                sticker.path = Some(path.clone());
                if since.elapsed() < LATE {
                    ready.push(change.clone());
                }
                false
            }
            _ => since.elapsed() < LATE,
        });
        ready.into_iter().for_each(|c| self.emit(c));
    }

    fn over_sticker(&self, chat_id: i64, message_id: i64, media: Option<Media>) {
        let Some(m) = media.filter(|m| m.effect != 0) else { return };
        let s = Sticker {
            file: m.effect, path: None, thumb_file: 0, thumb: None, width: m.width, height: m.height, emoji: m.name,
            format: "tgs".into(), premium: true, ..Default::default()
        };
        self.when_here(s, chat_id, message_id, String::new(), false);
    }

    fn with_effect(&self, id: i64, then: impl FnOnce(&Inner, Option<Sticker>) + Send + 'static) {
        let known = lock(&self.art).effects.get(&id).cloned();
        if let Some((_, s)) = known {
            return then(self, s);
        }
        self.call(json!({"@type": "getMessageEffect", "effect_id": id.to_string()}), move |me, v| {
            if kind(v) == "error" {
                return;
            }
            me.absorb(v, 0);
            let t = &v["type"];
            let s = match kind(t) {
                "messageEffectTypeEmojiReaction" => Some(parse::sticker(&t["effect_animation"])),
                _ => {
                    let over = int(&t["sticker"]["full_type"]["premium_animation"]["id"]);
                    (over != 0).then(|| Sticker { file: over, format: "tgs".into(), ..parse::sticker(&t["sticker"]) })
                }
            };
            let row = MessageEffect { id, emoji: text(&v["emoji"]), premium: v["is_premium"] == true };
            lock(&me.art).effects.insert(id, (row, s.clone()));
            then(me, s);
        });
    }

    fn play_effect(&self, chat_id: i64, message_id: i64, effect: i64) {
        self.with_effect(effect, move |me, s| {
            if let Some(s) = s {
                me.when_here(s, chat_id, message_id, String::new(), true);
            }
        });
    }

    pub(super) fn effects_known(&self, v: &Value) {
        let ids = ["reaction_effect_ids", "sticker_effect_ids"].iter().flat_map(|k| v[*k].as_array().into_iter().flatten()).map(int).collect();
        lock(&self.art).effect_ids = ids;
    }

    /// A message that has just come into the open chat plays what it brought.
    pub(super) fn greet(&self, chat_id: i64, message_id: i64) {
        let Some((media, effect)) = ({
            let s = lock(&self.state);
            let m = s.messages.get(&chat_id).and_then(|l| l.get(&message_id));
            m.filter(|m| s.open == Some(chat_id) && m.time > demo::now() - 60).map(|m| (m.media.clone().filter(|_| m.body == Body::Sticker), m.effect))
        }) else { return };
        if effect != 0 {
            self.play_effect(chat_id, message_id, effect);
        } else {
            self.over_sticker(chat_id, message_id, media);
        }
    }

    /// Somebody reacted to one of the user's messages.
    pub(super) fn reacted(&self, v: &Value) {
        let (chat_id, message_id) = (int(&v["chat_id"]), int(&v["message_id"]));
        let all: Vec<(String, String, bool)> = v["unread_reactions"].as_array().into_iter().flatten().map(|r| {
            let key = parse::reaction_key(&r["type"]);
            (format!("{}/{key}", sender_id(&r["sender_id"])), key, r["is_big"] == true)
        }).collect();
        let old = {
            let names = all.iter().map(|r| r.0.clone()).collect();
            lock(&self.art).seen.insert((chat_id, message_id), names).unwrap_or_default()
        };
        let open = lock(&self.state).open == Some(chat_id);
        for (name, key, big) in all {
            if open && !old.contains(&name) {
                self.play(chat_id, message_id, &key, big);
            }
        }
    }

    /// What is on this device can still be drawn. The rest is asked for again when it is needed.
    pub(super) fn forget_art(&self) {
        let mut a = lock(&self.art);
        let (known, seen) = (std::mem::take(&mut a.known), std::mem::take(&mut a.seen));
        let s = lock(&self.state);
        let known = known.into_iter().filter(|(_, one)| s.files.get(&one.file).is_some_and(|f| f.path.is_some())).collect();
        *a = Art { known, seen, ..Default::default() };
    }

    pub(super) fn load_emoji_shelf(&self) {
        self.call(json!({"@type": "getInstalledStickerSets", "sticker_type": {"@type": "stickerTypeCustomEmoji"}}), |me, v| {
            if kind(v) == "error" {
                return;
            }
            let ids: Vec<i64> = {
                let mut s = lock(&me.state);
                let mut old = std::mem::take(&mut s.emoji_sets);
                s.emoji_sets = v["sets"].as_array().into_iter().flatten().map(|v| {
                    let id = int(&v["id"]);
                    let known = old.iter_mut().find(|o| o.id == id).map(|o| std::mem::take(&mut o.stickers));
                    StickerSet { stickers: known.unwrap_or_default(), installed: true, ..stickers::pack(v) }
                }).collect();
                s.emoji_sets.iter().filter(|s| s.stickers.is_empty()).map(|s| s.id).collect()
            };
            me.emit(Change::Stickers);
            for id in ids {
                me.call(json!({"@type": "getStickerSet", "set_id": id.to_string()}), move |me, v| {
                    me.absorb(v, 0);
                    let list = sticker_list(v);
                    lock(&me.art).known.extend(list.iter().map(|s| (s.custom.to_string(), s.clone())));
                    if let Some(set) = lock(&me.state).emoji_sets.iter_mut().find(|s| s.id == id) {
                        set.stickers = list;
                    }
                    me.emit(Change::Stickers);
                });
            }
        });
    }

    /// The custom emoji a message has already, so editing its text does not lose them.
    pub(super) fn old_emoji(&self, chat_id: i64, message_id: i64) -> Vec<CustomEmoji> {
        let s = lock(&self.state);
        let Some(m) = s.messages.get(&chat_id).and_then(|l| l.get(&message_id)) else { return vec![] };
        let words: Vec<u16> = m.text.encode_utf16().collect();
        m.spans.iter().filter_map(|p| match p.mark {
            Mark::Emoji { id } => Some(CustomEmoji { emoji: String::from_utf16_lossy(words.get(p.start as usize..p.end as usize)?), id }),
            _ => None,
        }).collect()
    }
}
