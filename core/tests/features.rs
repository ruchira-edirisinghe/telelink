//! Media, stickers, notifications, calls and settings, through a stand-in for TDLib.

use serde_json::{Value, json};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use telelink_core::*;

type Sent = Arc<Mutex<Vec<Value>>>;

struct Fake(Sent, Mutex<Receiver<Value>>);
impl Transport for Fake {
    fn new_client(&self) -> i32 {
        1
    }
    fn send(&self, _: i32, request: &Value) {
        self.0.lock().unwrap().push(request.clone());
    }
    fn receive(&self, _: f64) -> Option<Value> {
        self.1.lock().unwrap().recv_timeout(Duration::from_millis(10)).ok()
    }
}

#[derive(Default)]
struct Log(Mutex<Vec<Change>>);
impl Listener for Log {
    fn changed(&self, c: Change) {
        self.0.lock().unwrap().push(c);
    }
}

struct Rig {
    engine: Arc<Engine>,
    sent: Sent,
    log: Arc<Log>,
    push: Sender<Value>,
}

fn config(demo: bool) -> Config {
    Config {
        demo,
        api_id: 1,
        api_hash: "x".into(),
        data_dir: String::new(),
        account: 0,
        key: "a2V5IGZvciB0aGUgdGVzdHMgb2YgdGhlIGZlYXR1cmVzIQ==".into(),
        tdlib_path: String::new(),
        device: "t".into(),
        system: "t".into(),
        version: "t".into(),
    }
}

impl Rig {
    fn new() -> Self {
        let (push, updates) = channel();
        let (sent, log) = (Sent::default(), Arc::<Log>::default());
        let fake = Fake(sent.clone(), Mutex::new(updates));
        let rig = Self { engine: Engine::with(config(false), log.clone(), Some(Box::new(fake))), sent, log, push };
        rig.push(json!({"@type": "updateUser", "user": {"id": 7, "first_name": "Asha", "last_name": ""}}));
        rig.push(json!({"@type": "updateNewChat", "chat": {"id": 7, "title": "Asha",
            "type": {"@type": "chatTypePrivate", "user_id": 7}, "positions": [{"list": {"@type": "chatListMain"}, "order": "5"}]}}));
        rig.wait("the chat", |r| r.engine.chat(7));
        rig
    }
    fn push(&self, v: Value) {
        self.push.send(v).unwrap();
    }
    fn wait<T>(&self, what: &str, get: impl Fn(&Self) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(v) = get(self) {
                return v;
            }
            assert!(Instant::now() < end, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(3));
        }
    }
    fn request(&self, kind: &str) -> Value {
        self.wait(kind, |r| r.sent.lock().unwrap().iter().rev().find(|v| v["@type"] == kind).cloned())
    }
    fn answer(&self, request: &Value, mut v: Value) {
        v["@extra"] = request["@extra"].clone();
        self.push(v);
    }
    fn change<T>(&self, what: &str, pick: impl Fn(&Change) -> Option<T>) -> T {
        self.wait(what, |r| r.log.0.lock().unwrap().iter().find_map(&pick))
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.engine.shut_down();
    }
}

fn file(id: i64, path: &str) -> Value {
    json!({"@type": "file", "id": id, "size": 100, "local": {"@type": "localFile", "path": path, "is_downloading_completed": !path.is_empty()}, "remote": {}})
}

fn photo(id: i64) -> Value {
    json!({"@type": "message", "id": id, "chat_id": 7, "sender_id": {"@type": "messageSenderUser", "user_id": 7}, "date": 5,
        "content": {"@type": "messagePhoto", "caption": {"text": "fort"}, "photo": {"sizes": [{"photo": file(40, ""), "width": 90, "height": 90}, {"photo": file(41, ""), "width": 800, "height": 600}]}}})
}

#[test]
fn photos_download_only_in_the_open_chat() {
    let r = Rig::new();
    r.push(json!({"@type": "updateNewMessage", "message": photo(1)}));
    r.wait("the message", |r| r.engine.messages(7).first().cloned());
    assert!(!r.sent.lock().unwrap().iter().any(|v| v["@type"] == "downloadFile"));

    r.engine.open_chat(7);
    r.push(json!({"@type": "updateNewMessage", "message": photo(2)}));
    r.wait("both files", |r| {
        let sent = r.sent.lock().unwrap();
        let ids: Vec<_> = sent.iter().filter(|v| v["@type"] == "downloadFile").map(|v| v["file_id"].as_i64().unwrap()).collect();
        (ids.contains(&40) && ids.contains(&41)).then_some(())
    });
    r.push(json!({"@type": "updateFile", "file": file(41, "/p.jpg")}));
    let m = r.wait("the picture", |r| r.engine.messages(7).pop().filter(|m| m.media.as_ref().unwrap().path.is_some()));
    assert_eq!((m.body, m.text.as_str(), m.media.unwrap().path.unwrap().as_str()), (Body::Photo, "fort", "/p.jpg"));
}

#[test]
fn quotes_are_looked_up() {
    let r = Rig::new();
    r.engine.open_chat(7);
    r.push(json!({"@type": "updateNewMessage", "message": {"id": 9, "chat_id": 7, "date": 5, "sender_id": {"@type": "messageSenderUser", "user_id": 7},
        "reply_to": {"@type": "messageReplyToMessage", "chat_id": 7, "message_id": 3}, "content": {"@type": "messageText", "text": {"text": "yes"}}}}));
    let q = r.request("getMessage");
    r.answer(&q, photo(3));
    let reply = r.wait("the quote", |r| r.engine.messages(7).pop()?.reply.filter(|q| !q.text.is_empty()));
    assert_eq!((reply.sender.as_str(), reply.text.as_str()), ("Asha", "fort"));
}

#[test]
fn stickers_come_from_the_account() {
    let r = Rig::new();
    r.engine.load_stickers();
    let q = r.request("getInstalledStickerSets");
    r.answer(&q, json!({"@type": "stickerSets", "sets": [{"id": "9007199254740993", "title": "Cats", "size": 1}]}));
    r.wait("the set", |r| r.engine.stickers().sets.first().cloned());
    r.engine.load_sticker_set(9007199254740993);
    let q = r.request("getStickerSet");
    assert_eq!(q["set_id"], "9007199254740993");
    r.answer(&q, json!({"@type": "stickerSet", "stickers": [{"emoji": "😺", "width": 512, "height": 512, "format": {"@type": "stickerFormatTgs"}, "sticker": file(60, "/s.tgs")}]}));
    let s = r.wait("the sticker", |r| r.engine.stickers().sets[0].stickers.first().cloned());
    assert_eq!((s.format.as_str(), s.path.as_deref()), ("tgs", Some("/s.tgs")));
    r.engine.send(7, Outgoing::Sticker { file: 60, width: 512, height: 512, emoji: s.emoji }, SendOptions { reply_to: 4, silent: true, ..Default::default() });
    let q = r.request("sendMessage");
    assert_eq!(q["input_message_content"]["sticker"]["sticker"]["id"], 60);
    assert_eq!((&q["reply_to"]["message_id"], &q["options"]["disable_notification"]), (&json!(4), &json!(true)));
}

#[test]
fn notifies_and_clears() {
    let r = Rig::new();
    r.push(json!({"@type": "updateNotificationGroup", "chat_id": 7, "total_count": 1, "notification_sound_id": "-1", "type": {"@type": "notificationGroupTypeMessages"},
        "added_notifications": [{"id": 1, "is_silent": false, "type": {"@type": "notificationTypeNewMessage", "show_preview": true, "message": photo(1)}}]}));
    let (title, text, silent) = r.change("the notification", |c| match c {
        Change::Notify { title, text, silent, .. } => Some((title.clone(), text.clone(), *silent)),
        _ => None,
    });
    assert_eq!((title.as_str(), text.as_str(), silent), ("Asha", "fort", false));
    r.push(json!({"@type": "updateNotificationGroup", "chat_id": 7, "total_count": 0, "type": {"@type": "notificationGroupTypeMessages"}}));
    r.change("the clearing", |c| matches!(c, Change::Unnotify { chat_id: 7 }).then_some(()));
}

#[test]
fn a_notification_shows_who_wrote() {
    let r = Rig::new();
    let news = |message: i64| {
        json!({"@type": "updateNotificationGroup", "chat_id": -30, "total_count": 1, "notification_sound_id": "-1", "type": {"@type": "notificationGroupTypeMessages"},
            "added_notifications": [{"id": 1, "is_silent": false, "type": {"@type": "notificationTypeNewMessage", "show_preview": true, "message": {"id": message, "chat_id": -30, "date": 5,
                "sender_id": {"@type": "messageSenderUser", "user_id": 8}, "content": {"@type": "messageText", "text": {"text": "ready"}}}}}]})
    };
    let shown = |r: &Rig, message: i64| {
        r.change("the notification", |c| match c {
            Change::Notify { message_id, photo, face, .. } if *message_id == message => Some((photo.clone(), face.clone())),
            _ => None,
        })
    };
    r.push(json!({"@type": "updateUser", "user": {"id": 8, "first_name": "Kasun", "last_name": "", "profile_photo": {"small": file(80, "")}}}));
    r.push(json!({"@type": "updateNewChat", "chat": {"id": -30, "title": "Team", "photo": {"small": file(90, "/team.jpg")}, "type": {"@type": "chatTypeBasicGroup", "basic_group_id": 30},
        "positions": [{"list": {"@type": "chatListMain"}, "order": "5"}]}}));
    r.wait("the group", |r| r.engine.chat(-30)?.avatar);
    // The group's picture is here, that of who wrote is not. The notification comes at once, and the picture later.
    r.push(news(1));
    assert_eq!(shown(&r, 1), (Some("/team.jpg".into()), None));
    r.push(json!({"@type": "updateFile", "file": file(80, "/kasun.jpg")}));
    let late = r.change("the picture", |c| if let Change::NotifyPhoto { chat_id, message_id, photo, face } = c { Some((*chat_id, *message_id, photo.clone(), face.clone())) } else { None });
    assert_eq!(late, (-30, 1, Some("/team.jpg".into()), Some("/kasun.jpg".into())));
    r.push(news(2));
    assert_eq!(shown(&r, 2), (Some("/team.jpg".into()), Some("/kasun.jpg".into())));
    // A locked chat keeps to itself who is in it.
    r.engine.lock_chat(-30, true);
    r.push(news(3));
    assert_eq!(shown(&r, 3), (None, None));
}

