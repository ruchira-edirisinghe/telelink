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
    r.engine.set_foreground(true);
    r.push(1, json!({"@type": "updateConnectionState", "state": {"@type": "connectionStateConnecting"}}));
    r.until(4, "a second reopen at 3 s", || r.count("setNetworkType") >= 2);
    assert!(start.elapsed() >= Duration::from_millis(2_900));
    assert!(r.engine.link_is_slow());
    r.until(14, "the engine closing at 12 s", || r.count("close") == 1);
    r.push(1, auth("authorizationStateClosed"));
    r.until(2, "a new client", || r.clients.load(Ordering::SeqCst) == 2);
    r.push(2, auth("authorizationStateWaitTdlibParameters"));
    r.push(2, json!({"@type": "updateConnectionState", "state": {"@type": "connectionStateReady"}}));
    r.until(2, "connected", || r.engine.link() == Link::Ready);
    assert_eq!(r.engine.login(), Login::Ready, "the user never sees the login screen");
    assert_eq!(r.engine.chats(Filter::All).len(), 1);
    assert_eq!(r.engine.reconnects().last().unwrap().step, 3);
}
