//! The way from an assistant to the app. The assistant starts `telelink mcp`, a small go-between that
//! speaks MCP on its standard input and output and talks to the running app over this PC's own network.
//! Both sides prove that they read the same secret file, which only the user's own programs can open.

use crate::service::{Service, desk_session};
use crate::text::field;
use crate::tools;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::Duration;

const HELLO: &str = "telelink-1";
const LONGEST: u64 = 4 << 20;
const AT_ONCE: usize = 16;
const CONNECTIONS: usize = 64;
const NOT_OPEN: &str = "TeleLink is not open, or AI assistants are switched off in its settings. Ask the user to open it.";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn random() -> String {
    let mut raw = [0; 32];
    getrandom::fill(&mut raw).expect("the system gives random numbers");
    hex(&raw)
}

fn hex(raw: &[u8]) -> String {
    raw.iter().map(|b| format!("{b:02x}")).collect()
}

/// Shows that one side knows the secret, without saying it. Every part has a fixed length.
fn proof(secret: &str, side: &str, a: &str, b: &str) -> String {
    let inner = Sha256::new().chain_update(secret).chain_update(side).chain_update(a).chain_update(b).finalize();
    hex(&Sha256::new().chain_update(secret).chain_update(inner).finalize())
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |all, (x, y)| all | (x ^ y)) == 0
}

/// Reads one line. Nothing means the other side is gone, or `stop` was set.
fn line(from: &mut BufReader<TcpStream>, stop: &dyn Fn() -> bool) -> Option<String> {
    let mut buf = Vec::new();
    loop {
        match from.by_ref().take(LONGEST - buf.len() as u64).read_until(b'\n', &mut buf) {
            Ok(_) if buf.ends_with(b"\n") => return String::from_utf8(buf).ok().map(|s| s.trim_end().to_owned()),
            Ok(_) => return None,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) && !stop() => {}
            Err(_) => return None,
        }
    }
}

fn say(to: &Mutex<TcpStream>, v: &Value) -> bool {
    lock(to).write_all(format!("{v}\n").as_bytes()).is_ok()
}

/// Listens for assistants as long as it lives.
pub struct Host {
    stop: Arc<AtomicBool>,
    file: PathBuf,
}