#[test]
fn an_incoming_call_rings_and_ends() {
    let r = Rig::new();
    let call = |state: Value| json!({"@type": "updateCall", "call": {"id": 3, "user_id": 7, "is_outgoing": false, "is_video": true, "state": state}});
    r.push(call(json!({"@type": "callStatePending", "is_created": true, "is_received": true})));
    let c = r.wait("the call", |r| r.engine.live_call());
    assert_eq!((c.name.as_str(), c.video, c.stage), ("Asha", true, CallStage::Incoming));
    r.push(json!({"@type": "updateNewCallSignalingData", "call_id": 3, "data": "AQI="}));
    let data = r.change("the signal", |c| match c {
        Change::CallSignal { data, .. } => Some(data.clone()),
        _ => None,
    });
    assert_eq!(data, [1, 2]);
    r.push(call(json!({"@type": "callStateDiscarded", "reason": {"@type": "callDiscardReasonDeclined"}})));
    r.wait("the end", |r| r.engine.live_call().filter(|c| c.stage == CallStage::Ended { reason: "Declined".into() }));
}

#[test]
fn a_failed_setting_says_why_and_reads_again() {
    let r = Rig::new();
    r.engine.set_setting("profile".into(), "username".into(), vec!["@asha".into()]);
    let q = r.request("setUsername");
    assert_eq!(q["username"], "asha");
    r.answer(&q, json!({"@type": "error", "code": 400, "message": "USERNAME_OCCUPIED"}));
    r.change("the reason", |c| matches!(c, Change::Problem { text } if text.contains("already uses")).then_some(()));
    r.request("getUserFullInfo");
}

#[test]
fn sample_settings_can_be_changed() {
    let e = Engine::with(config(true), Arc::<Log>::default(), None);
    e.open_settings("visible".into());
    let selected = |e: &Engine| {
        let rows: Vec<_> = e.settings_page("visible".into()).sections.into_iter().flat_map(|s| s.rows).collect();
        match &rows.iter().find(|r| r.id == "privacy/calls").unwrap().kind {
            RowKind::Choice { selected, .. } => selected.clone(),
            _ => panic!("not a choice"),
        }
    };
    assert_eq!(selected(&e), "contacts");
    e.set_setting("visible".into(), "privacy/calls".into(), vec!["none".into()]);
    assert_eq!(selected(&e), "none");
    e.set_setting("look".into(), "pref/theme".into(), vec!["orchid".into()]);
    assert_eq!(e.pref("theme".into()), "orchid");
}

#[test]
fn shared_media_lists_older_pages_and_fetches_pictures() {
    let r = Rig::new();
    r.engine.load_shared(7, Shared::PhotosAndVideos, false);
    let q = r.request("searchChatMessages");
    assert_eq!((&q["filter"]["@type"], &q["from_message_id"]), (&json!("searchMessagesFilterPhotoAndVideo"), &json!(0)));
    r.answer(&q, json!({"@type": "foundChatMessages", "messages": [photo(9), photo(8)]}));
    r.wait("two pictures", |r| (r.engine.shared().len() == 2).then_some(()));
    assert_eq!(r.engine.shared()[0].id, 9);
    assert_eq!(r.request("downloadFile")["file_id"], 41);
    r.engine.load_shared(7, Shared::PhotosAndVideos, true);
    r.wait("the next page", |r| (r.request("searchChatMessages")["from_message_id"] == 8).then_some(()));
    r.push(json!({"@type": "updateFile", "file": file(41, "/p.jpg")}));
    r.wait("the file", |r| r.engine.shared()[0].media.as_ref()?.path.clone());
}

#[test]
fn wallpapers_follow_the_chat_then_the_default() {
    let r = Rig::new();
    let place = |p: &str| r.engine.wallpaper(p.into());
    assert_eq!((place("7").id.as_str(), place("home").id.as_str()), ("theme", ""));
    r.engine.load_wallpapers();
    let q = r.request("getInstalledBackgrounds");
    r.answer(&q, json!({"@type": "backgrounds", "backgrounds": [
        {"id": "50", "type": {"@type": "backgroundTypeWallpaper"}, "document": {"document": file(70, "")}},
        {"id": "51", "type": {"@type": "backgroundTypeFill", "fill": {"@type": "backgroundFillFreeformGradient", "colors": [1, 2, 3]}}}]}));
    r.wait("the list", |r| (r.engine.wallpapers().len() == 2).then_some(()));
    r.engine.set_wallpaper(String::new(), "tg:51".into());
    assert_eq!((place("7").colors, place("home").id.as_str()), (vec![1, 2, 3], ""));
    // Set for this chat in another Telegram app.
    r.push(json!({"@type": "updateChatBackground", "chat_id": 7, "background": {"background":
        {"id": "9", "type": {"@type": "backgroundTypeFill", "fill": {"@type": "backgroundFillSolid", "color": 5}}}}}));
    r.wait("the chat's own", |r| (r.engine.wallpaper("7".into()).colors == [5]).then_some(()));
    assert_eq!(place("8").id, "tg:51");
    r.engine.set_wallpaper("7".into(), "tg:50".into());
    assert_eq!(place("7").id, "tg:50");
    assert_eq!(r.request("downloadFile")["file_id"], 70);
    r.engine.set_wallpaper("7".into(), String::new());
    assert_eq!(place("7").colors, [5]);
}

#[test]
fn encrypted_chats_wait_for_the_other_side() {
    let r = Rig::new();
    r.engine.start_secret(7);
    let q = r.request("createNewSecretChat");
    r.push(json!({"@type": "updateNewChat", "chat": {"id": -77, "title": "Asha", "type": {"@type": "chatTypeSecret", "secret_chat_id": 4, "user_id": 7}}}));
    r.answer(&q, json!({"@type": "chat", "id": -77}));
    r.change("opening", |c| matches!(c, Change::Opened { chat_id: -77 }).then_some(()));
    let c = r.engine.chat(-77).unwrap();
    assert_eq!((c.secret, c.can_send, c.protected), (Some(Secret::Pending), false, true));
    r.push(json!({"@type": "updateSecretChat", "secret_chat": {"id": 4, "user_id": 7, "state": {"@type": "secretChatStateReady"}}}));
    r.wait("the key", |r| r.engine.chat(-77).filter(|c| c.can_send));
    r.engine.set_timer(-77, 60);
    assert_eq!(r.request("setChatMessageAutoDeleteTime")["message_auto_delete_time"], 60);
    r.push(json!({"@type": "updateChatMessageAutoDeleteTime", "chat_id": -77, "message_auto_delete_time": 60}));
    r.wait("the timer", |r| r.engine.chat(-77).filter(|c| c.timer == 60));
    r.engine.close_secret(-77);
    assert_eq!(r.request("closeSecretChat")["secret_chat_id"], 4);
}

#[test]
fn catch_up_follows_the_rules() {
    let e = Engine::with(config(true), Arc::<Log>::default(), None);
    let ids = |e: &Engine| e.chats(Filter::CatchUp).iter().map(|c| c.id).collect::<Vec<_>>();
    let unread = e.chats(Filter::Unread);
    let of = |k: ChatKind| unread.iter().filter(|c| c.kind == k && !c.muted).map(|c| c.id).collect::<Vec<_>>();
    let (people, channels) = (of(ChatKind::Person), of(ChatKind::Channel));
    assert!(!people.is_empty() && !channels.is_empty());
    let before = ids(&e);
    assert!(people.iter().all(|c| before.contains(c)) && channels.iter().all(|c| !before.contains(c)));
    assert_eq!(e.catch_up().names.len(), before.len());

    e.set_setting("catch-up".into(), "pref/catch-channels".into(), vec!["1".into()]);
    assert!(channels.iter().all(|c| ids(&e).contains(c)));
    // One channel is left out although channels count.
    e.set_catches(channels[0], false);
    assert!(!ids(&e).contains(&channels[0]) && !e.catches(channels[0]));
    assert_eq!(e.pref("catch-never".into()), channels[0].to_string());
    // Back in, and nothing is listed twice or for no reason.
    e.set_catches(channels[0], true);
    assert_eq!((ids(&e).contains(&channels[0]), e.pref("catch-never".into()), e.pref("catch-always".into())), (true, "".into(), "".into()));
    // One person counts although people do not.
    e.set_setting("catch-up".into(), "pref/catch-people".into(), vec!["0".into()]);
    e.set_setting("catch-up".into(), "catch/always".into(), vec![people[0].to_string()]);
    assert_eq!(ids(&e).iter().filter(|c| people.contains(c)).collect::<Vec<_>>(), [&people[0]]);
    // Leaving out goes first.
    e.set_setting("catch-up".into(), "catch/never".into(), vec![people[0].to_string()]);
    assert!(!ids(&e).contains(&people[0]));
    assert_eq!(e.settings_page("catch-up".into()).sections.len(), 3);
    e.set_setting("catch-up".into(), "pref/catch-up".into(), vec!["0".into()]);
    assert_eq!(e.settings_page("catch-up".into()).sections.len(), 1);
}

