//! Loads TDLib while the app runs. Without the library the apps still open in demo mode.

use libloading::Library;
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_double, c_int};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Where requests go and updates come from. Tests replace it.
pub trait Transport: Send + Sync {
    fn new_client(&self) -> i32;
    fn send(&self, client: i32, request: &Value);
    fn receive(&self, seconds: f64) -> Option<Value>;
}

/// TDLib has one stream of updates for the whole process and allows only one thread to read it. The hub
/// reads it and hands every update to the account it belongs to, so several accounts can run side by side.
struct Hub {
    create: unsafe extern "C" fn() -> c_int,
    send: unsafe extern "C" fn(c_int, *const c_char),
    receive: unsafe extern "C" fn(c_double) -> *const c_char,
    clients: Mutex<HashMap<i32, Sender<Value>>>,
    _lib: Library,
}

static HUB: Mutex<Option<Arc<Hub>>> = Mutex::new(None);
static LEAVING: AtomicBool = AtomicBool::new(false);

/// Closes the databases of all accounts, at most for `longest`. Nothing can be asked of TDLib after it, so the
/// process has to end next, and without `exit`: that takes TDLib apart while its threads still work, and they crash.
pub fn close_all(longest: Duration) -> bool {
    let Some(hub) = HUB.lock().unwrap_or_else(PoisonError::into_inner).clone() else { return true };
    let left = || hub.clients.lock().unwrap_or_else(PoisonError::into_inner).keys().copied().collect::<Vec<_>>();
    if !LEAVING.swap(true, Ordering::SeqCst) {
        for client in left() {
            // SAFETY: a constant text, and TDLib copies it.
            unsafe { (hub.send)(client, c"{\"@type\":\"close\"}".as_ptr()) }
        }
    }
    let start = Instant::now();
    while !left().is_empty() {
        if start.elapsed() > longest {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

/// One account's connection to the hub.
pub(crate) struct TdJson {
    hub: Arc<Hub>,
    out: Sender<Value>,
    inbox: Mutex<Receiver<Value>>,
}

impl TdJson {
    pub fn load(path: &str) -> Result<Self, String> {
        let mut hub = HUB.lock().unwrap_or_else(PoisonError::into_inner);
        if hub.is_none() {
            let new = Arc::new(Hub::load(path)?);
            let run = new.clone();
            std::thread::Builder::new().name("telelink-tdlib".into()).spawn(move || run.run()).map_err(|e| e.to_string())?;
            *hub = Some(new);
        }
        let (out, inbox) = channel();
        Ok(Self { hub: hub.clone().expect("it was made above"), out, inbox: Mutex::new(inbox) })
    }
}

impl Hub {
    fn load(path: &str) -> Result<Self, String> {
        // SAFETY: the library is our own TDLib build, and these are its documented C functions.
        unsafe {
            let lib = Library::new(path).map_err(|e| e.to_string())?;
            let create = *lib.get(b"td_create_client_id\0").map_err(|e| e.to_string())?;
            let send = *lib.get(b"td_send\0").map_err(|e| e.to_string())?;
            let receive = *lib.get(b"td_receive\0").map_err(|e| e.to_string())?;
            // Only fatal errors: TDLib's normal log can contain message details.
            let execute: libloading::Symbol<unsafe extern "C" fn(*const c_char) -> *const c_char> =
                lib.get(b"td_execute\0").map_err(|e| e.to_string())?;
            execute(c"{\"@type\":\"setLogVerbosityLevel\",\"new_verbosity_level\":0}".as_ptr());
            Ok(Self { create, send, receive, clients: Mutex::default(), _lib: lib })
        }
    }

    fn run(&self) {
        loop {
            // SAFETY: only this thread calls it, as TDLib requires; the text lives until the next call.
            let update: Option<Value> = unsafe {
                let p = (self.receive)(5.0);
                if p.is_null() { None } else { serde_json::from_slice(CStr::from_ptr(p).to_bytes()).ok() }
            };
            if let Some(v) = update {
                route(&self.clients, v);
            }
        }
    }
}

fn route(clients: &Mutex<HashMap<i32, Sender<Value>>>, v: Value) {
    let Some(id) = v["@client_id"].as_i64().map(|id| id as i32) else { return };
    let closed = v["authorization_state"]["@type"] == "authorizationStateClosed";
    let mut clients = clients.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(to) = clients.get(&id) {
        // An engine that was shut down no longer listens, but its database is open until TDLib says otherwise.
        let _ = to.send(v);
    }
    if closed {
        clients.remove(&id);
    }
}

impl Transport for TdJson {
    fn new_client(&self) -> i32 {
        // A new client is silent until its first request, so nothing can arrive before it is listed.
        let id = unsafe { (self.hub.create)() };
        if !LEAVING.load(Ordering::SeqCst) {
            self.hub.clients.lock().unwrap_or_else(PoisonError::into_inner).insert(id, self.out.clone());
        }
        id
    }

    fn send(&self, client: i32, request: &Value) {
        if let Ok(text) = CString::new(request.to_string())
            && !LEAVING.load(Ordering::SeqCst)
        {
            unsafe { (self.hub.send)(client, text.as_ptr()) }
        }
    }

    fn receive(&self, seconds: f64) -> Option<Value> {
        self.inbox.lock().unwrap_or_else(PoisonError::into_inner).recv_timeout(Duration::from_secs_f64(seconds)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn updates_go_to_their_own_account() {
        let clients = Mutex::new(HashMap::new());
        let ((a, from_a), (b, from_b)) = (channel(), channel());
        clients.lock().unwrap().extend([(1, a), (2, b)]);
        route(&clients, json!({"@client_id": 2, "n": 1}));
        route(&clients, json!({"@client_id": 1, "n": 2}));
        route(&clients, json!({"@client_id": 9, "n": 3}));
        assert_eq!(from_b.try_recv().unwrap()["n"], 1);
        assert_eq!(from_a.try_recv().unwrap()["n"], 2);
        assert!(from_a.try_recv().is_err() && from_b.try_recv().is_err());
        let closed = |id| json!({"@client_id": id, "authorization_state": {"@type": "authorizationStateClosed"}});
        route(&clients, closed(2));
        assert!(from_b.try_recv().is_ok(), "the last word still arrives");
        drop(from_a);
        route(&clients, json!({"@client_id": 1}));
        assert!(clients.lock().unwrap().contains_key(&1), "nobody listens, but its database is still open");
        route(&clients, closed(1));
        assert!(clients.lock().unwrap().is_empty());
    }
}
