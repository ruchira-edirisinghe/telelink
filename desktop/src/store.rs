//! Starting the engines, what is remembered between starts, and the database password.

use anyhow::Result;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use futures::channel::mpsc::UnboundedSender;
use std::path::PathBuf;
use std::sync::Arc;
use telelink_core::supervisor::Network;
use telelink_core::{ApiKey, Change, Config, Engine, Listener};

/// What changed, in which account, and in which run: sample chats and real ones never mix.
pub struct News {
    pub run: u32,
    pub slot: u8,
    pub change: Change,
}

struct Forward(UnboundedSender<News>, u32, u8);

impl Listener for Forward {
    fn changed(&self, change: Change) {
        // The window may already be closed.
        let _ = self.0.unbounded_send(News { run: self.1, slot: self.2, change });
    }
}

/// Where the chat database, the settings and the user's API details are.
fn telegram() -> String {
    folder().join("telegram").to_string_lossy().into_owned()
}

/// The API details of the user's own Telegram app, if they entered them before.
pub fn api() -> Option<ApiKey> {
    telelink_core::kept_api(telegram(), key().ok()?)
}

pub fn keep_api(api: &ApiKey) -> Result<()> {
    anyhow::ensure!(telelink_core::keep_api(telegram(), key()?, api.clone()), "the file could not be written");
    Ok(())
}

/// Before the first start, when nothing runs yet that could take the settings.
pub fn use_settings(text: String) -> telelink_core::Carried {
    match key() {
        Ok(key) => telelink_core::use_settings_file_first(telegram(), key, text),
        Err(e) => telelink_core::Carried { good: false, said: format!("The settings could not be saved: {e}") },
    }
}

pub fn forget_api() {
    telelink_core::forget_api(telegram());
}

/// The rules for AI assistants. Without the password nothing is kept.
pub fn rules() -> Option<Vec<u8>> {
    telelink_core::kept_locked(&telegram(), RULES, &key().ok()?)
}

/// Keeps what it is given in the same encrypted form as everything else.
pub fn rule_keeper() -> impl Fn(&[u8]) + Send + Sync {
    let key = key().ok();
    move |v| {
        if let Some(k) = &key {
            telelink_core::keep_locked(&telegram(), RULES, k, v);
        }
    }
}

const RULES: &str = "assistants.bin";

pub fn folder() -> PathBuf {
    // Tests keep their own, so they never touch what the user has.
    #[cfg(feature = "driver")]
    if let Some(own) = std::env::var_os("TELELINK_HOME") {
        return own.into();
    }
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("TeleLink")
}

/// Voice messages and pasted pictures on their way out.
pub fn outbox() -> PathBuf {
    let to = folder().join("outbox");
    let _ = std::fs::create_dir_all(&to);
    to
}

/// What was sent long ago does not have to lie around. A week is enough for anything still on its way.
pub fn sweep_outbox() {
    let old = |f: &std::fs::DirEntry| f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|a| a.as_secs() > 7 * 86_400));
    for f in std::fs::read_dir(outbox()).into_iter().flatten().flatten().filter(old) {
        let _ = std::fs::remove_file(f.path());
    }
}

pub fn start(slot: u8, demo: bool, api: Option<ApiKey>, run: u32, to: UnboundedSender<News>) -> Result<Arc<Engine>> {
    let library = if cfg!(windows) { "tdjson.dll" } else if cfg!(target_os = "macos") { "libtdjson.dylib" } else { "libtdjson.so" };
    let (api_id, api_hash) = api.map_or((0, String::new()), |a| (a.id, a.hash));
    let engine = Engine::new(
        Config {
            demo,
            api_id,
            api_hash,
            data_dir: telegram(),
            account: slot,
            // Sample chats need no password, so they open on a computer without a store for them too.
            key: key().or_else(|e| if demo { Ok(String::new()) } else { Err(e) })?,
            // A full path, so a library of the same name elsewhere is never picked up.
            tdlib_path: std::env::current_exe()?.with_file_name(library).to_string_lossy().into_owned(),
            device: pc!().into(),
            system: if cfg!(target_os = "macos") { "macOS" } else { std::env::consts::OS }.into(),
            version: env!("CARGO_PKG_VERSION").into(),
        },
        Arc::new(Forward(to, run, slot)),
    );
    engine.set_network(Network::Other);
    if !demo {
        watch_network(Arc::downgrade(&engine));
    }
    Ok(engine)
}

/// The address this computer goes out from. It changes with the network, a cable or a VPN. Nothing is sent for it.
fn way_out() -> Option<std::net::IpAddr> {
    let from = |here: &str, there: &str| {
        let socket = std::net::UdpSocket::bind(here).ok()?;
        socket.connect(there).ok()?;
        Some(socket.local_addr().ok()?.ip())
    };
    // Both belong to Telegram.
    from("0.0.0.0:0", "149.154.167.51:443").or_else(|| from("[::]:0", "[2001:b28:f23d:f001::a]:443"))
}

/// What to tell after another look at the way out. One look does not count: a network comes up in steps.
fn moved<T: PartialEq + Copy>(known: &mut Option<T>, before: Option<T>, now: Option<T>) -> Option<Network> {
    if now != before || now == *known {
        return None;
    }
    *known = now;
    Some(if now.is_some() { Network::Other } else { Network::None })
}