#[test]
fn tags_sort_chats_and_outlive_the_app() {
    let dir = std::env::temp_dir().join(format!("telelink-tags-{}", std::process::id()));
    let c = Config { data_dir: dir.to_string_lossy().into(), ..config(true) };
    let open = || Engine::with(c.clone(), Arc::<Log>::default(), None);
    let e = open();
    let films = e.save_tag(0, " Movies ".into(), 4);
    assert_eq!(e.save_tag(0, "movies".into(), 1), films, "the same name twice is one tag");
    e.tag_chats(vec![7, 9], films, true);
    e.tag_chats(vec![9], films, false);
    let ids = |e: &Engine, id| e.chats(Filter::Tag { id }).iter().map(|c| c.id).collect::<Vec<_>>();
    assert_eq!(ids(&e, films), [7]);
    e.save_tag(films, "Films".into(), 5);
    let work = Engine::with(Config { account: 1, ..c.clone() }, Arc::<Log>::default(), None);
    assert!(ids(&work, films).is_empty(), "accounts have their own tags");
    work.set_pref("theme".into(), "rose".into());
    work.set_wallpaper("7".into(), "dots".into());
    assert_eq!((e.pref("theme".into()), e.picked_wallpaper("7".into())), ("rose".into(), "".into()), "and share the looks");
    drop((e, work));
    let e = open();
    assert_eq!((ids(&e, films), e.pref("theme".into())), (vec![7], "rose".into()));
    assert_eq!(e.chat(7).unwrap().tags, [Tag { id: films, name: "Films".into(), color: 5 }]);
    e.remove_tag(films);
    assert!(e.chat(7).unwrap().tags.is_empty() && ids(&e, films).is_empty());
    assert_eq!(ids(&e, 1), [2, 6], "other tags stay");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn view_once_pictures_are_marked() {
    let r = Rig::new();
    let mut m = photo(9);
    m["self_destruct_type"] = json!({"@type": "messageSelfDestructTypeImmediately"});
    r.push(json!({"@type": "updateNewMessage", "message": m}));
    assert!(r.wait("the message", |r| r.engine.messages(7).into_iter().find(|m| m.id == 9)).once);
}

#[test]
fn likely_spam_is_marked_until_the_person_is_saved() {
    let rig = Rig::new();
    let user = |contact: bool| json!({"@type": "updateUser", "user": {"id": 70, "first_name": "Eve", "last_name": "", "is_contact": contact}});
    let bar = json!({"@type": "chatActionBarReportAddBlock", "can_unarchive": false, "account_info": null});
    let says = |t: &str| json!({"@type": "message", "id": 5, "chat_id": 70, "is_outgoing": false, "date": 100,
        "sender_id": {"@type": "messageSenderUser", "user_id": 70}, "content": {"@type": "messageText", "text": {"text": t}}});
    let chat = |t: &str| json!({"@type": "updateNewChat", "chat": {"id": 70, "title": "Eve", "type": {"@type": "chatTypePrivate", "user_id": 70},
        "positions": [{"list": {"@type": "chatListMain"}, "order": "9"}], "action_bar": bar, "last_message": says(t)}});
    let row = |spam: bool| {
        let end = Instant::now() + Duration::from_secs(3);
        loop {
            match rig.engine.chat(70) {
                Some(c) if c.spam == spam => return c,
                _ if Instant::now() > end => panic!("spam is not {spam}"),
                _ => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    };
    rig.push(user(false));
    rig.push(chat("Hi, it's me, Eve from school"));
    assert!(row(false).unsaved);
    rig.push(json!({"@type": "updateChatLastMessage", "chat_id": 70, "last_message": says("Earn crypto profit today"), "positions": []}));
    row(true);
    // A later harmless line does not clear it.
    rig.push(json!({"@type": "updateChatLastMessage", "chat_id": 70, "last_message": says("Hello?"), "positions": []}));
    rig.push(json!({"@type": "updateChatIsMarkedAsSpam", "chat_id": 70, "is_marked_as_spam": true}));
    std::thread::sleep(Duration::from_millis(60));
    row(true);
    // Saved: gone, whatever else speaks for it.
    rig.push(user(true));
    assert!(!row(false).unsaved);
    rig.push(user(false));
    row(true);
    // The user's own word goes before Telegram's mark, and tells Telegram so.
    rig.engine.set_spam(70, false);
    row(false);
    assert!(rig.sent.lock().unwrap().iter().any(|r| r["@type"] == "markChatAsNotSpam" && r["chat_id"] == 70));
    assert!(!rig.sent.lock().unwrap().iter().any(|r| r["@type"] == "reportChat"));
    rig.engine.set_spam(70, true);
    row(true);
    rig.engine.set_setting("privacy".into(), "pref/spam-tags".into(), vec!["0".into()]);
    row(false);
}

#[test]
fn a_sample_stranger_can_be_saved() {
    let e = Engine::with(config(true), Arc::<Log>::default(), None);
    let marked = |e: &Engine| e.chats(Filter::All).iter().filter(|c| c.spam).map(|c| c.id).collect::<Vec<_>>();
    assert_eq!(marked(&e), [14]);
    assert!(e.chat(15).unwrap().unsaved);
    e.save_contact(14, "Sophia".into(), "".into());
    assert!(marked(&e).is_empty() && !e.chat(14).unwrap().unsaved);
    assert_eq!(e.chat(14).unwrap().title, "Sophia");
}

#[derive(Default)]
struct Heard(Mutex<Vec<Findings>>);
impl Found for Heard {
    fn found(&self, f: Findings) {
        self.0.lock().unwrap().push(f);
    }
}
impl Heard {
    fn last(&self) -> Findings {
        self.0.lock().unwrap().last().cloned().unwrap_or_default()
    }
}

fn said(id: i64, chat: i64, t: &str) -> Value {
    json!({"@type": "message", "id": id, "chat_id": chat, "date": id, "sender_id": {"@type": "messageSenderUser", "user_id": 7}, "content": {"@type": "messageText", "text": {"text": t}}})
}

#[test]
fn search_answers_before_the_server_does() {
    let r = Rig::new();
    r.push(json!({"@type": "updateAuthorizationState", "authorization_state": {"@type": "authorizationStateReady"}}));
    r.wait("login", |r| (r.engine.login() == Login::Ready).then_some(()));
    r.push(json!({"@type": "updateChatLastMessage", "chat_id": 7, "last_message": said(90, 7, "bye"), "positions": []}));
    r.wait("time", |r| r.engine.chat(7).filter(|c| c.time > 0));
    r.engine.prepare_search();
    let first = r.request("getChatHistory");
    assert_eq!(first["only_local"], true);
    r.answer(&first, json!({"@type": "messages", "messages": [said(80, 7, "the old FORT gate"), said(70, 7, "lunch")]}));
    let next = r.wait("the next page", |r| r.sent.lock().unwrap().iter().find(|v| v["@type"] == "getChatHistory" && v["from_message_id"] == 70).cloned());
    r.answer(&next, json!({"@type": "messages", "messages": []}));

    let ear = Arc::<Heard>::default();
    r.engine.search("ash".into(), false, ear.clone());
    // Before a single answer from the server.
    assert_eq!(ear.last().chats.iter().map(|c| c.id).collect::<Vec<_>>(), [7]);
    r.engine.search("fort".into(), true, ear.clone());
    let f = ear.last();
    assert_eq!((f.messages.len(), f.messages[0].message_id, f.done), (1, 80, false));
    // The server adds to it, also with other forms of the word; an older search says nothing any more.
    let q = r.request("searchMessages");
    r.answer(&q, json!({"@type": "foundMessages", "messages": [said(60, 7, "all the forts")]}));
    for kind in ["searchChats", "searchChatsOnServer", "searchPublicChats"] {
        let q = r.request(kind);
        r.answer(&q, json!({"@type": "chats", "chat_ids": []}));
    }
    let f = r.wait("the end", |_| Some(ear.last()).filter(|f| f.done));
    assert_eq!(f.messages.iter().map(|m| m.message_id).collect::<Vec<_>>(), [80, 60]);
    // What the server found once is at hand the next time.
    r.engine.search("forts".into(), false, ear.clone());
    assert_eq!(ear.last().messages[0].message_id, 60);
    // Deleted messages are not found any more.
    r.push(json!({"@type": "updateNewMessage", "message": said(95, 7, "forts again")}));
    r.wait("it", |r| r.engine.messages(7).last().filter(|m| m.id == 95).cloned());
    r.push(json!({"@type": "updateDeleteMessages", "chat_id": 7, "message_ids": [95], "is_permanent": true}));
    r.wait("it to go", |r| r.engine.messages(7).iter().all(|m| m.id != 95).then_some(()));
    std::thread::sleep(Duration::from_millis(30));
    r.engine.search("forts".into(), false, ear.clone());
    assert_eq!(ear.last().messages.len(), 1);
}

#[test]
fn one_chat_is_read_to_its_beginning() {
    let r = Rig::new();
    let ear = Arc::<Heard>::default();
    r.engine.find_in_chat(7, "gate".into(), false, ear.clone());
    assert!(!ear.last().done);
    let q = r.request("getChatHistory");
    r.answer(&q, json!({"@type": "messages", "messages": [said(80, 7, "gate one"), said(70, 7, "x")]}));
    let q = r.wait("older", |r| r.sent.lock().unwrap().iter().find(|v| v["from_message_id"] == 70).cloned());
    r.answer(&q, json!({"@type": "messages", "messages": [said(9, 7, "gate two")]}));
    let q = r.wait("oldest", |r| r.sent.lock().unwrap().iter().find(|v| v["from_message_id"] == 9).cloned());
    r.answer(&q, json!({"@type": "messages", "messages": []}));
    let f = r.wait("the end", |_| Some(ear.last()).filter(|f| f.done));
    assert_eq!(f.messages.iter().map(|m| m.message_id).collect::<Vec<_>>(), [80, 9]);
    // The second time nothing has to be read.
    let asked = r.sent.lock().unwrap().len();
    r.engine.find_in_chat(7, "two".into(), false, ear.clone());
    assert_eq!((ear.last().messages.len(), ear.last().done, r.sent.lock().unwrap().len()), (1, true, asked));

    // Going to a message far back leaves no hidden gap.
    r.engine.open_chat(7);
    assert!(!r.engine.go_to(7, 9));
    let q = r.wait("the place", |r| r.sent.lock().unwrap().iter().find(|v| v["@extra"]["window"] == true).cloned());
    r.answer(&q, json!({"@type": "messages", "messages": [said(12, 7, "after"), said(9, 7, "gate two"), said(8, 7, "before")]}));
    r.wait("it", |r| (r.engine.messages(7).len() == 3).then_some(()));
    r.push(json!({"@type": "updateNewMessage", "message": said(99, 7, "new")}));
    std::thread::sleep(Duration::from_millis(40));
    assert!(r.engine.is_apart(7) && r.engine.messages(7).iter().all(|m| m.id != 99));
    r.engine.load_newer(7);
    let q = r.wait("newer", |r| r.sent.lock().unwrap().iter().find(|v| v["@extra"]["newer"] == true).cloned());
    r.answer(&q, json!({"@type": "messages", "messages": [said(99, 7, "new"), said(12, 7, "after")]}));
    r.wait("the new one", |r| r.engine.messages(7).last().filter(|m| m.id == 99).cloned());
    r.engine.load_newer(7);
    let q = r.wait("the last step", |r| r.sent.lock().unwrap().iter().find(|v| v["@extra"]["from"] == 99).cloned());
    r.answer(&q, json!({"@type": "messages", "messages": [said(99, 7, "new")]}));
    r.wait("the end of the chat", |r| (!r.engine.is_apart(7)).then_some(()));
}

#[test]
fn bots_offer_commands_and_buttons() {
    let r = Rig::new();
    r.push(json!({"@type": "updateUser", "user": {"id": 50, "first_name": "Quiz", "last_name": "", "type": {"@type": "userTypeBot"}, "usernames": {"editable_username": "", "active_usernames": ["quizbot"]}}}));
    r.push(json!({"@type": "updateNewChat", "chat": {"id": -100, "title": "Players", "type": {"@type": "chatTypeSupergroup", "supergroup_id": 100, "is_channel": false}, "positions": []}}));
    r.push(json!({"@type": "updateNewChat", "chat": {"id": 50, "title": "Quiz", "type": {"@type": "chatTypePrivate", "user_id": 50}, "positions": []}}));
    r.wait("the chats", |r| r.engine.chat(50));
    let list = json!([{"@type": "botCommand", "command": "play", "description": "Start a round"}]);

    r.engine.open_chat(-100);
    let q = r.request("getSupergroupFullInfo");
    assert_eq!(q["supergroup_id"], 100);
    r.answer(&q, json!({"@type": "supergroupFullInfo", "bot_commands": [{"bot_user_id": 50, "commands": list}]}));
    let c = r.wait("commands", |r| r.engine.commands(-100).pop());
    assert_eq!((c.text.as_str(), c.description.as_str(), c.bot.as_str()), ("/play@quizbot", "Start a round", "Quiz"));

    r.engine.open_chat(50);
    let q = r.request("getUserFullInfo");
    r.answer(&q, json!({"@type": "userFullInfo", "bot_info": {"commands": list}}));
    assert_eq!(r.wait("commands", |r| r.engine.commands(50).pop()).text, "/play");
    // They change without the chat being opened again.
    r.push(json!({"@type": "updateUserFullInfo", "user_id": 50, "user_full_info": {"@type": "userFullInfo", "bot_info": {"commands": []}}}));
    r.wait("none", |r| r.engine.commands(50).is_empty().then_some(()));

    // A bot joins a group that had none when it was opened, and one whose first answer never came.
    for (group, first) in [(-7, json!({"@type": "basicGroupFullInfo", "bot_commands": []})), (-8, json!({"@type": "error", "code": 500, "message": "no"}))] {
        r.push(json!({"@type": "updateNewChat", "chat": {"id": group, "title": "Friends", "type": {"@type": "chatTypeBasicGroup", "basic_group_id": -group}, "positions": []}}));
        r.wait("the group", |r| r.engine.chat(group));
        r.engine.open_chat(group);
        let q = r.wait("the question", |r| r.sent.lock().unwrap().iter().find(|v| v["@type"] == "getBasicGroupFullInfo" && v["basic_group_id"] == -group).cloned());
        r.answer(&q, first);
        r.push(json!({"@type": "updateBasicGroupFullInfo", "basic_group_id": -group, "basic_group_full_info": {"@type": "basicGroupFullInfo", "bot_commands": [{"bot_user_id": 50, "commands": list}]}}));
        assert_eq!(r.wait("the commands of the new bot", |r| r.engine.commands(group).pop()).text, "/play@quizbot");
    }

    let mut m = said(5, 50, "Ready?");
    m["reply_markup"] = json!({"@type": "replyMarkupInlineKeyboard", "rows": [[
        {"text": "Yes", "type": {"@type": "inlineKeyboardButtonTypeCallback", "data": "eWVz"}},
        {"text": "Rules", "type": {"@type": "inlineKeyboardButtonTypeUrl", "url": "https://example.org"}}]]});
    r.push(json!({"@type": "updateNewMessage", "message": m}));
    let row = r.wait("the buttons", |r| r.engine.messages(50).pop()).buttons.remove(0);
    r.engine.press_button(50, 5, row[0].clone());
    let q = r.request("getCallbackQueryAnswer");
    assert_eq!((q["payload"]["data"].as_str(), q["message_id"].as_i64()), (Some("eWVz"), Some(5)));
    r.answer(&q, json!({"@type": "callbackQueryAnswer", "text": "Go!", "url": ""}));
    r.change("the answer", |c| (*c == Change::Problem { text: "Go!".into() }).then_some(()));
    r.engine.press_button(50, 5, row[1].clone());
    r.change("the page", |c| matches!(c, Change::Web { url } if url == "https://example.org").then_some(()));
}

#[test]
fn a_test_call_rings_only_here() {
    let r = Rig::new();
    r.engine.set_setting("notifications".into(), "try-call".into(), vec![]);
    std::thread::sleep(Duration::from_secs(5));
    let c = r.wait("the ring", |r| r.engine.live_call());
    assert_eq!(c.stage, CallStage::Incoming);
    r.engine.end_call(c.id, 0, false);
    assert!(matches!(r.engine.live_call().unwrap().stage, CallStage::Ended { .. }));
    // Telegram hears nothing about it.
    assert!(!r.sent.lock().unwrap().iter().any(|v| v["@type"].as_str().unwrap().contains("Call")));
}

#[test]
fn a_rush_of_updates_is_told_once() {
    let r = Rig::new();
    r.log.0.lock().unwrap().clear();
    for i in 0..400 {
        r.push(json!({"@type": "updateChatTitle", "chat_id": 7, "title": format!("Asha {i}")}));
    }
    r.wait("the last name", |r| r.engine.chat(7).filter(|c| c.title == "Asha 399"));
    r.change("the news", |c| (*c == Change::Chats).then_some(()));
    std::thread::sleep(Duration::from_millis(60));
    let told = r.log.0.lock().unwrap().iter().filter(|c| **c == Change::Chats).count();
    assert!((1..=40).contains(&told), "told {told} times");
}

#[test]
fn the_first_loading_ends_and_happens_once() {
    let r = Rig::new();
    assert!(!r.engine.setup().running);
    r.push(json!({"@type": "updateChatPhoto", "chat_id": 7, "photo": {"small": file(60, "")}}));
    let ready = json!({"@type": "updateAuthorizationState", "authorization_state": {"@type": "authorizationStateReady"}});
    r.push(ready.clone());
    r.wait("the start", |r| r.engine.setup().running.then_some(()));
    let q = r.request("loadChats");
    r.answer(&q, json!({"@type": "error", "code": 404, "message": "Not Found"}));
    r.wait("the archive", |r| r.sent.lock().unwrap().iter().find(|v| v["@type"] == "loadChats" && v["chat_list"]["@type"] == "chatListArchive").cloned());
    let q = r.request("getChatHistory");
    let before = r.engine.setup().percent;
    r.answer(&q, json!({"@type": "messages", "messages": [photo(1)]}));
    r.wait("the pictures", |r| (r.engine.setup().step == "Getting pictures").then_some(()));
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(r.engine.setup().step, "Getting pictures", "it waits for the picture");
    assert!(r.engine.setup().percent >= before);
    // Read ahead, but not opened and not marked as read.
    assert_eq!(r.engine.messages(7).len(), 1);
    assert!(!r.sent.lock().unwrap().iter().any(|v| v["@type"] == "viewMessages" || v["@type"] == "openChat"));
    r.push(json!({"@type": "updateFile", "file": file(60, "/a.jpg")}));
    r.wait("the last step", |r| (r.engine.setup().step == "Almost there").then_some(()));
    let q = r.wait("the last question", |r| r.sent.lock().unwrap().iter().rev().find(|v| v["name"] == "version" && v["@extra"]["id"].is_u64()).cloned());
    r.answer(&q, json!({"@type": "optionValueString", "value": "1"}));
    r.wait("the end", |r| (!r.engine.setup().running).then_some(()));
    r.push(ready);
    std::thread::sleep(Duration::from_millis(80));
    assert!(!r.engine.setup().running, "a later start does not do it again");
}

#[test]
fn group_messages_know_who_wrote_them() {
    let r = Rig::new();
    r.push(json!({"@type": "updateNewChat", "chat": {"id": -9, "title": "Team", "type": {"@type": "chatTypeBasicGroup", "basic_group_id": 9}}}));
    r.push(json!({"@type": "updateUser", "user": {"id": 8, "first_name": "Kasun", "last_name": "", "profile_photo": {"small": file(80, "")}}}));
    r.wait("the group", |r| r.engine.chat(-9));
    r.engine.open_chat(-9);
    let q = r.request("getChatAdministrators");
    r.answer(&q, json!({"@type": "chatAdministrators", "administrators": [{"user_id": 8, "custom_title": "", "is_owner": false}]}));
    r.push(json!({"@type": "updateNewMessage", "message": {"id": 1, "chat_id": -9, "sender_id": {"@type": "messageSenderUser", "user_id": 8},
        "date": 5, "content": {"@type": "messageText", "text": {"text": "Hello"}}}}));
    r.wait("the picture is asked for", |r| r.sent.lock().unwrap().iter().any(|v| v["@type"] == "downloadFile" && v["file_id"] == 80).then_some(()));
    r.push(json!({"@type": "updateFile", "file": file(80, "/k.jpg")}));
    let m = r.wait("the face", |r| r.engine.messages(-9).pop().filter(|m| m.face.is_some() && !m.role.is_empty()));
    assert_eq!((m.sender_id, m.sender.as_str(), m.face.as_deref(), m.role.as_str()), (8, "Kasun", Some("/k.jpg"), "admin"));
}

#[test]
fn a_theme_brings_its_background() {
    let e = Engine::with(config(true), Arc::new(Log::default()), None);
    e.set_wallpaper(String::new(), "waves".into());
    e.set_theme("tg-night".into());
    // It is picked by day, and the app turns dark for it.
    let t = e.theme(e.is_dark(false, 12));
    assert!(t.colors.dark && t.id == "tg-night");
    assert_eq!((e.wallpaper("2".into()).id.as_str(), t.wallpaper.colors.len()), ("theme", 4));
    e.set_pref("mode".into(), "light".into());
    assert_eq!(e.theme(e.is_dark(false, 12)).id, "tg-day");
    e.set_theme("sent:⛄".into());
    let t = e.theme(false);
    assert!(t.telegram && !t.colors.dark && t.wallpaper.colors[0] == 0x8DC0EB);
    let names: Vec<_> = e.themes(false).into_iter().map(|t| t.name).collect();
    assert!(names[..3] == ["Telegram", "Telegram Blue", "Classic"] && names.contains(&"⛄".to_owned()) && names.contains(&"TeleLink".to_owned()));
}

#[test]
fn downloads_follow_the_single_chat() {
    let e = Engine::with(config(true), Arc::new(Log::default()), None);
    assert_eq!(e.auto_download(2), "");
    e.set_auto_download(2, "never".into());
    e.set_auto_download(6, "always".into());
    assert_eq!((e.auto_download(2).as_str(), e.auto_download(6).as_str()), ("never", "always"));
    e.set_auto_download(2, String::new());
    assert_eq!((e.auto_download(2).as_str(), e.auto_download(6).as_str()), ("", "always"));
}

fn styled(id: i64, text: &str, entities: Value) -> Value {
    json!({"@type": "message", "id": id, "chat_id": 7, "sender_id": {"@type": "messageSenderUser", "user_id": 7}, "date": 5,
        "content": {"@type": "messageText", "text": {"text": text, "entities": entities}}})
}

#[test]
fn mentions_and_styles_survive() {
    let r = Rig::new();
    let kind = |k: &str| json!({"@type": format!("textEntityType{k}")});
    r.push(json!({"@type": "updateNewMessage", "message": styled(3, "😀 @ravi see this secret", json!([
        {"offset": 3, "length": 5, "type": kind("Mention")}, {"offset": 9, "length": 3, "type": kind("Bold")}, {"offset": 18, "length": 6, "type": kind("Spoiler")},
        {"offset": 90, "length": 6, "type": kind("Bold")}, {"offset": 13, "length": 4, "type": {"@type": "textEntityTypeTextUrl", "url": "javascript:alert(1)"}}
    ]))}));
    let m = r.wait("the message", |r| r.engine.messages(7).pop());
    let marks: Vec<_> = m.spans.iter().map(|s| (s.start, s.end, s.mark.clone())).collect();
    assert_eq!(marks, [(3, 8, Mark::Name { name: "ravi".into() }), (9, 12, Mark::Bold), (18, 24, Mark::Spoiler)], "bad places and unsafe links are left out");
    assert_eq!(r.engine.editable(7, 3), "😀 @ravi **see** this ||secret||");

    r.push(json!({"@type": "updateChatLastMessage", "chat_id": 7, "last_message": styled(3, "a secret", json!([{"offset": 2, "length": 6, "type": kind("Spoiler")}])), "positions": []}));
    let row = r.wait("the list", |r| r.engine.chat(7).filter(|c| c.preview.starts_with("a ")));
    assert!(!row.preview.contains("secret"), "a spoiler stays covered in the list");
}

#[test]
fn a_mention_shows_the_person() {
    let r = Rig::new();
    r.engine.open_name("@Ravi".into());
    let q = r.request("searchPublicChat");
    assert_eq!(q["username"], "Ravi");
    r.answer(&q, json!({"@type": "chat", "id": 12, "type": {"@type": "chatTypePrivate", "user_id": 12}}));
    assert_eq!(r.change("the card", |c| if let Change::Card { page } = c { Some(page.clone()) } else { None }), "person/12");
}

#[test]
fn forwards_a_hundred_at_a_time() {
    let r = Rig::new();
    r.engine.forward(7, (1..=150).rev().collect(), 9, ForwardOptions::default());
    let two = || r.request("forwardMessages")["message_ids"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect::<Vec<_>>();
    // The last one is found first.
    assert_eq!(two(), (101..=150).collect::<Vec<_>>());
    r.sent.lock().unwrap().retain(|q| q["message_ids"][0] != 101);
    assert_eq!(two(), (1..=100).collect::<Vec<_>>());
}

#[test]
fn forwards_with_or_without_a_name() {
    let r = Rig::new();
    let sent = |how: ForwardOptions| {
        r.sent.lock().unwrap().clear();
        r.engine.forward(7, vec![5, 4], 9, how);
        let q = r.request("forwardMessages");
        (q["send_copy"] == true, q["remove_caption"] == true, q["message_ids"].clone())
    };
    assert_eq!(sent(ForwardOptions::default()), (false, false, json!([4, 5])));
    assert_eq!(sent(ForwardOptions { hide_sender: true, ..Default::default() }), (true, false, json!([4, 5])));
    assert_eq!(sent(ForwardOptions { hide_caption: true, ..Default::default() }), (true, true, json!([4, 5])));
}

#[test]
fn pictures_can_be_spoilers() {
    let r = Rig::new();
    let picture = |n: u32| Outgoing::Photo { path: format!("/{n}.jpg"), caption: String::new(), width: 5, height: 5 };
    r.engine.send(7, picture(1), SendOptions { spoiler: true, vanish: -1, ..Default::default() });
    let c = r.request("sendMessage")["input_message_content"].clone();
    assert_eq!((c["has_spoiler"].clone(), c["self_destruct_type"]["@type"].clone()), (json!(true), json!("messageSelfDestructTypeImmediately")));
    r.engine.send_album(7, (0..11).map(picture).collect(), SendOptions::default());
    assert_eq!(r.request("sendMessageAlbum")["input_message_contents"].as_array().unwrap().len(), 10);
    r.engine.send(7, Outgoing::Text { text: "🎲".into() }, SendOptions::default());
    r.wait("the dice", |r| r.sent.lock().unwrap().iter().any(|v| v["input_message_content"]["@type"] == "inputMessageDice").then_some(()));
}

#[test]
fn a_topic_shows_only_its_own_messages() {
    let r = Rig::new();
    r.engine.open_chat(7);
    r.engine.open_thread(7, 4, "Design".into());
    let q = r.request("getForumTopicHistory");
    let of = |id: i64, topic: i64| {
        let mut m = styled(id, "hello", json!([]));
        m["topic_id"] = json!({"@type": "messageTopicForum", "forum_topic_id": topic});
        m
    };
    let whole = r.request("getChatHistory");
    r.answer(&whole, json!({"@type": "messages", "messages": [of(1, 1)]}));
    r.answer(&q, json!({"@type": "messages", "messages": [of(2, 4)]}));
    r.push(json!({"@type": "updateNewMessage", "message": of(3, 1)}));
    r.push(json!({"@type": "updateNewMessage", "message": of(5, 4)}));
    r.wait("the topic", |r| (r.engine.messages(7).iter().map(|m| m.id).collect::<Vec<_>>() == [2, 5]).then_some(()));
    r.engine.send_text(7, "hi".into());
    assert_eq!(r.request("sendMessage")["topic_id"]["forum_topic_id"], 4);
    r.engine.close_thread(7);
    assert!(r.engine.thread(7).is_none() && r.engine.messages(7).is_empty());
}

#[test]
fn links_open_inside_or_ask_first() {
    let r = Rig::new();
    r.engine.open_link("https://example.org/a".into(), "example.org/a".into());
    r.change("the page", |c| matches!(c, Change::Browse { url } if url == "https://example.org/a").then_some(()));
    r.engine.open_link("https://evil.example/".into(), "https://bank.example".into());
    r.change("the question", |c| matches!(c, Change::Web { url } if url.contains("evil")).then_some(()));
    r.engine.open_link("https://t.me/+abc".into(), String::new());
    let q = r.request("getInternalLinkType");
    r.answer(&q, json!({"@type": "internalLinkTypeChatInvite", "invite_link": "https://t.me/+abc"}));
    let q = r.request("checkChatInviteLink");
    r.answer(&q, json!({"@type": "chatInviteLinkInfo", "chat_id": 0, "title": "Travellers", "member_count": 12, "type": {"@type": "inviteLinkChatTypeSupergroup"}}));
    let i = r.change("the invitation", |c| if let Change::Invited { invite } = c { Some(invite.clone()) } else { None });
    assert_eq!((i.title.as_str(), i.members, i.channel), ("Travellers", 12, false));
    assert!(!r.sent.lock().unwrap().iter().any(|v| v["@type"] == "joinChatByInviteLink"), "nobody joins by a click alone");
}

#[test]
fn locked_chats_tell_nothing() {
    let r = Rig::new();
    r.engine.lock_chat(7, true);
    r.push(json!({"@type": "updateChatLastMessage", "chat_id": 7, "last_message": styled(3, "private", json!([])), "positions": []}));
    r.push(json!({"@type": "updateNotificationGroup", "type": {"@type": "notificationGroupTypeMessages"}, "chat_id": 7, "total_count": 1, "notification_sound_id": "-1",
        "added_notifications": [{"type": {"@type": "notificationTypeNewMessage", "show_preview": true, "message": styled(3, "private", json!([]))}}]}));
    let text = r.change("the notification", |c| if let Change::Notify { text, .. } = c { Some(text.clone()) } else { None });
    let row = r.engine.chat(7).unwrap();
    assert!(row.locked && row.preview == "Locked chat" && text == "New message", "{row:?} {text}");
}

#[test]
fn every_page_about_a_group_opens() {
    let e = Engine::with(config(true), Arc::<Log>::default(), None);
    let mut todo = vec!["root".to_owned(), "chat/2".into(), "chat/7".into(), "person/6/2".into(), "member/2/6".into(), "message/2/3".into(), "scheduled/2".into(), "speaker/2".into(), "requests/2".into(), "set/1".into(), "session/2".into()];
    let (mut i, mut missing) = (0, std::collections::BTreeSet::new());
    while i < todo.len() {
        e.open_settings(todo[i].clone());
        let page = e.settings_page(todo[i].clone());
        assert!(i == 0 || page.title != "Settings", "{}", todo[i]);
        for r in page.sections.into_iter().flat_map(|s| s.rows) {
            if !r.icon.is_empty() && !r.icon.starts_with("face:") && !Path::new("../assets/icons").join(format!("{}.svg", r.icon)).exists() {
                missing.insert(r.icon.clone());
            }
            if let RowKind::Link { page: to } = r.kind
                && !to.contains(':')
                && !todo.contains(&to)
            {
                todo.push(to);
            }
        }
        i += 1;
    }
    assert!(todo.len() > 60, "{}", todo.len());
    assert!(missing.is_empty(), "icons to fetch: {missing:?}");
    e.set_setting("perms/2".into(), "perms/2/can_send_polls".into(), vec!["0".into()]);
    let polls = e.settings_page("perms/2".into()).sections[0].rows.iter().find(|r| r.id.ends_with("polls")).unwrap().kind.clone();
    assert_eq!(polls, RowKind::Toggle { on: false });
}

#[test]
fn eight_chats_can_be_pinned() {
    let r = Rig::new();
    for id in 101..=110 {
        r.push(json!({"@type": "updateNewChat", "chat": {"id": id, "title": format!("Chat {id}"), "type": {"@type": "chatTypePrivate", "user_id": id}, "positions": [
            {"list": {"@type": "chatListMain"}, "order": if id <= 105 { (1i64 << 60) + id } else { id }.to_string(), "is_pinned": id <= 105}]}}));
    }
    r.wait("the chats", |r| r.engine.chat(110));
    let pin = |id: i64| {
        r.sent.lock().unwrap().clear();
        r.engine.pin_chat(id, true);
        let asked = r.wait("the request", |r| r.sent.lock().unwrap().iter().find(|v| v["@type"] == "toggleChatIsPinned").cloned());
        r.answer(&asked, json!({"@type": "error", "code": 400, "message": "The maximum number of pinned chats exceeded"}));
    };
    for id in [106, 107, 108] {
        pin(id);
        r.wait("the pin", |r| r.engine.chat(id).filter(|c| c.pinned));
    }
    pin(109);
    let text = r.change("the limit", |c| if let Change::Problem { text } = c { Some(text.clone()) } else { None });
    assert!(text.contains("up to 8"), "{text}");
    let top: Vec<i64> = r.engine.chats(Filter::All).iter().filter(|c| (101..=110).contains(&c.id)).map(|c| c.id).collect();
    assert_eq!(top, [105, 104, 103, 102, 101, 106, 107, 108, 110, 109]);
    r.sent.lock().unwrap().clear();
    r.engine.pin_chat(107, false);
    assert!(!r.engine.chat(107).unwrap().pinned && r.sent.lock().unwrap().iter().all(|v| v["@type"] != "toggleChatIsPinned"));
}

fn sticker(file_id: i64, path: &str, custom: i64) -> Value {
    json!({"@type": "sticker", "width": 512, "height": 512, "emoji": "⭐", "format": {"@type": "stickerFormatTgs"}, "sticker": file(file_id, path),
        "full_type": {"@type": "stickerFullTypeCustomEmoji", "custom_emoji_id": custom.to_string(), "needs_repainting": true}})
}

#[test]
fn emoji_have_telegrams_pictures() {
    let r = Rig::new();
    r.engine.open_chat(7);
    r.push(json!({"@type": "updateNewMessage", "message": {"id": 9, "chat_id": 7, "date": 5, "sender_id": {"@type": "messageSenderUser", "user_id": 7},
        "content": {"@type": "messageAnimatedEmoji", "emoji": "👍🏾", "animated_emoji": {"sticker": sticker(50, "/up.tgs", 0), "fitzpatrick_type": 5}}}}));
    let m = r.wait("the emoji", |r| r.engine.messages(7).pop());
    let art = m.media.unwrap();
    assert_eq!((m.body, m.text.as_str(), art.path.as_deref(), art.mime.as_str(), art.tone), (Body::Emoji, "👍🏾", Some("/up.tgs"), "tgs", 5));

    // Custom ones are asked for once each, and together when the engine finds both waiting.
    for key in ["71", "72", "71"] {
        assert_eq!(r.engine.art(key.into()), None);
    }
    let asked = |r: &Rig| -> Vec<Value> { r.sent.lock().unwrap().iter().filter(|v| v["@type"] == "getCustomEmojiStickers").cloned().collect() };
    let ids = |all: &[Value]| -> Vec<Value> { all.iter().flat_map(|q| q["custom_emoji_ids"].as_array().unwrap().clone()).collect() };
    let all = r.wait("both", |r| Some(asked(r)).filter(|all| ids(all).len() == 2));
    assert_eq!(ids(&all), ["71", "72"]);
    for q in &all {
        let found: Vec<Value> = ids(std::slice::from_ref(q)).iter().map(|id| if id == "71" { sticker(51, "/star.tgs", 71) } else { sticker(52, "", 72) }).collect();
        r.answer(q, json!({"@type": "stickers", "stickers": found}));
    }
    let star = r.wait("the star", |r| r.engine.art("71".into()));
    assert_eq!((star.path.as_deref(), star.custom, star.plain), (Some("/star.tgs"), 71, true));
    r.wait("the other file", |r| r.sent.lock().unwrap().iter().any(|v| v["@type"] == "downloadFile" && v["file_id"] == 52).then_some(()));
    assert_eq!(ids(&asked(&r)).len(), 2);
}

#[test]
fn a_tapped_emoji_bursts_out_of_its_message() {
    let r = Rig::new();
    r.engine.open_chat(7);
    r.push(json!({"@type": "updateNewMessage", "message": {"@type": "message", "id": 4, "chat_id": 7, "date": 4, "sender_id": {"@type": "messageSenderUser", "user_id": 7},
        "content": {"@type": "messageAnimatedEmoji", "emoji": "😂", "animated_emoji": {"sticker": sticker(70, "/joy.tgs", 0)}}}}));
    r.wait("the emoji", |r| r.engine.messages(7).pop());
    let burst = |at: i64| move |c: &Change| match c {
        Change::Effect { message_id, key, sticker, full: false, .. } if *message_id == at && key.is_empty() => sticker.path.clone(),
        _ => None,
    };
    r.engine.tapped(7, 4);
    let q = r.request("clickAnimatedEmojiMessage");
    r.answer(&q, sticker(71, "/haha.tgs", 0));
    assert_eq!(r.change("the user's own tap", burst(4)), "/haha.tgs");
    // The other side taps, and it plays here too.
    r.push(json!({"@type": "updateAnimatedEmojiMessageClicked", "chat_id": 7, "message_id": 5, "sticker": sticker(72, "/lol.tgs", 0)}));
    assert_eq!(r.change("their tap", burst(5)), "/lol.tgs");
}

#[test]
fn reactions_play_here_and_over_everything() {
    let r = Rig::new();
    r.engine.open_chat(7);
    r.push(json!({"@type": "updateNewMessage", "message": said(3, 7, "look")}));
    r.wait("the message", |r| r.engine.messages(7).pop());
    r.engine.react(7, 3, "🎉".into(), true, true);
    assert_eq!(r.request("addMessageReaction")["is_big"], true);
    let q = r.request("getEmojiReaction");
    r.answer(&q, json!({"@type": "emojiReaction", "around_animation": sticker(60, "/round.tgs", 0), "effect_animation": sticker(61, "", 0)}));
    let play = |full: bool| move |c: &Change| match c {
        Change::Effect { message_id: 3, sticker, full: f, .. } if *f == full => sticker.path.clone(),
        _ => None,
    };
    assert_eq!(r.change("the small one", play(false)), "/round.tgs");
    // The large one waits for its file.
    assert_eq!(r.log.0.lock().unwrap().iter().find_map(play(true)), None);
    r.push(json!({"@type": "updateFile", "file": file(61, "/all.tgs")}));
    assert_eq!(r.change("the large one", play(true)), "/all.tgs");

    // Somebody else's reaction plays once, however often Telegram repeats it.
    let news = json!({"@type": "updateMessageUnreadReactions", "chat_id": 7, "message_id": 3, "unread_reaction_count": 1,
        "unread_reactions": [{"type": {"@type": "reactionTypeEmoji", "emoji": "🎉"}, "sender_id": {"@type": "messageSenderUser", "user_id": 7}, "is_big": false}]});
    let count = |r: &Rig| r.log.0.lock().unwrap().iter().filter(|c| play(false)(c).is_some()).count();
    r.push(news.clone());
    r.wait("their reaction", |r| (count(r) == 2).then_some(()));
    r.push(news);
    r.push(json!({"@type": "updateMessageInteractionInfo", "chat_id": 7, "message_id": 3, "interaction_info": {"reactions": {"reactions": [
        {"type": {"@type": "reactionTypeCustomEmoji", "custom_emoji_id": "71"}, "total_count": 2, "is_chosen": true}, {"type": {"@type": "reactionTypePaid"}, "total_count": 5}]}}}));
    let all = r.wait("the reactions", |r| r.engine.messages(7).pop().map(|m| m.reactions).filter(|r| r.len() == 2));
    assert_eq!((all[0].key.as_str(), all[0].mine, all[1].paid), ("71", true, true));
    assert_eq!(count(&r), 2);

    r.engine.load_choices(7, 3);
    let q = r.request("getMessageAvailableReactions");
    r.answer(&q, json!({"@type": "availableReactions", "allow_custom_emoji": true, "top_reactions": [{"type": {"@type": "reactionTypeEmoji", "emoji": "❤"}}, {"type": {"@type": "reactionTypeCustomEmoji", "custom_emoji_id": "71"}, "needs_premium": true}]}));
    let choices = r.wait("the choices", |r| r.engine.choices(7, 3));
    assert_eq!((choices.keys, choices.custom), (vec!["❤".to_owned()], false));
}

#[test]
fn premium_adds_its_own_things() {
    let r = Rig::new();
    assert!(!r.engine.is_premium() && r.engine.settings_page("premium".into()).sections[0].rows.is_empty());
    r.push(json!({"@type": "user", "@extra": {"about": "me"}, "id": 5, "first_name": "Me", "is_premium": true}));
    r.wait("Premium", |r| r.engine.is_premium().then_some(()));
    let how = SendOptions { emoji: vec![CustomEmoji { emoji: "⭐".into(), id: 71 }, CustomEmoji { emoji: "⭐".into(), id: 72 }], effect: 9, ..Default::default() };
    r.engine.send(7, Outgoing::Text { text: "අද ⭐ and ⭐".into() }, how);
    let sent = r.request("sendMessage");
    let marks = &sent["input_message_content"]["text"]["entities"];
    assert_eq!((&marks[0]["offset"], &marks[1]["offset"], &marks[1]["type"]["custom_emoji_id"]), (&json!(3), &json!(9), &json!("72")));
    assert_eq!(sent["options"]["effect_id"], "9");

    r.push(json!({"@type": "updateUser", "user": {"id": 7, "first_name": "Asha", "is_premium": true, "accent_color_id": 9, "verification_status": {"is_verified": true},
        "emoji_status": {"type": {"@type": "emojiStatusTypeCustomEmoji", "custom_emoji_id": "71"}}}}));
    r.push(json!({"@type": "updateAccentColors", "colors": [{"id": 9, "built_in_accent_color_id": 2}]}));
    let c = r.wait("the badge", |r| r.engine.chat(7).filter(|c| c.verified && c.accent == 2));
    assert_eq!((c.premium, c.status), (true, 71));

    // Editing keeps the custom emoji a text has.
    r.push(json!({"@type": "updateNewMessage", "message": styled(4, "a ⭐ b", json!([{"offset": 2, "length": 1, "type": {"@type": "textEntityTypeCustomEmoji", "custom_emoji_id": "71"}}]))}));
    r.wait("the message", |r| r.engine.messages(7).iter().find(|m| m.id == 4).cloned());
    r.engine.edit_text(7, 4, "now a ⭐".into(), vec![]);
    assert_eq!(r.request("editMessageText")["input_message_content"]["text"]["entities"][0]["offset"], 6);
}

#[test]
fn login_codes_stay_hidden_in_lists() {
    let r = Rig::new();
    let code = json!({"id": 4, "chat_id": 777_000, "date": 5, "sender_id": {"@type": "messageSenderUser", "user_id": 777_000},
        "content": {"@type": "messageText", "text": {"text": "Login code: 12345. Do not give it to anyone in 2026"}}});
    r.push(json!({"@type": "updateNewChat", "chat": {"id": 777_000, "title": "Telegram", "last_message": code,
        "type": {"@type": "chatTypePrivate", "user_id": 777_000}, "positions": [{"list": {"@type": "chatListMain"}, "order": "5"}]}}));
    let c = r.wait("the chat", |r| r.engine.chat(777_000));
    assert_eq!(c.preview, "Login code: ▒▒▒▒▒. Do not give it to anyone in 2026");
    r.push(json!({"@type": "updateNotificationGroup", "chat_id": 777_000, "type": {"@type": "notificationGroupTypeMessages"}, "total_count": 1,
        "added_notifications": [{"type": {"@type": "notificationTypeNewMessage", "show_preview": true, "message": code}}]}));
    let shown = r.change("the notification", |c| if let Change::Notify { text, .. } = c { Some(text.clone()) } else { None });
    assert!(shown.contains("▒▒▒▒▒") && !shown.contains("12345"));
}

fn packed(file: i64, set: &str) -> Value {
    json!({"@type": "sticker", "set_id": set, "width": 512, "height": 512, "emoji": "⭐", "format": {"@type": "stickerFormatWebp"}, "full_type": {"@type": "stickerFullTypeRegular"},
        "sticker": {"@type": "file", "id": file, "size": 1, "local": {"path": "", "is_downloading_completed": false}}})
}

#[test]
fn stickers_are_found_by_words_and_by_pack() {
    let r = Rig::new();
    r.engine.load_all_stickers();
    let q = r.request("getStickers");
    assert_eq!((&q["query"], q["limit"].as_i64() > Some(1000)), (&json!(""), true));
    r.answer(&q, json!({"@type": "stickers", "stickers": [packed(41, "3"), packed(42, "4")]}));
    assert_eq!(r.wait("all of them", |r| Some(r.engine.all_stickers()).filter(|a| !a.is_empty())).iter().map(|s| s.set).collect::<Vec<_>>(), [3, 4]);

    r.engine.find_stickers(" https://t.me/addstickers/NightSky ".into());
    let q = r.request("searchStickerSet");
    assert_eq!(q["name"], "NightSky");
    r.answer(&q, json!({"@type": "stickerSet", "id": "4", "title": "Night sky", "is_installed": false, "stickers": [packed(42, "4"), packed(43, "4")]}));
    let found = r.wait("the pack", |r| r.engine.sticker_search().sets.pop());
    assert_eq!((found.id, found.count, found.installed), (4, 2, false));

    // Answers to words the user has replaced are dropped.
    let old = r.request("searchStickerSets");
    r.engine.find_stickers("star".into());
    r.answer(&old, json!({"@type": "stickerSets", "sets": [{"id": "4", "title": "Night sky", "size": 2}]}));
    let q = r.request("searchStickers");
    assert!(q["emojis"].as_str().unwrap().contains('⭐'));
    r.answer(&q, json!({"@type": "stickers", "stickers": [packed(43, "4")]}));
    let all = r.wait("a sticker", |r| Some(r.engine.sticker_search()).filter(|f| !f.stickers.is_empty()));
    assert!(all.sets.is_empty() && all.looking);
    r.engine.find_stickers(String::new());
    assert_eq!(r.engine.sticker_search(), StickerSearch::default());
}

#[test]
fn packs_and_favourites_change_on_the_server() {
    let r = Rig::new();
    r.engine.load_sticker_set(4);
    r.answer(&r.request("getStickerSet"), json!({"@type": "stickerSet", "id": "4", "title": "Night sky", "is_installed": false, "stickers": [packed(42, "4"), packed(43, "4")]}));
    assert_eq!(r.wait("the pack", |r| r.engine.sticker_set(4)).stickers.len(), 2);
    r.engine.add_sticker_set(4, true);
    let q = r.request("changeStickerSet");
    assert_eq!((&q["set_id"], &q["is_installed"], &q["is_archived"]), (&json!("4"), &json!(true), &json!(false)));
    r.answer(&q, json!({"@type": "ok"}));
    r.wait("it is ours", |r| r.engine.sticker_set(4).filter(|p| p.installed));
    r.engine.favourite_sticker(42, true);
    assert_eq!(r.request("addFavoriteSticker")["sticker"], json!({"@type": "inputFileId", "id": 42}));
    r.engine.forget_sticker(42);
    assert_eq!(r.request("removeRecentSticker")["is_attached"], false);
}

#[test]
fn a_sticker_with_an_old_key_goes_out_again_once() {
    let r = Rig::new();
    let failed = |why: &str| json!({"@type": "updateMessageSendFailed", "old_message_id": 8, "error": {"@type": "error", "code": 400, "message": why},
        "message": {"id": 9, "chat_id": 7, "date": 5, "is_outgoing": true, "sender_id": {"@type": "messageSenderUser", "user_id": 5}, "content": {"@type": "messageSticker", "sticker": packed(42, "4")}}});
    r.push(failed("FILE_REFERENCE_EXPIRED"));
    r.answer(&r.request("getStickerSetName"), json!({"@type": "text", "text": "NightSky"}));
    let q = r.request("searchStickerSet");
    assert_eq!(q["ignore_cache"], true);
    r.answer(&q, json!({"@type": "stickerSet", "id": "4", "stickers": []}));
    assert_eq!(r.request("resendMessages")["message_ids"], json!([9]));
    // The second time the user hears about it.
    r.push(failed("FILE_REFERENCE_EXPIRED"));
    let why = r.change("the reason", |c| if let Change::Problem { text } = c { Some(text.clone()) } else { None });
    assert!(why.starts_with("Not sent."), "{why}");
}

#[test]
fn sample_packs_can_be_added_and_sent() {
    let folder = std::env::temp_dir().join(format!("telelink-packs-{}", std::process::id()));
    let engine = Engine::with(Config { data_dir: folder.to_string_lossy().into(), ..config(true) }, Arc::<Log>::default(), None);
    engine.load_stickers();
    let until = |what: &str, ok: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs(5);
        while !ok() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    until("the first pack", &|| engine.stickers().sets.len() == 1);
    engine.load_sticker_set(2);
    until("the other pack", &|| engine.sticker_set(2).is_some_and(|p| !p.installed && p.stickers.len() == 2));
    engine.add_sticker_set(2, true);
    until("both", &|| engine.stickers().sets.len() == 2);
    engine.favourite_sticker(engine.sticker_set(2).unwrap().stickers[0].file, true);
    until("the favourite", &|| engine.stickers().favourites.len() == 1);
    let s = engine.stickers().favourites.remove(0);
    engine.send(1, Outgoing::Sticker { file: s.file, width: s.width, height: s.height, emoji: s.emoji }, SendOptions::default());
    assert!(engine.messages(1).iter().any(|m| m.body == Body::Sticker && m.media.as_ref().is_some_and(|d| d.path.is_some())));
    engine.shut_down();
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn emoji_without_a_moving_one_come_from_the_other_pack() {
    let r = Rig::new();
    let drawn = |file: i64, emoji: &str| json!({"@type": "sticker", "width": 100, "height": 100, "emoji": emoji, "format": {"@type": "stickerFormatTgs"},
        "full_type": {"@type": "stickerFullTypeCustomEmoji", "custom_emoji_id": "900"},
        "sticker": {"@type": "file", "id": file, "size": 1, "local": {"path": "/tree.tgs", "is_downloading_completed": true, "downloaded_size": 1}}});
    assert_eq!(r.engine.art("🌳".into()), None);
    let q = r.request("getAnimatedEmoji");
    r.answer(&q, json!({"@type": "error", "code": 404, "message": "Not Found"}));
    let q = r.request("searchStickerSet");
    r.answer(&q, json!({"@type": "stickerSet", "id": "8", "stickers": [drawn(61, "🌳"), drawn(62, "✈️")]}));
    let s = r.wait("the tree", |r| r.engine.art("🌳".into()));
    assert_eq!((s.file, s.custom), (61, 0));
    // The next one needs no further question about the pack.
    r.engine.art("✈".into());
    let q = r.wait("the plane", |r| Some(r.request("getAnimatedEmoji")).filter(|q| q["emoji"] == "✈"));
    r.answer(&q, json!({"@type": "error", "code": 404, "message": "Not Found"}));
    assert_eq!(r.wait("the plane", |r| r.engine.art("✈".into())).file, 62);
}

#[test]
fn hidden_words_stay_hidden() {
    use telelink_core::{Mark, Span, veiled};
    let hide = |start, end| Span { start, end, mark: Mark::Spoiler };
    // Telegram counts an emoji as two letters, and a place past the end must not hurt.
    assert_eq!(veiled("😀 it is Galle", &[hide(9, 99)]), "😀 it is ▒▒▒▒▒");
    assert_eq!(veiled("plain", &[Span { start: 0, end: 5, mark: Mark::Bold }]), "plain");
}

fn group(rig: &Rig) {
    for (id, name) in [(8, "Kasun Perera"), (9, "Dilini")] {
        rig.push(json!({"@type": "updateUser", "user": {"id": id, "first_name": name, "last_name": ""}}));
    }
    rig.push(json!({"@type": "updateNewChat", "chat": {"id": -5, "title": "Team", "type": {"@type": "chatTypeBasicGroup", "basic_group_id": 5},
        "positions": [{"list": {"@type": "chatListMain"}, "order": "9"}]}}));
    rig.wait("the group", |r| r.engine.chat(-5));
}

fn does(rig: &Rig, chat: i64, who: i64, what: &str) {
    rig.push(json!({"@type": "updateChatAction", "chat_id": chat, "sender_id": {"@type": "messageSenderUser", "user_id": who}, "action": {"@type": what}}));
}

#[test]
fn says_who_does_what_in_a_chat() {
    let rig = Rig::new();
    group(&rig);
    let line = |chat: i64, want: Option<(&str, Act)>| {
        rig.wait(&format!("{want:?}"), |r| r.engine.chat(chat).filter(|c| (c.activity.as_deref(), c.act) == (want.map(|w| w.0), want.map(|w| w.1))));
    };
    does(&rig, 7, 7, "chatActionTyping");
    line(7, Some(("typing", Act::Type)));
    does(&rig, 7, 7, "chatActionChoosingSticker");
    line(7, Some(("choosing a sticker", Act::Sticker)));
    does(&rig, 7, 7, "chatActionCancel");
    line(7, None);

    does(&rig, -5, 8, "chatActionUploadingDocument");
    line(-5, Some(("Kasun is sending a file", Act::Send)));
    // Typing goes first.
    does(&rig, -5, 7, "chatActionTyping");
    line(-5, Some(("Asha is typing", Act::Type)));
    does(&rig, -5, 8, "chatActionTyping");
    line(-5, Some(("Asha and Kasun are typing", Act::Type)));
    does(&rig, -5, 9, "chatActionTyping");
    line(-5, Some(("3 people are typing", Act::Type)));
    assert_eq!(rig.engine.busy(-5).iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Asha", "Kasun Perera", "Dilini"]);
    does(&rig, -5, 9, "chatActionCancel");
    does(&rig, -5, 7, "chatActionCancel");
    line(-5, Some(("Kasun is typing", Act::Type)));
}

#[test]
fn the_list_knows_how_far_the_last_message_got() {
    let rig = Rig::new();
    let last = |id: i64, own: bool, state: Value| {
        rig.push(json!({"@type": "updateChatLastMessage", "chat_id": 7, "positions": [], "last_message": {"id": id, "chat_id": 7, "date": 100, "is_outgoing": own,
            "sender_id": {"@type": "messageSenderUser", "user_id": 7}, "sending_state": state, "content": {"@type": "messageText", "text": {"text": "Hello"}}}}));
    };
    let is = |want: Option<Delivery>| rig.wait(&format!("{want:?}"), |r| r.engine.chat(7).filter(|c| c.sent == want && c.preview == "Hello"));
    last(20, true, json!({"@type": "messageSendingStatePending"}));
    is(Some(Delivery::Sending));
    last(21, true, Value::Null);
    is(Some(Delivery::Sent));
    rig.push(json!({"@type": "updateChatReadOutbox", "chat_id": 7, "last_read_outbox_message_id": 21}));
    is(Some(Delivery::Read));
    last(22, false, Value::Null);
    is(None);
}

#[test]
fn tells_the_others_what_the_user_does() {
    let rig = Rig::new();
    rig.engine.doing(7, Some(Act::Sticker));
    assert_eq!(rig.request("sendChatAction")["action"]["@type"], "chatActionChoosingSticker");
    rig.sent.lock().unwrap().clear();
    rig.engine.send(7, Outgoing::File { path: "x.pdf".into(), caption: String::new() }, SendOptions::default());
    assert_eq!(rig.request("sendChatAction")["action"]["@type"], "chatActionUploadingDocument");
}

#[test]
fn knows_who_has_seen_a_message() {
    let rig = Rig::new();
    group(&rig);
    rig.engine.load_seen(-5, 40);
    let asked = rig.request("getMessageViewers");
    rig.push(json!({"@type": "messageViewers", "@extra": asked["@extra"], "viewers": [{"user_id": 7, "view_date": 5}, {"user_id": 8, "view_date": 6}]}));
    let seen = rig.wait("the readers", |r| r.engine.seen(-5, 40));
    assert_eq!(seen.people.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Asha", "Kasun Perera"]);
    assert_eq!(rig.engine.seen(-5, 41), None);

    rig.engine.load_seen(7, 9);
    let asked = rig.request("getMessageReadDate");
    rig.push(json!({"@type": "messageReadDateRead", "@extra": asked["@extra"], "read_date": 77}));
    assert_eq!(rig.wait("the time", |r| r.engine.seen(7, 9)).at, 77);
}

#[test]
fn a_part_of_a_message_is_answered() {
    let r = Rig::new();
    r.push(json!({"@type": "updateNewChat", "chat": {"id": -900, "title": "Hidden", "type": {"@type": "chatTypeSecret", "secret_chat_id": 5, "user_id": 2}, "positions": []}}));
    r.wait("the secret chat", |r| r.engine.chat(-900));
    r.push(json!({"@type": "updateNewMessage", "message": {"@type": "message", "id": 4, "chat_id": 7, "date": 5, "sender_id": {"@type": "messageSenderUser", "user_id": 2},
        "content": {"@type": "messageText", "text": {"text": "Bring the red towel", "entities": [{"offset": 10, "length": 3, "type": {"@type": "textEntityTypeBold"}}]}}}}));
    let m = r.wait("the message", |r| r.engine.messages(7).into_iter().find(|m| m.id == 4));
    let how = SendOptions { reply_to: 4, quote: telelink_core::quote(&m, 6, 19), ..Default::default() };
    r.engine.send(7, Outgoing::Text { text: "Which one?".into() }, how.clone());
    let q = r.request("sendMessage");
    let part = &q["reply_to"]["quote"];
    assert_eq!((&part["text"]["text"], &part["position"]), (&json!("the red towel"), &json!(6)));
    assert_eq!((&part["text"]["entities"][0]["offset"], &part["text"]["entities"][0]["type"]["@type"]), (&json!(4), &json!("textEntityTypeBold")));
    // A secret chat would refuse it, so only the answer itself goes out.
    r.engine.send(-900, Outgoing::Text { text: "Yes".into() }, how);
    let q = r.wait("the second message", |r| r.sent.lock().unwrap().iter().find(|v| v["@type"] == "sendMessage" && v["chat_id"] == -900).cloned());
    assert_eq!((&q["reply_to"]["message_id"], &q["reply_to"]["quote"]), (&json!(4), &Value::Null));
}

#[test]
fn a_settings_file_brings_the_same_settings_to_another_device() {
    let (here, there) = (Rig::new(), Rig::new());
    let set = |r: &Rig, name: &str, value: &str| r.engine.set_pref(name.into(), value.into());
    for (name, value) in [("text", "115"), ("mode", "hours"), ("night-hours", "22-8"), ("get-photos-groups", "0"), ("heart", "🔥"), ("markdown", "0"), ("quick", r#"["On my way","Same"]"#)] {
        set(&here, name, value);
    }
    let theme = here.engine.themes(true).last().unwrap().id.clone();
    here.engine.set_theme(theme.clone());
    set(&here, "mode", "hours");
    // What protects a device, what only it has, and what is about chats stays behind.
    for (name, value) in [("app-lock", "1"), ("no-capture", "1"), ("get-always", "42"), ("enter", "0"), ("wall/tg:1", "secret"), ("wallpaper", "file:C:/me.jpg")] {
        set(&here, name, value);
    }
    let file = here.engine.settings_file();
    for word in ["app-lock", "no-capture", "get-always", "enter", "secret", "me.jpg"] {
        assert!(!file.contains(word), "{word} in {file}");
    }

    set(&there, "app-lock", "1");
    set(&there, "wallpaper", "file:/mine.jpg");
    set(&there, "quick", r#"["Mine","Same"]"#);
    assert_eq!(there.engine.use_settings_file(file.clone()), Carried { good: true, said: "TeleLink now has the settings from the file".into() });
    let get = |name: &str| there.engine.pref(name.into());
    for (name, value) in [("text", "115"), ("mode", "hours"), ("night-hours", "22-8"), ("get-photos-groups", "0"), ("heart", "🔥"), ("markdown", "0"), ("theme", &theme), ("app-lock", "1"), ("wallpaper", "file:/mine.jpg")] {
        assert_eq!(get(name), value, "{name}");
    }
    assert_eq!(there.engine.quick_replies(), ["Mine", "Same", "On my way"]);
    // A second time changes nothing.
    there.engine.use_settings_file(file);
    assert_eq!(there.engine.quick_replies().len(), 3);
}

#[test]
fn a_settings_file_from_a_stranger_can_not_do_harm() {
    let r = Rig::new();
    let get = |name: &str| r.engine.pref(name.into());
    for bad in ["", "no", "[]", r#"{"settings":{"text":"115"}}"#, r#"{"kind":"TeleLink settings"}"#, &"x".repeat(1 << 20)] {
        let done = r.engine.use_settings_file(bad.into());
        assert!(!done.good && done.said.ends_with("Nothing was changed."), "{}", &bad[..bad.len().min(40)]);
    }
    r.engine.set_pref("app-lock".into(), "1".into());
    let said = r.engine.use_settings_file(
        json!({"kind": "TeleLink settings", "settings": {
            "app-lock": "0", "text": "9999", "theme": "none", "wallpaper": "file:/etc/passwd", "update-file": "https://example.org/x.exe", "clock": 24, "font": "inter", "quick": ["", 5]
        }})
        .to_string(),
    );
    assert_eq!(said.said, "TeleLink now has the settings from the file, except 6 it does not know");
    assert_eq!([get("app-lock"), get("text"), get("theme"), get("wallpaper"), get("clock"), get("font")], ["1", "100", "lagoon", "theme", "12", "inter"]);
    assert!(r.engine.quick_replies().is_empty() && r.engine.update().is_none());
}

#[test]
fn a_settings_file_counts_before_the_first_start_too() {
    let here = Rig::new();
    here.engine.set_pref("text".into(), "115".into());
    here.engine.set_pref("theme-wanted".into(), "sent:\u{1F3E0}".into());
    let file = here.engine.settings_file();

    let folder = std::env::temp_dir().join(format!("telelink-carry-{}", std::process::id()));
    let c = Config { data_dir: folder.to_string_lossy().into_owned(), ..config(false) };
    assert!(!use_settings_file_first(c.data_dir.clone(), c.key.clone(), "a film".into()).good);
    assert!(use_settings_file_first(c.data_dir.clone(), c.key.clone(), file).good);
    // It is kept as unreadable as all settings.
    assert!(std::fs::read_dir(&folder).unwrap().flatten().all(|f| !String::from_utf8_lossy(&std::fs::read(f.path()).unwrap()).contains("115")));

    let (push, updates) = channel();
    let engine = Engine::with(c, Arc::<Log>::default(), Some(Box::new(Fake(Sent::default(), Mutex::new(updates)))));
    assert_eq!([engine.pref("text".into()), engine.pref("theme".into())], ["115", "lagoon"]);
    // Telegram's own theme waits until Telegram has sent it.
    push.send(json!({"@type": "updateEmojiChatThemes", "@client_id": 1, "chat_themes": [{"@type": "emojiChatTheme", "name": "\u{1F3E0}"}]})).unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    while engine.pref("theme".into()) != "sent:\u{1F3E0}" && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(engine.pref("theme".into()), "sent:\u{1F3E0}");
    drop(engine);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_assistants_travel_only_behind_a_password() {
    let (here, there) = (Rig::new(), Rig::new());
    let with = |a: &str, b: &str| here.engine.settings_file_with("sk-ant-secret and the rules".into(), a.into(), b.into());
    for easy in ["short", "123456789012", "aaaaaaaaaaaaaa", "long enoug"] {
        assert!(!with(easy, easy).good, "{easy}");
    }
    assert!(!with("long enough one", "long enough on").good);
    // What could not be read again is not saved either.
    assert!(!here.engine.settings_file_with("a".repeat(200_000), "long enough one".into(), "long enough one".into()).good);
    let file = with("long enough one", " long enough one").said;
    assert!(!file.contains("sk-ant") && !here.engine.settings_file().contains("assistants"));
    let one_more = |r: &Rig| r.engine.settings_page("carry".into()).sections[0].title == "One more step";

    assert!(!there.engine.assistants_wait() && !one_more(&there));
    assert!(there.engine.use_settings_file(file.clone()).said.contains("password"));
    assert!(there.engine.assistants_wait() && one_more(&there));
    // What waits is not passed on, and a wrong password leaves it waiting.
    assert!(!there.engine.settings_file().contains("assistants"));
    assert_eq!(there.engine.open_assistants("long enough onee".into()), None);
    assert_eq!(there.engine.open_assistants("long enough one ".into()).as_deref(), Some("sk-ant-secret and the rules"));
    there.engine.forget_assistants();
    assert!(!there.engine.assistants_wait() && !one_more(&there) && there.engine.open_assistants("long enough one".into()).is_none());

    // Nothing in a damaged file, or one that wants to keep the app busy, opens or crashes.
    let mut v: Value = serde_json::from_str(&file).unwrap();
    let locked = v["assistants"].as_str().unwrap().to_owned();
    let body = locked.split_once('.').unwrap().1;
    for bad in ["x".into(), "1.".into(), "1.AAAA".into(), format!("4294967295.{body}"), format!("0.{body}"), format!("7.{body}"), format!("{}A", &locked[..locked.len() - 1])] {
        v["assistants"] = bad.into();
        assert!(there.engine.use_settings_file(v.to_string()).good);
        assert_eq!(there.engine.open_assistants("long enough one".into()), None);
    }
}
