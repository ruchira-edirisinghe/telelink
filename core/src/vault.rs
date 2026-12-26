//! Keeps the settings file unreadable for others. It holds more than looks: the user's tags, which chats
//! have them, and who was marked as spam. It is locked with a key made from the chat database's password.

use crate::settings::Prefs;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Says what the file is and which version, and is checked together with the content.
const HEAD: &[u8] = b"TeleLink prefs 1";
const NONCE: usize = 24;
const PREFS: &str = "prefs.bin";

fn cipher(key: &str) -> Option<XChaCha20Poly1305> {
    let raw = BASE64_STANDARD.decode(key).ok().filter(|k| k.len() >= 32)?;
    // A key of its own, so the same one never does two jobs. The password is random, so one round is enough.
    let own: [u8; 32] = Sha256::new().chain_update(b"telelink preferences").chain_update(raw).finalize().into();
    Some(XChaCha20Poly1305::new(&own.into()))
}

fn lock(key: &str, plain: &[u8]) -> Option<Vec<u8>> {
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let body = cipher(key)?.encrypt(&nonce, Payload { msg: plain, aad: HEAD }).ok()?;
    Some([HEAD, nonce.as_slice(), &body].concat())
}

fn unlock(key: &str, all: &[u8]) -> Option<Vec<u8>> {
    let rest = all.strip_prefix(HEAD)?;
    let (nonce, body) = rest.split_at_checked(NONCE)?;
    cipher(key)?.decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad: HEAD }).ok()
}

pub(crate) fn file(folder: &str) -> PathBuf {
    path(folder, PREFS)
}

pub(crate) fn path(folder: &str, name: &str) -> PathBuf {
    Path::new(folder).join(name)
}

/// The first versions kept the settings as readable text.
fn old_file(folder: &str) -> PathBuf {
    Path::new(folder).join("prefs.json")
}

pub(crate) fn save(folder: &str, key: &str, prefs: &Prefs) -> Result<(), String> {
    let plain = serde_json::to_vec(prefs).map_err(|e| e.to_string())?;
    write(folder, PREFS, key, &plain)
}

/// Locks anything small into a file of its own.
pub(crate) fn write(folder: &str, name: &str, key: &str, plain: &[u8]) -> Result<(), String> {
    let body = lock(key, plain).ok_or("the key is missing")?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let to = path(folder, name);
    // Written next to it first, so a crash never leaves half a file.
    let part = to.with_extension("part");
    std::fs::write(&part, body).and_then(|_| std::fs::rename(&part, &to)).map_err(|e| e.to_string())
}

pub(crate) fn read(folder: &str, name: &str, key: &str) -> Option<Vec<u8>> {
    unlock(key, &std::fs::read(path(folder, name)).ok()?)
}

pub(crate) fn load(folder: &str, key: &str) -> Prefs {
    if let Ok(all) = std::fs::read(file(folder)) {
        return unlock(key, &all).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    }
    let old = old_file(folder);
    let Some(prefs) = std::fs::read(&old).ok().and_then(|b| serde_json::from_slice(&b).ok()) else { return Prefs::default() };
    // The readable copy goes only once the locked one is safe.
    if save(folder, key, &prefs).is_ok() {
        let _ = std::fs::remove_file(old);
    }
    prefs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u8) -> String {
        BASE64_STANDARD.encode([n; 32])
    }

    #[test]
    fn only_the_right_key_opens_it() {
        let locked = lock(&key(1), b"family").unwrap();
        assert!(!locked.windows(6).any(|w| w == b"family"));
        assert_eq!(unlock(&key(1), &locked).unwrap(), b"family");
        assert_ne!(locked, lock(&key(1), b"family").unwrap(), "every save looks different");
        assert!(unlock(&key(2), &locked).is_none());
        for i in 0..locked.len() {
            let mut bent = locked.clone();
            bent[i] ^= 1;
            assert!(unlock(&key(1), &bent).is_none(), "byte {i}");
        }
        assert!(unlock(&key(1), b"TeleLink prefs 1short").is_none());
        assert!(lock("", b"x").is_none() && lock("c2hvcnQ=", b"x").is_none());
    }

    #[test]
    fn an_old_file_moves_over_once() {
        let dir = std::env::temp_dir().join(format!("telelink-vault-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let folder = dir.to_string_lossy().into_owned();
        std::fs::write(old_file(&folder), r#"{"theme":"dusk","tags":"[]"}"#).unwrap();
        assert_eq!(load(&folder, &key(1))["theme"], "dusk");
        assert!(!old_file(&folder).exists() && file(&folder).exists());
        assert_eq!(load(&folder, &key(1))["theme"], "dusk");
        assert!(load(&folder, &key(2)).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