impl Host {
    /// `file` tells the go-between where to knock and with which secret.
    pub fn start(service: Arc<Service>, file: &Path) -> std::io::Result<Self> {
        let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        door.set_nonblocking(true)?;
        let secret = random();
        write_private(file, &json!({"port": door.local_addr()?.port(), "secret": secret}).to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let (ended, open) = (stop.clone(), Arc::new(AtomicUsize::new(0)));
        std::thread::Builder::new().name("telelink-door".into()).spawn(move || {
            while !ended.load(Ordering::Relaxed) {
                let Ok((socket, _)) = door.accept() else {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                };
                if open.load(Ordering::Relaxed) >= CONNECTIONS {
                    continue;
                }
                open.fetch_add(1, Ordering::Relaxed);
                let (service, secret, ended, open) = (service.clone(), secret.clone(), ended.clone(), open.clone());
                std::thread::spawn(move || {
                    let _ = guest(&service, socket, &secret, &ended);
                    open.fetch_sub(1, Ordering::Relaxed);
                });
            }
        })?;
        Ok(Self { stop, file: file.into() })
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = std::fs::remove_file(&self.file);
    }
}

/// On Windows the user's own folder already keeps other people out.
fn write_private(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let _ = std::fs::remove_file(file);
    let mut how = std::fs::OpenOptions::new();
    how.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    how.open(file)?.write_all(text.as_bytes())
}

fn guest(service: &Arc<Service>, socket: TcpStream, secret: &str, stop: &Arc<AtomicBool>) -> Option<()> {
    socket.set_nonblocking(false).ok()?;
    socket.set_nodelay(true).ok()?;
    socket.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    socket.set_write_timeout(Some(Duration::from_secs(10))).ok()?;
    let to = Arc::new(Mutex::new(socket.try_clone().ok()?));
    let mut from = BufReader::new(socket.try_clone().ok()?);
    // A browser that was led here by a website fails at the first word. Whoever stays silent is let go.
    let first = line(&mut from, &|| true)?;
    let theirs = first.strip_prefix(HELLO)?.strip_prefix(' ')?.to_owned();
    if theirs.len() != 64 {
        return None;
    }
    let mine = random();
    lock(&to).write_all(format!("{mine} {}\n", proof(secret, "app", &theirs, &mine)).as_bytes()).ok()?;
    if !same(&line(&mut from, &|| true)?, &proof(secret, "aid", &theirs, &mine)) {
        return None;
    }
    socket.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    let gone = || stop.load(Ordering::Relaxed);
    let hello: Value = serde_json::from_str(&line(&mut from, &gone)?).ok()?;
    if let Some(session) = hello["listen"].as_str() {
        return listen(service, session, &to, &gone);
    }
    let desk = hello["desk"].as_str();
    let session = desk.map_or_else(|| hello["session"].as_str().unwrap_or_default().to_owned(), desk_session);
    if desk.is_none() && !(session.len() == 64 && session.bytes().all(|b| b.is_ascii_hexdigit())) {
        return None;
    }
    let link = match service.join(&session, hello["label"].as_str().unwrap_or("Assistant"), desk) {
        Ok(link) => link,
        Err(e) => {
            say(&to, &json!({"error": e}));
            return None;
        }
    };
    say(&to, &json!({"instructions": service.instructions()}));
    let busy = Arc::new(AtomicUsize::new(0));
    while let Some(text) = line(&mut from, &gone) {
        if gone() {
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(&text) else { break };
        let id = v["id"].clone();
        if busy.load(Ordering::Relaxed) >= AT_ONCE {
            say(&to, &json!({"id": id, "text": "Too many calls at once. Wait for the others.", "bad": true}));
            continue;
        }
        if !service.speaks(&session, link) {
            say(&to, &json!({"id": id, "text": "Another assistant took over this desk.", "bad": true}));
            break;
        }
        busy.fetch_add(1, Ordering::Relaxed);
        let (service, session, to, busy) = (service.clone(), session.clone(), to.clone(), busy.clone());
        std::thread::spawn(move || {
            let r = service.call(&session, v["tool"].as_str().unwrap_or_default(), &v["args"]);
            say(&to, &json!({"id": id, "text": r.text, "bad": r.bad}));
            busy.fetch_sub(1, Ordering::Relaxed);
        });
    }
    service.leave(&session, link);
    let _ = socket.shutdown(std::net::Shutdown::Both);
    Some(())
}

/// Hands over a session's news as they come.
fn listen(service: &Service, session: &str, to: &Mutex<TcpStream>, gone: &dyn Fn() -> bool) -> Option<()> {
    while !gone() {
        let (all, lost) = service.news(session, Duration::from_secs(1), 25);
        let all: Vec<String> = all.into_iter().map(|n| n.text).collect();
        // An empty line shows whether the other side still listens.
        if !say(to, &json!({"news": all, "lost": lost})) {
            return None;
        }
        if all.is_empty() {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Some(())
}

// The go-between

/// Knocks at the app's door. The app has to prove itself first, so a stranger behind the same number learns nothing.
fn knock(file: &Path) -> Result<(TcpStream, BufReader<TcpStream>), String> {
    let not_open = |_| NOT_OPEN.to_owned();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(file).map_err(not_open)?).map_err(|_| NOT_OPEN.to_owned())?;
    let secret = v["secret"].as_str().unwrap_or_default();
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, v["port"].as_u64().unwrap_or(0) as u16));
    let mut to = TcpStream::connect_timeout(&at, Duration::from_secs(2)).map_err(not_open)?;
    to.set_read_timeout(Some(Duration::from_secs(3))).map_err(not_open)?;
    to.set_nodelay(true).map_err(not_open)?;
    let mut from = BufReader::new(to.try_clone().map_err(not_open)?);
    let mine = random();
    to.write_all(format!("{HELLO} {mine}\n").as_bytes()).map_err(not_open)?;
    let answer = line(&mut from, &|| true).ok_or(NOT_OPEN)?;
    let (theirs, shown) = answer.split_once(' ').ok_or(NOT_OPEN)?;
    if secret.len() != 64 || theirs.len() != 64 || !same(shown, &proof(secret, "app", &mine, theirs)) {
        return Err(NOT_OPEN.into());
    }
    to.write_all(format!("{}\n", proof(secret, "aid", &mine, theirs)).as_bytes()).map_err(not_open)?;
    Ok((to, from))
}

type Waiting = Arc<Mutex<Option<HashMap<u64, mpsc::Sender<(String, bool)>>>>>;

struct Line {
    to: Mutex<TcpStream>,
    waiting: Waiting,
}

pub(crate) struct Client {
    file: PathBuf,
    session: String,
    desk: Option<String>,
    label: Mutex<String>,
    line: Mutex<Option<Arc<Line>>>,
    count: AtomicUsize,
}

impl Client {
    #[cfg(test)]
    pub(crate) fn new(file: PathBuf, desk: Option<String>, label: String) -> Self {
        Self::with(file, desk, label, random())
    }

