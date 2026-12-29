//! GIFs to send, emoji used lately, and all profile pictures of a person or group.

use super::*;
use crate::model::{Gif, GifShelf, Picture};

const RECENT: &str = "emoji-recent";
const KEPT: usize = 40;

#[uniffi::export]
impl Engine {
    pub fn gifs(&self) -> GifShelf {
        lock(&self.inner.state).gif_shelf()
    }

    /// The GIFs this account has saved. `Change::Stickers` says when they are there.
    pub fn load_gifs(&self) {
        self.inner.load_gifs();
    }

    /// Looks for GIFs with Telegram's own GIF bot, as its apps do. No words bring the popular ones.
    pub fn find_gifs(&self, words: String) {
        let words = words.trim().to_owned();
        {
            let mut s = lock(&self.inner.state);
            if s.gifs.words == words && (s.gifs.looking || !s.gifs.found.is_empty()) {
                return;
            }
            s.gifs = GifShelf { saved: std::mem::take(&mut s.gifs.saved), words: words.clone(), looking: true, ..Default::default() };
        }
        self.inner.emit(Change::Stickers);
        self.inner.find_gifs(words);
    }

    pub fn keep_gif(&self, file: i64, on: bool) {
        let what = if on { "addSavedAnimation" } else { "removeSavedAnimation" };
        self.inner.call(json!({"@type": what, "animation": {"@type": "inputFileId", "id": file}}), |me, _| me.load_gifs());
    }

    pub fn recent_emoji(&self) -> Vec<String> {
        lock(&self.inner.prefs).get(RECENT).map(|l| l.split(' ').filter(|e| !e.is_empty()).map(String::from).collect()).unwrap_or_default()
    }

    pub fn used_emoji(&self, emoji: String) {
        let mut all = self.recent_emoji();
        all.retain(|e| *e != emoji);
        all.insert(0, emoji);
        all.truncate(KEPT);
        self.inner.keep_pref(RECENT.into(), all.join(" "));
    }

    /// The pictures of a person or group, the current one first, once `load_pictures` has fetched them.
    pub fn pictures(&self, chat_id: i64) -> Vec<Picture> {
        let s = lock(&self.inner.state);
        if s.pictures.0 != chat_id {
            return vec![];
        }
        let path = |f: i64| s.files.get(&f).and_then(|f| f.path.clone());
        s.pictures.1.iter().map(|p| Picture { path: path(p.file), thumb: path(p.thumb_file), ..p.clone() }).collect()
    }

    pub fn load_pictures(&self, chat_id: i64) {
        self.inner.load_pictures(chat_id);
    }

    /// Makes one of the user's older pictures the current one again.
    pub fn use_picture(&self, id: i64) {
        self.inner.own_picture(json!({"@type": "setProfilePhoto", "is_public": false, "photo": {"@type": "inputChatPhotoPrevious", "chat_photo_id": id.to_string()}}));
    }

    pub fn remove_picture(&self, id: i64) {
        self.inner.own_picture(json!({"@type": "deleteProfilePhoto", "profile_photo_id": id.to_string()}));
    }

    pub fn set_photo(&self, path: String) {
        self.inner.own_picture(json!({
            "@type": "setProfilePhoto", "is_public": false,
            "photo": {"@type": "inputChatPhotoStatic", "photo": {"@type": "inputFileLocal", "path": path}}
        }));
    }
}

fn gif(v: &Value) -> Option<Gif> {
    let still = matches!(kind(&v["thumbnail"]["format"]), "thumbnailFormatJpeg" | "thumbnailFormatPng" | "thumbnailFormatWebp");
    Some(Gif {
        file: Some(int(&v["animation"]["id"])).filter(|id| *id != 0)?,
        path: None,
        thumb_file: if still { int(&v["thumbnail"]["file"]["id"]) } else { 0 },
        thumb: None,
        mini: parse::bytes(&v["minithumbnail"]["data"]),
        width: int(&v["width"]).max(1) as u32,
        height: int(&v["height"]).max(1) as u32,
        seconds: int(&v["duration"]).max(0) as u32,
    })
}

