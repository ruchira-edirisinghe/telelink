//! Which files an assistant may ask to send. The user still has to say yes to each of them.

use std::path::{Component, Path, PathBuf};

const FOLDERS: [&str; 10] = [".ssh", ".gnupg", ".aws", ".azure", ".kube", ".docker", ".config/gcloud", ".config/gh", "Library/Keychains", ".claude"];
const NAMES: [&str; 10] = [".netrc", ".npmrc", ".pypirc", ".pgpass", ".vault-token", ".dev.vars", ".git-credentials", ".claude.json", "secrets.properties", "keystore.properties"];
const ENDINGS: [&str; 10] = [".pem", ".key", ".p12", ".pfx", ".kdbx", ".jks", ".keystore", ".tfvars", ".tfvars.json", ".ppk"];
const MOST: u64 = 2000 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Out {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
}

/// A full path, or one that starts in the home folder.
pub fn is_folder_name(s: &str) -> bool {
    let s = s.trim();
    !crate::text::risky(s) && (s == "~" || s.starts_with("~/") || s.starts_with("~\\") || Path::new(s).is_absolute())
}

fn at_home(s: &str, home: &Path) -> PathBuf {
    match s.trim().strip_prefix('~') {
        Some(rest) => home.join(rest.trim_start_matches(['/', '\\'])),
        None => s.trim().into(),
    }
}

/// Follows links as far as the path exists, so a folder is protected before it is made too.
fn real(p: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut head = p.to_path_buf();
    loop {
        if let Ok(found) = head.canonicalize() {
            return rest.iter().rev().fold(found, |p: PathBuf, c| p.join(c));
        }
        let Some(name) = head.file_name().map(ToOwned::to_owned) else { return p.into() };
        rest.push(name);
        if !head.pop() {
            return p.into();
        }
    }
}

/// Compared the way Windows and macOS do: without the case, and there without dots and spaces at the end.
fn parts(p: &Path) -> Vec<String> {
    p.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| {
            let s = c.as_os_str().to_string_lossy();
            if cfg!(windows) { s.trim_end_matches(['.', ' ']).to_lowercase() } else if cfg!(target_os = "macos") { s.to_lowercase() } else { s.into_owned() }
        })
        .collect()
}

fn inside(file: &Path, folder: &Path) -> bool {
    parts(file).starts_with(&parts(folder))
}

fn secret_name(name: &str) -> bool {
    let n = name.to_lowercase();
    let key = |n: &str| ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"].iter().any(|k| n.starts_with(k));
    NAMES.contains(&n.as_str()) || ENDINGS.iter().any(|e| n.ends_with(e)) || n.starts_with(".env") || n.ends_with(".env") || n.contains(".env.") || key(&n)
}

/// `own` is TeleLink's folder with the chat database.
pub fn check(path: &str, home: &Path, own: &Path, protected: &[String]) -> Result<Out, String> {
    let given = Path::new(path);
    if !given.is_absolute() {
        return Err("Give the full path of the file.".into());
    }
    if path.starts_with("\\\\") || path.starts_with("//") {
        return Err(concat!("Only files on this ", pc!(), " can be sent, not ones on the network.").into());
    }
    // A colon after the drive names a hidden stream of another file.
    if cfg!(windows) && path.char_indices().any(|(i, c)| c == ':' && i != 1) {
        return Err("That is not the path of a file.".into());
    }
    let file = given.canonicalize().map_err(|_| format!("There is no file at {path}."))?;
    if file.to_string_lossy().starts_with("\\\\?\\UNC\\") {
        return Err(concat!("Only files on this ", pc!(), " can be sent, not ones on the network.").into());
    }
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err(format!("{path} is not a file."));
    }
    if links(&file) > 1 {
        return Err("This file has a second name somewhere else, so it could be a protected one. Send a copy of it.".into());
    }
    if meta.len() == 0 || meta.len() > MOST {
        return Err("The file is empty or larger than Telegram takes.".into());
    }
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let secret = FOLDERS.iter().map(|f| home.join(f)).chain([own.to_path_buf()]).any(|f| inside(&file, &real(&f)));
    if secret || secret_name(&name) {
        return Err("Not sent: the file looks like a password, a key or a login.".into());
    }
    if protected.iter().any(|d| inside(&file, &real(&at_home(d, home)))) {
        return Err("Not sent: the user protected the folder this file is in.".into());
    }
    Ok(Out { path: file, name, size: meta.len() })
}

#[cfg(windows)]
fn links(file: &Path) -> u64 {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    #[derive(Default)]
    struct Info([u32; 13]);
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(file: *mut std::ffi::c_void, info: *mut Info) -> i32;
    }
    let Ok(open) = std::fs::File::open(file) else { return u64::MAX };
    let mut info = Info::default();
    // SAFETY: the handle is open, and BY_HANDLE_FILE_INFORMATION is thirteen 32-bit numbers.
    if unsafe { GetFileInformationByHandle(open.as_raw_handle().cast(), &raw mut info) } == 0 {
        return u64::MAX;
    }
    // nNumberOfLinks is the eleventh.
    info.0[10].into()
}

#[cfg(unix)]
fn links(file: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    file.metadata().map_or(u64::MAX, |m| m.nlink())
}

/// A name for a downloaded file that stays in its folder and does nothing by itself.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let ok = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '(' | ')' | '+' | '-');
    let calm: String = last.chars().filter(|c| !c.is_control()).map(|c| if ok(c) { c } else { '_' }).collect();
    let calm = calm.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let n = calm.chars().count();
    if calm.is_empty() { "file".into() } else { calm.chars().skip(n.saturating_sub(100)).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_stay_here() {
        let home = std::env::temp_dir().join(format!("telelink-files-{}", std::process::id()));
        let write = |p: &str| {
            let f = home.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(&f, "x").unwrap();
            f.to_string_lossy().into_owned()
        };
        let own = home.join("app");
        let protected = ["~/Work/private ".to_owned()];
        let ok = |p: &str| check(p, &home, &own, &protected);
        assert_eq!(ok(&write("docs/plan.pdf")).unwrap().name, "plan.pdf");
        for bad in [".ssh/notes.txt", "app/td.binlog", "docs/.env", "docs/prod.env.local", "docs/server.PEM", "docs/id_ed25519", "Work/private/a.txt", "docs/upload-key.jks"] {
            assert!(ok(&write(bad)).is_err(), "{bad}");
        }
        if cfg!(windows) {
            let sly = write("Work/private/b.txt").replace("Work", "WORK");
            assert!(ok(&sly).is_err());
            assert!(ok(&format!("{}:hidden", write("docs/plan.pdf"))).is_err());
        }
        assert!(ok("docs/plan.pdf").is_err() && ok(r"\\server\a.txt").is_err() && ok(&home.to_string_lossy()).is_err());
        let two = home.join("docs/second.pdf");
        std::fs::hard_link(home.join("docs/plan.pdf"), &two).unwrap();
        assert!(ok(&two.to_string_lossy()).unwrap_err().contains("second name"));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn names_from_strangers() {
        assert_eq!(safe_name("../../a:b.exe"), "a_b.exe");
        assert_eq!(safe_name("..\\.."), "file");
assert!(safe_name("සිංහල.pdf").ends_with(".pdf"));
        assert!(safe_name(&"a".repeat(300)).len() <= 100);
    }

    #[test]
    fn folders() {
        assert!(is_folder_name("~") && is_folder_name("~/work") && !is_folder_name("work") && !is_folder_name(""));
    }
}