    fn with(file: PathBuf, desk: Option<String>, label: String, session: String) -> Self {
        Self { file, session, desk, label: Mutex::new(label), line: Mutex::default(), count: AtomicUsize::new(1) }
    }

    /// The open connection, or a new one. A new one also brings the instructions.
    fn connect(&self) -> Result<(Arc<Line>, String), String> {
        let mut now = lock(&self.line);
        if let Some(l) = now.as_ref().filter(|l| lock(&l.waiting).is_some()) {
            return Ok((l.clone(), String::new()));
        }
        let (mut to, mut from) = knock(&self.file)?;
        let label = lock(&self.label).clone();
        to.write_all(format!("{}\n", json!({"session": self.session, "label": label, "desk": self.desk})).as_bytes()).map_err(|_| NOT_OPEN)?;
        let hello: Value = line(&mut from, &|| true).and_then(|l| serde_json::from_str(&l).ok()).ok_or(NOT_OPEN)?;
        if let Some(e) = hello["error"].as_str() {
            return Err(e.into());
        }
        let _ = to.set_read_timeout(None);
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let l = Arc::new(Line { to: Mutex::new(to), waiting: waiting.clone() });
        std::thread::spawn(move || {
            while let Some(text) = line(&mut from, &|| false) {
                let v: Value = serde_json::from_str(&text).unwrap_or_default();
                let done = lock(&waiting).as_mut().and_then(|w| w.remove(&v["id"].as_u64()?));
                if let Some(done) = done {
                    let _ = done.send((v["text"].as_str().unwrap_or_default().into(), v["bad"] == true));
                }
            }
            // Everybody who still waits hears that nothing will come.
            lock(&waiting).take();
        });
        *now = Some(l.clone());
        Ok((l, hello["instructions"].as_str().unwrap_or_default().into()))
    }