fn picture(photo: &Value, id: i64, date: i64) -> Option<Picture> {
    let sizes = photo["sizes"].as_array()?;
    let by_width = |v: &&Value| int(&v["width"]);
    let (large, small) = (sizes.iter().max_by_key(by_width)?, sizes.iter().filter(|v| int(&v["width"]) >= 100).min_by_key(by_width));
    Some(Picture { id, date, file: int(&large["photo"]["id"]), path: None, thumb_file: small.map_or(0, |s| int(&s["photo"]["id"])), thumb: None })
}

impl Inner {
    pub(super) fn load_gifs(&self) {
        self.call(json!({"@type": "getSavedAnimations"}), |me, v| {
            me.absorb(v, 0);
            lock(&me.state).gifs.saved = v["animations"].as_array().into_iter().flatten().filter_map(gif).collect();
            me.emit(Change::Stickers);
        });
    }

    fn find_gifs(&self, words: String) {
        self.call(json!({"@type": "getOption", "name": "animation_search_bot_username"}), move |me, v| {
            let bot = v["value"].as_str().filter(|b| !b.is_empty()).unwrap_or("gif").to_owned();
            me.call(json!({"@type": "searchPublicChat", "username": bot}), move |me, v| {
                let id = int(&v["type"]["user_id"]);
                let ask = json!({"@type": "getInlineQueryResults", "bot_user_id": id, "chat_id": lock(&me.state).me, "user_location": null, "query": words, "offset": ""});
                me.call(ask, move |me, v| {
                    me.absorb(v, 0);
                    {
                        let mut s = lock(&me.state);
                        // The user may have typed on.
                        if s.gifs.words != words {
                            return;
                        }
                        s.gifs.looking = false;
                        s.gifs.found = v["results"].as_array().into_iter().flatten().filter_map(|r| gif(&r["animation"])).collect();
                    }
                    me.emit(Change::Stickers);
                });
            });
        });
    }

    pub(super) fn load_pictures(&self, chat_id: i64) {
        let user = {
            let mut s = lock(&self.state);
            if s.pictures.0 != chat_id {
                s.pictures = (chat_id, vec![]);
            }
            if chat_id == s.me { chat_id } else { s.chats.get(&chat_id).map_or(0, |c| c.user_id) }
        };
        if user != 0 {
            return self.call(json!({"@type": "getUserProfilePhotos", "user_id": user, "offset": 0, "limit": 100}), move |me, v| {
                let all = v["photos"].as_array().into_iter().flatten();
                me.keep_pictures(chat_id, v, all.filter_map(|p| picture(p, int(&p["id"]), int(&p["added_date"]))).collect());
            });
        }
        let old = json!({"@type": "searchChatMessages", "chat_id": chat_id, "query": "", "from_message_id": 0, "offset": 0, "limit": 50, "filter": {"@type": "searchMessagesFilterChatPhoto"}});
        self.call(old, move |me, v| {
            let all: Vec<_> = v["messages"].as_array().into_iter().flatten().filter_map(|m| picture(&m["content"]["photo"], int(&m["id"]), int(&m["date"]))).collect();
            if !all.is_empty() {
                return me.keep_pictures(chat_id, v, all);
            }
            me.call(json!({"@type": "getChat", "chat_id": chat_id}), move |me, v| {
                let (big, small) = (int(&v["photo"]["big"]["id"]), int(&v["photo"]["small"]["id"]));
                // The small one stays the picture in the chat list, so only the large one belongs to this page.
                me.keep_pictures(chat_id, &v["photo"]["big"], if big == 0 { vec![] } else { vec![Picture { file: big, thumb_file: small, ..Default::default() }] });
            });
        });
    }

    fn keep_pictures(&self, chat_id: i64, from: &Value, all: Vec<Picture>) {
        self.absorb(from, PICTURE);
        {
            let mut s = lock(&self.state);
            if s.pictures.0 != chat_id {
                return;
            }
            s.pictures.1 = all;
        }
        self.emit(Change::Pictures);
    }

    fn own_picture(&self, request: Value) {
        self.call(request, |me, v| {
            if kind(v) == "error" {
                return me.emit(Change::Problem { text: explain(&text(&v["message"])) });
            }
            let id = lock(&me.state).me;
            if me.config.demo {
                let path = lock(&me.sample).picture();
                if let Some(c) = lock(&me.state).chats.get_mut(&id) {
                    c.avatar = path;
                }
                me.emit(Change::Chats);
            }
            me.load_pictures(id);
        });
    }
}
