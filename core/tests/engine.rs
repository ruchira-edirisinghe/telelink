//! Drives the whole engine through a stand-in for TDLib.

use telelink_core::supervisor::Network;
use telelink_core::*;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Fake {
    clients: Arc<AtomicI32>,
    sent: Arc<Mutex<Vec<(i32, Value)>>>,
    updates: Mutex<Receiver<Value>>,
}

impl Transport for Fake {
    fn new_client(&self) -> i32 {
        self.clients.fetch_add(1, Ordering::SeqCst) + 1
    }
    fn send(&self, client: i32, request: &Value) {
        self.sent.lock().unwrap().push((client, request.clone()));
    }
    fn receive(&self, seconds: f64) -> Option<Value> {
        self.updates.lock().unwrap().recv_timeout(Duration::from_secs_f64(seconds.min(0.02))).ok()
    }
}

struct Quiet;
impl Listener for Quiet {
    fn changed(&self, _: Change) {}
}

struct Rig {
    engine: Arc<Engine>,
    sent: Arc<Mutex<Vec<(i32, Value)>>>,
    clients: Arc<AtomicI32>,
    push: Sender<Value>,
}

impl Rig {
    fn new() -> Self {
        let (push, updates) = channel();
        let (sent, clients) = (Arc::default(), Arc::<AtomicI32>::default());
        let config = Config {
            demo: false,
            api_id: 1,
            api_hash: "x".into(),
            data_dir: "d".into(),
            account: 0,
            key: String::new(),
            tdlib_path: String::new(),
            device: "t".into(),
            system: "t".into(),
            version: "t".into(),
        };
        let fake = Fake { clients: clients.clone(), sent: Arc::clone(&sent), updates: Mutex::new(updates) };
        Self { engine: Engine::with(config, Arc::new(Quiet), Some(Box::new(fake))), sent, clients, push }
    }
    fn push(&self, client: i32, mut v: Value) {
        v["@client_id"] = client.into();
        self.push.send(v).unwrap();
    }
    fn until(&self, secs: u64, what: &str, mut ok: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(secs);
        while !ok() {
            assert!(Instant::now() < end, "timed out waiting for: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn count(&self, kind: &str) -> usize {
        self.sent.lock().unwrap().iter().filter(|(_, v)| v["@type"] == kind).count()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.engine.shut_down();
    }
}

fn auth(state: &str) -> Value {
    json!({"@type": "updateAuthorizationState", "authorization_state": {"@type": state}})
}

fn chat(id: i64, title: &str, order: &str, unread: i32, t: Value) -> Value {
    json!({"@type": "updateNewChat", "chat": {
        "id": id, "title": title, "type": t, "unread_count": unread,
        "positions": [{"list": {"@type": "chatListMain"}, "order": order, "is_pinned": false}],
        "notification_settings": {"mute_for": 0}
    }})
}

#[test]
fn logs_in_step_by_step() {
    let r = Rig::new();
    r.push(1, auth("authorizationStateWaitTdlibParameters"));
    r.until(2, "parameters", || r.count("setTdlibParameters") == 1);
    r.push(1, auth("authorizationStateWaitPhoneNumber"));
    r.until(2, "phone step", || r.engine.login() == Login::Phone);
    r.engine.send_phone("+94000000000".into());
    r.push(1, json!({"@type": "updateAuthorizationState", "authorization_state": {
        "@type": "authorizationStateWaitCode", "code_info": {"type": {"@type": "authenticationCodeTypeTelegramMessage"}}}}));
    r.until(2, "code step", || matches!(r.engine.login(), Login::Code { sent_to } if sent_to.contains("Telegram Web")));
    r.push(1, auth("authorizationStateReady"));
    r.until(2, "chats asked for", || r.engine.login() == Login::Ready && r.count("loadChats") == 1);
}

#[test]
fn other_api_details_start_the_login_again() {
    let r = Rig::new();
    r.push(1, auth("authorizationStateWaitTdlibParameters"));
    r.push(1, auth("authorizationStateWaitPhoneNumber"));
    r.until(2, "phone step", || r.engine.login() == Login::Phone);
    r.engine.change_api(ApiKey { id: 77, hash: "y".into() });
    r.until(2, "close", || r.count("close") == 1);
    assert_eq!(r.engine.login(), Login::Starting);
    r.push(1, auth("authorizationStateClosed"));
    r.until(2, "a new client", || r.clients.load(Ordering::SeqCst) == 2);
    r.push(2, auth("authorizationStateWaitTdlibParameters"));
    r.until(2, "new parameters", || r.count("setTdlibParameters") == 2);
    let sent = r.sent.lock().unwrap().iter().rfind(|(_, v)| v["@type"] == "setTdlibParameters").unwrap().1.clone();
    assert_eq!((sent["api_id"].as_i64(), sent["api_hash"].as_str()), (Some(77), Some("y")));
    r.push(2, auth("authorizationStateReady"));
    r.until(2, "ready", || r.engine.login() == Login::Ready);
    r.engine.change_api(ApiKey { id: 78, hash: "z".into() });
    assert_eq!(r.count("close"), 1, "a finished login stays");
}

#[test]
fn sorts_and_filters_chats() {
    let r = Rig::new();
    let person = |id: i64| json!({"@type": "chatTypePrivate", "user_id": id});
    let channel = json!({"@type": "chatTypeSupergroup", "supergroup_id": 9, "is_channel": true});
    r.push(1, chat(1, "Old", "100", 0, person(1)));
    r.push(1, chat(2, "New", "9007199254740993", 3, person(2)));
    r.push(1, chat(3, "News", "200", 7, channel));
    r.push(1, chat(4, "Archived", "0", 1, person(4)));
    r.until(2, "three chats", || r.engine.chats(Filter::All).len() == 3);
    let titles: Vec<_> = r.engine.chats(Filter::All).into_iter().map(|c| c.title).collect();
    assert_eq!(titles, ["New", "News", "Old"]);
    assert_eq!(r.engine.chats(Filter::Channels).len(), 1);
    let up = r.engine.catch_up();
    assert_eq!((up.messages, up.first_chat), (3, Some(2)), "channels do not count towards catching up");
}

#[test]
fn a_sent_message_replaces_its_draft_copy_and_turns_read() {
    let r = Rig::new();
    let msg = |id: i64, state: Value| json!({"id": id, "chat_id": 1, "is_outgoing": true, "date": 5, "sending_state": state,
        "sender_id": {"@type": "messageSenderUser", "user_id": 1},
        "content": {"@type": "messageText", "text": {"text": "hi"}}});
    r.push(1, chat(1, "A", "1", 0, json!({"@type": "chatTypePrivate", "user_id": 2})));
    r.push(1, json!({"@type": "updateNewMessage", "message": msg(10, json!({"@type": "messageSendingStatePending"}))}));
    r.until(2, "sending", || r.engine.messages(1).first().is_some_and(|m| m.delivery == Delivery::Sending));
    r.push(1, json!({"@type": "updateMessageSendSucceeded", "message": msg(20, Value::Null), "old_message_id": 10}));
    r.until(2, "sent", || r.engine.messages(1).iter().map(|m| (m.id, m.delivery)).eq([(20, Delivery::Sent)]));
    r.push(1, json!({"@type": "updateChatReadOutbox", "chat_id": 1, "last_read_outbox_message_id": 20}));
    r.until(2, "read", || r.engine.messages(1)[0].delivery == Delivery::Read);
}

#[test]
fn a_dead_connection_restarts_the_engine_and_keeps_the_chats() {
    let r = Rig::new();
    r.push(1, auth("authorizationStateReady"));
    r.push(1, chat(1, "A", "1", 0, json!({"@type": "chatTypePrivate", "user_id": 2})));
    r.until(2, "ready", || r.engine.chats(Filter::All).len() == 1);
    r.engine.set_network(Network::Wifi);
    let start = Instant::now();
    r.engine.hurry(20);
    r.engine.set_foreground(true);
    r.push(1, json!({"@type": "updateConnectionState", "state": {"@type": "connectionStateConnecting"}}));
    r.until(4, "a second reopen", || r.count("setNetworkType") >= 2);
    assert!(start.elapsed() >= Duration::from_millis(950));
    r.until(4, "the notice", || r.engine.link_is_slow());
    r.until(14, "the engine closing", || r.count("close") == 1);
    r.push(1, auth("authorizationStateClosed"));
    r.until(2, "a new client", || r.clients.load(Ordering::SeqCst) == 2);
    r.push(2, auth("authorizationStateWaitTdlibParameters"));
    r.push(2, json!({"@type": "updateConnectionState", "state": {"@type": "connectionStateReady"}}));
    r.until(2, "connected", || r.engine.link() == Link::Ready);
    assert_eq!(r.engine.login(), Login::Ready, "the user never sees the login screen");
    assert_eq!(r.engine.chats(Filter::All).len(), 1);
    assert_eq!(r.engine.reconnects().last().unwrap().step, 3);
}

/// TDLib keeps this choice after the program has ended, and tries nothing else with it. In a network without the newer
/// addresses it never connected again.
#[test]
fn the_newer_addresses_are_only_a_try() {
    let there = std::net::UdpSocket::bind("[::]:0").and_then(|s| s.connect("[2001:67c:4e8:f002::a]:443")).is_ok();
    let r = Rig::new();
    let told = || r.sent.lock().unwrap().iter().filter(|(_, v)| v["name"] == "prefer_ipv6").map(|(_, v)| v["value"]["value"] == true).collect::<Vec<_>>();
    // Whatever was left from the last time ends with the start.
    r.push(1, auth("authorizationStateWaitTdlibParameters"));
    r.until(2, "parameters", || r.count("setTdlibParameters") == 1);
    assert_eq!(told(), [false]);
    r.push(1, auth("authorizationStateReady"));
    r.engine.set_network(Network::Wifi);
    r.engine.hurry(100);
    r.engine.set_foreground(true);
    r.push(1, json!({"@type": "updateConnectionState", "state": {"@type": "connectionStateConnecting"}}));
    r.until(4, "other addresses", || told().len() == 2);
    assert_eq!(told()[1], there);
    // Another network begins with the usual ones.
    r.engine.set_network(Network::Mobile);
    r.until(2, "a new network", || told().last() == Some(&false));
}

/// TDLib says nothing about a connection that is back in a moment. That must not count as an outage.
#[test]
fn a_good_connection_is_left_alone() {
    let r = Rig::new();
    r.push(1, auth("authorizationStateReady"));
    r.push(1, json!({"@type": "updateConnectionState", "state": {"@type": "connectionStateReady"}}));
    r.until(2, "connected", || r.engine.link() == Link::Ready);
    r.engine.hurry(200);
    r.engine.set_foreground(true);
    r.engine.set_network(Network::Wifi);
    for on in [false, true] {
        r.engine.set_foreground(on);
    }
    std::thread::sleep(Duration::from_millis(1_500));
    assert_eq!((r.count("setNetworkType"), r.count("close")), (1, 0));
    assert!(!r.engine.link_is_slow());
}

/// TDLib often answers with the newest message alone, and it may lose the ones that came during an outage.
#[test]
fn a_chat_opens_with_more_than_its_newest_message() {
    let r = Rig::new();
    let said = |id: i64| json!({"@type": "message", "id": id, "chat_id": 1, "date": id, "sender_id": {"@type": "messageSenderUser", "user_id": 2}, "content": {"@type": "messageText", "text": {"text": "x"}}});
    let asked = |from: i64| r.sent.lock().unwrap().iter().rfind(|(_, v)| v["@type"] == "getChatHistory" && v["from_message_id"] == from && v["only_local"] == false).map(|(_, v)| v.clone());
    r.push(1, auth("authorizationStateReady"));
    r.push(1, chat(1, "A", "1", 0, json!({"@type": "chatTypePrivate", "user_id": 2})));
    r.push(1, json!({"@type": "updateConnectionState", "state": {"@type": "connectionStateReady"}}));
    r.until(2, "ready", || r.engine.chats(Filter::All).len() == 1 && r.engine.link() == Link::Ready);
    r.engine.open_chat(1);
    r.until(2, "the first request", || asked(0).is_some());
    let answer = |from: i64, ids: Vec<i64>| {
        let messages: Vec<_> = ids.into_iter().map(said).collect();
        r.push(1, json!({"@type": "messages", "@extra": asked(from).unwrap()["@extra"], "messages": messages}));
    };
    answer(0, vec![900]);
    r.until(2, "older ones", || asked(900).is_some());
    answer(900, (850..900).rev().collect());
    r.until(2, "a full screen", || r.engine.messages(1).len() == 51);
    std::thread::sleep(Duration::from_millis(50));
    assert!(asked(850).is_none(), "that is enough");

    let before = r.count("getChatHistory");
    for state in ["connectionStateConnecting", "connectionStateReady"] {
        r.push(1, json!({"@type": "updateConnectionState", "state": {"@type": state}}));
    }
    r.until(2, "the gap to be filled", || r.count("getChatHistory") == before + 1);
}

/// TDLib numbers its files anew with every start, so 5 is one picture before a restart and another one after it.
#[test]
fn a_restart_never_swaps_pictures() {
    let r = Rig::new();
    let file = |id: i64, path: &str| json!({"@type": "file", "id": id, "size": 9, "local": {"path": path, "is_downloading_completed": !path.is_empty()}, "remote": {}});
    let photo = |id: i64, small: Value, big: Value| json!({"@type": "message", "id": id, "chat_id": 1, "date": 5, "sender_id": {"@type": "messageSenderUser", "user_id": 2},
        "content": {"@type": "messagePhoto", "caption": {"text": ""}, "photo": {"sizes": [
            {"type": "m", "photo": small, "width": 90, "height": 90}, {"type": "x", "photo": big, "width": 800, "height": 800}]}}});
    let shown = |id: i64| r.engine.messages(1).into_iter().find(|m| m.id == id).and_then(|m| m.media).unwrap();
    r.push(1, auth("authorizationStateReady"));
    r.push(1, chat(1, "A", "1", 0, json!({"@type": "chatTypePrivate", "user_id": 2})));
    r.until(2, "ready", || r.engine.chats(Filter::All).len() == 1);
    r.engine.open_chat(1);
    r.push(1, json!({"@type": "updateNewMessage", "message": photo(10, file(4, "a-small.jpg"), file(5, "a.jpg"))}));
    r.push(1, json!({"@type": "updateNewMessage", "message": photo(11, file(6, ""), file(7, ""))}));
    r.until(2, "two photos", || r.engine.messages(1).len() == 2);
    let old = shown(11).file;
    // The reactions and the emoji in a text have pictures too.
    let moving = |id: i64, path: &str| json!({"@type": "animatedEmoji", "sticker": {"@type": "sticker", "emoji": "❤", "width": 512, "height": 512, "format": {"@type": "stickerFormatTgs"}, "sticker": file(id, path)}});
    let art = |key: &str| r.engine.art(key.into()).and_then(|s| s.path);
    for (key, id, path) in [("❤", 8, "heart.tgs"), ("👍", 9, "")] {
        assert_eq!(art(key), None);
        r.until(2, "the question for the emoji", || r.sent.lock().unwrap().iter().any(|(_, v)| v["@type"] == "getAnimatedEmoji" && v["emoji"] == key));
        let ask = r.sent.lock().unwrap().iter().rfind(|(_, v)| v["emoji"] == key).unwrap().1.clone();
        let mut said = moving(id, path);
        said["@extra"] = ask["@extra"].clone();
        r.push(1, said);
    }
    r.until(2, "the heart", || art("❤").as_deref() == Some("heart.tgs"));

    r.engine.set_network(Network::Wifi);
    r.engine.hurry(20);
    r.engine.set_foreground(true);
    r.push(1, json!({"@type": "updateConnectionState", "state": {"@type": "connectionStateConnecting"}}));
    r.until(14, "the engine closing", || r.count("close") == 1);
    r.push(1, auth("authorizationStateClosed"));
    r.until(2, "a new client", || r.clients.load(Ordering::SeqCst) == 2);

    // The same numbers, for a sticker and something else.
    for (id, path) in [(4, "x.webp"), (5, "sticker.webp"), (6, "y.webp"), (7, "z.webp"), (8, "lucky.webp"), (9, "lucky.webp")] {
        r.push(2, json!({"@type": "updateFile", "file": file(id, path)}));
    }
    r.push(2, auth("authorizationStateReady"));
    r.until(2, "the messages again", || r.count("getMessages") == 1);
    assert_eq!(shown(10).path.as_deref(), Some("a.jpg"));
    assert_eq!(shown(10).thumb.as_deref(), Some("a-small.jpg"));
    assert_eq!((shown(11).path, shown(11).thumb), (None, None));
    assert_eq!((art("❤").as_deref(), art("👍")), (Some("heart.tgs"), None));
    let last = |kind: &str| r.sent.lock().unwrap().iter().rfind(|(_, v)| v["@type"] == kind).unwrap().1.clone();
    r.engine.download(old);
    r.until(2, "a download", || last("downloadFile")["file_id"] == 0);

    let ask = last("getMessages");
    assert_eq!(ask["message_ids"], json!([10, 11]));
    r.push(2, json!({"@type": "messages", "@extra": ask["@extra"], "messages": [photo(10, file(14, "a-small.jpg"), file(15, "a.jpg")), null, photo(11, file(16, "b-small.jpg"), file(17, ""))]}));
    r.until(2, "new numbers", || shown(11).thumb.as_deref() == Some("b-small.jpg"));
    assert_eq!(r.engine.messages(1).len(), 2);
    assert_eq!(shown(10).path.as_deref(), Some("a.jpg"));
    r.engine.download(shown(11).file);
    r.until(2, "TDLib's own number", || last("downloadFile")["file_id"] == 17);
    r.push(2, json!({"@type": "updateFile", "file": file(17, "b.jpg")}));
    r.until(2, "the photo", || shown(11).path.as_deref() == Some("b.jpg"));
}

#[test]
fn a_caption_has_the_room_telegram_gives_and_its_draft_goes_with_it() {
    let r = Rig::new();
    let words = "a".repeat(1500);
    let file = || Outgoing::File { path: "a".into(), caption: words.clone() };
    r.push(1, auth("authorizationStateReady"));
    r.push(1, chat(1, "A", "1", 0, json!({"@type": "chatTypePrivate", "user_id": 2})));
    r.push(1, json!({"@type": "updateChatDraftMessage", "chat_id": 1, "positions": [],
        "draft_message": {"@type": "draftMessage", "content": {"@type": "draftMessageContentText", "text": {"text": words}}}}));
    r.until(2, "the draft", || r.engine.draft(1) == words);
    assert!(r.engine.too_long_below(&words) && !r.engine.too_long_below(&words[..1024]));
    r.engine.send(1, file(), SendOptions::default());
    r.until(2, "a picture and a message", || r.count("sendMessage") == 2);
    r.push(1, json!({"@type": "updateOption", "name": "message_caption_length_max", "value": {"@type": "optionValueInteger", "value": "2048"}}));
    r.until(2, "Premium", || !r.engine.too_long_below(&words));
    r.engine.send(1, file(), SendOptions::default());
    r.until(2, "one message", || r.count("sendMessage") == 3);
    r.engine.keep_draft(1, String::new());
    assert_eq!(r.engine.draft(1), "");
    r.until(2, "no draft anywhere", || r.sent.lock().unwrap().iter().any(|(_, v)| v["@type"] == "setChatDraftMessage" && v["draft_message"].is_null()));
}