/// Otherwise TDLib would wait for connections that went with the old network.
fn watch_network(engine: std::sync::Weak<Engine>) {
    let _ = std::thread::Builder::new().name("telelink-network".into()).spawn(move || {
        let mut before = way_out();
        let mut known = before;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = way_out();
            let Some(engine) = engine.upgrade() else { return };
            if let Some(network) = moved(&mut known, before, now) {
                engine.set_network(network);
            }
            before = now;
        }
    });
}

/// The database password lives in Windows Credential Manager, the macOS Keychain or the Linux secret service.
fn key() -> Result<String> {
    let entry = keyring::Entry::new("TeleLink", "chat database")?;
    match entry.get_password() {
        Ok(key) => Ok(key),
        Err(keyring::Error::NoEntry) => {
            let mut raw = [0; 32];
            getrandom::fill(&mut raw)?;
            let key = BASE64_STANDARD.encode(raw);
            entry.set_password(&key)?;
            Ok(key)
        }
        Err(e) if cfg!(target_os = "linux") => Err(anyhow::anyhow!("TeleLink keeps the password of your chats in the system's password store. Install and unlock GNOME Keyring or KWallet, then start TeleLink again ({e})")),
        Err(e) => Err(e.into()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    pub demo: bool,
    pub welcomed: bool,
    /// The terms and the privacy policy were accepted.
    pub agreed: bool,
    pub accounts: Vec<u8>,
    pub now: u8,
    /// The user's own accounts while the samples are shown.
    kept: Option<(Vec<u8>, u8)>,
}

impl Choices {
    pub fn load() -> Self {
        Self::read(&std::fs::read_to_string(folder().join("choices.txt")).unwrap_or_default())
    }

    fn read(text: &str) -> Self {
        let value = |name: &str| text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| *k == name).map_or("", |(_, v)| v);
        let mut accounts: Vec<u8> = value("accounts").split(',').filter_map(|n| n.parse().ok()).filter(|n| *n < 3).collect();
        if accounts.is_empty() {
            accounts.push(0);
        }
        let now = value("now").parse().ok().filter(|n| accounts.contains(n)).unwrap_or(accounts[0]);
        let demo = value("demo") == "yes";
        let (accounts, now, kept) = if demo { (vec![0], 0, Some((accounts, now))) } else { (accounts, now, None) };
        Self { demo, welcomed: value("welcomed") == "yes", agreed: value("agreed") == "yes", accounts, now, kept }
    }

    /// Shows the samples, or the user's own accounts again.
    pub fn sample(&mut self, on: bool) {
        self.demo = on;
        if on && self.kept.is_none() {
            self.kept = Some((std::mem::replace(&mut self.accounts, vec![0]), std::mem::take(&mut self.now)));
        } else if !on && let Some(own) = self.kept.take() {
            (self.accounts, self.now) = own;
        }
    }

    fn text(&self) -> String {
        let yes = |on| if on { "yes" } else { "no" };
        let (accounts, now) = self.kept.as_ref().map_or((&self.accounts, self.now), |k| (&k.0, k.1));
        let accounts = accounts.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
        format!("demo={}\nwelcomed={}\nagreed={}\naccounts={accounts}\nnow={now}\n", yes(self.demo), yes(self.welcomed), yes(self.agreed))
    }

    pub fn save(&self) {
        // Losing a preference is not worth an error message.
        let _ = std::fs::create_dir_all(folder());
        // Written next to it first, so a crash never leaves half a file.
        let part = folder().join(format!("choices-{}.part", std::process::id()));
        if std::fs::write(&part, self.text()).is_ok() {
            let _ = std::fs::rename(part, folder().join("choices.txt"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_accounts() {
        let c = Choices { demo: false, welcomed: true, agreed: true, accounts: vec![0, 2], now: 2, kept: None };
        assert_eq!(Choices::read(&c.text()), c);
        // Files of older versions, and an account that is gone.
        assert_eq!(Choices::read("look=dark\ndemo=no\n"), Choices { demo: false, welcomed: false, agreed: false, accounts: vec![0], now: 0, kept: None });
        assert_eq!(Choices::read("accounts=1,9\nnow=5").now, 1);
    }

    #[test]
    fn samples_leave_the_accounts_alone() {
        let own = Choices { demo: false, welcomed: true, agreed: true, accounts: vec![0, 2], now: 2, kept: None };
        let mut c = own.clone();
        c.sample(true);
        c.sample(true);
        assert_eq!((c.accounts.as_slice(), c.now), (&[0][..], 0));
        // Also when the app starts again in between.
        c = Choices::read(&c.text());
        assert_eq!((c.accounts.as_slice(), c.now), (&[0][..], 0));
        c.sample(false);
        assert_eq!(c, own);
    }

    #[test]
    fn a_network_counts_once_it_stays() {
        let mut known = Some(1);
        let mut before = known;
        let seen: Vec<_> = [Some(1), None, Some(2), Some(2), Some(2), None, None, None, Some(2), Some(2)]
            .into_iter()
            .map(|now| moved(&mut known, std::mem::replace(&mut before, now), now))
            .collect();
        assert_eq!(seen, [None, None, None, Some(Network::Other), None, None, Some(Network::None), None, None, Some(Network::Other)]);
    }
}