    pub(crate) fn call(&self, tool: &str, args: &Value) -> (String, bool) {
        let l = match self.connect() {
            Ok((l, _)) => l,
            Err(e) => return (e, true),
        };
        let id = self.count.fetch_add(1, Ordering::Relaxed) as u64;
        let (to, from) = mpsc::channel();
        if let Some(w) = lock(&l.waiting).as_mut() {
            w.insert(id, to);
        }
        if !say(&l.to, &json!({"id": id, "tool": tool, "args": args})) {
            return (NOT_OPEN.into(), true);
        }
        from.recv().unwrap_or(("TeleLink closed before it answered. If this was about sending something, look into the chat before trying again.".into(), true))
    }
}

/// The versions of the protocol that are the same for tools.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Speaks MCP on the standard input and output until the input ends.
pub fn proxy(file: PathBuf, desk: Option<String>, session: Option<String>) {
    let folder = std::env::current_dir().ok().and_then(|d| Some(d.file_name()?.to_string_lossy().into_owned())).unwrap_or_default();
    let c = Arc::new(Client::with(file, desk, folder.clone(), session.unwrap_or_else(random)));
    let out = Arc::new(Mutex::new(std::io::stdout()));
    for text in std::io::stdin().lock().lines() {
        let Ok(text) = text else { return };
        if text.trim().is_empty() {
            continue;
        }
        let v = serde_json::from_str::<Value>(&text).unwrap_or_default();
        let id = v["id"].clone();
        let method = v["method"].as_str().unwrap_or_default().to_owned();
        if v.is_object() && id.is_null() {
            continue;
        }
        if method == "initialize" {
            let name = field(v["params"]["clientInfo"]["name"].as_str().unwrap_or("Assistant"));
            *lock(&c.label) = if folder.is_empty() { name } else { format!("{name} in {folder}") };
        }
        let (c, out) = (c.clone(), out.clone());
        let run = move || {
            let answer = respond(&c, &method, &v);
            let text = match answer {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
            };
            let mut out = lock(&out);
            let _ = writeln!(out, "{text}").and_then(|()| out.flush());
        };
        std::thread::spawn(run);
    }
}

pub(crate) fn respond(c: &Client, method: &str, v: &Value) -> Result<Value, (i32, String)> {
    let p = &v["params"];
    match method {
        "initialize" => {
            let asked = p["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS.iter().find(|x| **x == asked).unwrap_or(&VERSIONS[1]);
            let help = c.connect().map(|(_, i)| i).ok().filter(|i| !i.is_empty()).unwrap_or_else(|| tools::INSTRUCTIONS.into());
            Ok(json!({
                "protocolVersion": version, "capabilities": {"tools": {}},
                "serverInfo": {"name": "telelink", "title": "TeleLink", "version": env!("CARGO_PKG_VERSION")}, "instructions": help
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools::list()})),
        "tools/call" => {
            let name = p["name"].as_str().unwrap_or_default();
            if !tools::list().iter().any(|t| t["name"] == name) {
                return Err((-32602, format!("Unknown tool: {}", field(name))));
            }
            let args = if p["arguments"].is_object() { p["arguments"].clone() } else { json!({}) };
            let (mut text, bad) = c.call(name, &args);
            if name == "telegram_watch" && !bad {
                text += &format!("\nA program that can follow a command's output may run this instead: \"{}\" mcp-events {}", std::env::current_exe().unwrap_or_default().display(), c.desk.as_deref().map_or(c.session.clone(), desk_session));
            }
            Ok(json!({"content": [{"type": "text", "text": text}], "isError": bad}))
        }
        "" => Err((-32600, "Not a request".into())),
        _ => Err((-32601, "Not available here".into())),
    }
}

/// Prints a session's news as they come, for programs that follow a command's output.
pub fn events(file: &Path, session: &str) -> Result<(), String> {
    let (mut to, mut from) = knock(file)?;
    to.write_all(format!("{}\n", json!({"listen": session})).as_bytes()).map_err(|e| e.to_string())?;
    let _ = to.set_read_timeout(Some(Duration::from_secs(30)));
    let mut out = std::io::stdout();
    while let Some(text) = line(&mut from, &|| true) {
        let v: Value = serde_json::from_str(&text).unwrap_or_default();
        for n in v["news"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if writeln!(out, "{n}\n").and_then(|()| out.flush()).is_err() {
                return Ok(());
            }
        }
    }
    Err("TeleLink closed.".into())
}
