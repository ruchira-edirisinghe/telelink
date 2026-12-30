//! Turns files from the disk into messages.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use telelink_core::Outgoing;

/// The only way out for a link: whatever is not a plain web or Telegram address stays in the app.
pub fn open_link(url: &str, cx: &gpui_kit::App) {
    if let Some(url) = telelink_core::safe_link(url.into()) {
        cx.open_url(&url);
    }
}

/// Files that are only looked at or listened to. A list of what is harmless does not have to be extended
/// every time somebody finds another kind of file that Windows starts.
pub fn is_plain(path: &Path) -> bool {
    const PLAIN: [&str; 53] = [
        "jpg", "jpeg", "png", "webp", "bmp", "gif", "heic", "heif", "avif", "tif", "tiff", "mp4", "mov", "m4v", "webm", "mkv", "avi", "3gp", "mpg", "mpeg",
        "mp3", "m4a", "aac", "flac", "ogg", "oga", "opus", "wav", "wma", "pdf", "epub", "txt", "md", "csv", "tsv", "log", "json", "srt", "vtt", "rtf",
        "doc", "docx", "odt", "xls", "xlsx", "ods", "ppt", "pptx", "odp", "zip", "7z", "rar", "ics",
    ];
    PLAIN.contains(&end(path).as_str())
}

/// Tells the system that a received file came from the internet. Windows then warns before it runs, and Office
/// opens it without its macros. Only files Telegram's engine downloaded are marked, never the user's own.
#[cfg(any(windows, target_os = "macos"))]
pub fn mark_foreign(path: &Path) {
    let folder = crate::store::folder();
    if path.starts_with(&folder) && !path.starts_with(folder.join("outbox")) {
        mark(path);
    }
}

/// macOS then asks before it opens the file, and checks what is in it.
#[cfg(target_os = "macos")]
fn mark(path: &Path) {
    use std::os::unix::ffi::OsStrExt;
    let Ok(file) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs());
    let value = format!("0083;{now:08x};TeleLink;");
    // SAFETY: both texts end with a zero, and the size is that of the value.
    unsafe { libc::setxattr(file.as_ptr(), c"com.apple.quarantine".as_ptr(), value.as_ptr().cast(), value.len(), 0, 0) };
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn mark_foreign(_: &Path) {}

#[cfg(windows)]
fn mark(path: &Path) {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    // The engine forgets a file whose time changed, so the time is put back afterwards.
    let time = std::fs::metadata(path).and_then(|m| m.modified());
    if std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n").is_ok()
        && let (Ok(time), Ok(f)) = (time, std::fs::OpenOptions::new().write(true).open(path))
    {
        let _ = f.set_modified(time);
    }
}

pub fn downloads() -> std::path::PathBuf {
    dirs::download_dir().unwrap_or_else(crate::store::folder)
}

pub fn is_photo(path: &Path) -> bool {
    matches!(end(path).as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp")
}

pub fn is_film(path: &Path) -> bool {
    matches!(end(path).as_str(), "mp4" | "mov" | "m4v")
}

fn end(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// `whole` sends it as a file, exactly as it is.
pub fn outgoing(path: &Path, caption: &str, whole: bool) -> Option<Outgoing> {
    if !path.is_file() {
        return None;
    }
    let (at, caption) = (path.to_string_lossy().into_owned(), caption.to_owned());
    let file = Outgoing::File { path: at.clone(), caption: caption.clone() };
    if whole {
        return Some(file);
    }
    Some(match end(path).as_str() {
        _ if is_photo(path) => match image::image_dimensions(path) {
            // Telegram refuses photos that are very large or very narrow; those go as files.
            Ok((w, h)) if w + h <= 10_000 && w.max(h) <= w.min(h) * 20 && std::fs::metadata(path).is_ok_and(|m| m.len() < 10 << 20) => {
                Outgoing::Photo { path: at, caption, width: w, height: h }
            }
            _ => file,
        },
        "mp4" | "mov" | "m4v" => match film(path) {
            Some((seconds, width, height)) => Outgoing::Video { path: at, caption, seconds, width, height },
            None => file,
        },
        "mp3" | "m4a" | "flac" | "ogg" | "wav" => Outgoing::Audio {
            path: at,
            caption,
            title: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            artist: String::new(),
            seconds: crate::sound::length(path).unwrap_or(0),
        },
        _ => file,
    })
}

/// Length and size of an MP4 or MOV film, from its table of contents.
fn film(path: &Path) -> Option<(u32, u32, u32)> {
    let mut f = std::fs::File::open(path).ok()?;
    let full = f.metadata().ok()?.len();
    let mut at = 0;
    while at + 8 <= full {
        let mut head = [0; 16];
        f.seek(SeekFrom::Start(at)).ok()?;
        f.read_exact(&mut head[..8]).ok()?;
        let mut size = u32::from_be_bytes(head[..4].try_into().ok()?) as u64;
        let mut start = 8;
        if size == 1 {
            f.read_exact(&mut head[8..]).ok()?;
            size = u64::from_be_bytes(head[8..].try_into().ok()?);
            start = 16;
        } else if size == 0 {
            size = full - at;
        }
        if &head[4..8] == b"moov" {
            let mut body = vec![0; size.checked_sub(start).filter(|n| *n < 64 << 20)? as usize];
            f.read_exact(&mut body).ok()?;
            return moov(&body);
        }
        at += size.max(8);
    }
    None
}

fn moov(all: &[u8]) -> Option<(u32, u32, u32)> {
    let num = |b: &[u8], i: usize| b.get(i..i + 4).map(|v| u32::from_be_bytes(v.try_into().unwrap()));
    let (mut seconds, mut big) = (0, (0, 0));
    for (name, body) in boxes(all) {
        match name {
            b"mvhd" => {
                let (scale, long) = if body.first() == Some(&1) { (num(body, 20)?, num(body, 28)?) } else { (num(body, 12)?, num(body, 16)?) };
                seconds = long / scale.max(1);
            }
            b"trak" => {
                for (name, body) in boxes(body) {
                    if name == b"tkhd" && body.len() >= 8 {
                        // Width and height are the last two numbers, in 1/65536.
                        let size = (num(body, body.len() - 8)? >> 16, num(body, body.len() - 4)? >> 16);
                        if size.0 * size.1 > big.0 * big.1 {
                            // A quarter turn in the matrix swaps them.
                            let turned = num(body, body.len() - 44) == Some(0);
                            big = if turned { (size.1, size.0) } else { size };
                        }
                    }
                }
            }
            _ => {}
        }
    }
    (big.0 > 0).then_some((seconds, big.0, big.1))
}

fn boxes(mut all: &[u8]) -> Vec<(&[u8; 4], &[u8])> {
    let mut out = Vec::new();
    while all.len() >= 8 {
        let size = u32::from_be_bytes(all[..4].try_into().unwrap()) as usize;
        if size < 8 || size > all.len() {
            break;
        }
        out.push((all[4..8].try_into().unwrap(), &all[8..size]));
        all = &all[size..];
    }
    out
}

/// Coordinates typed by hand or inside a link copied from a map.
pub fn place(text: &str) -> Option<(f64, f64)> {
    let text = text.replace("%2C", ",");
    let named = |name: &str| text.split(['?', '&', '#']).find_map(|p| p.strip_prefix(name)).and_then(|v| v.parse::<f64>().ok());
    let fine = |a: f64, b: f64| (a.abs() <= 90. && b.abs() <= 180.).then_some((a, b));
    if let (Some(a), Some(b)) = (named("mlat="), named("mlon=")) {
        return fine(a, b);
    }
    let parts: Vec<&str> = text.split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | ','))).flat_map(|w| w.split_inclusive(',')).collect();
    // A pair is a decimal number that ends with a comma and the decimal number after it.
    let numbers: Vec<(bool, f64)> = parts.iter().filter_map(|w| {
        let n = w.trim_end_matches(',');
        n.contains('.').then(|| n.parse().ok()).flatten().map(|v| (w.ends_with(','), v))
    }).collect();
    numbers.windows(2).find(|w| w[0].0).and_then(|w| fine(w[0].1, w[1].1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_harmless_files_open() {
        for name in ["a.pdf", "a.JPG", "a.b.docx"] {
            assert!(is_plain(Path::new(name)), "{name}");
        }
        for name in ["a.exe", "a.pdf.exe", "a.iso", "a.chm", "a.msc", "a.html", "a.svg", "a.docm", "a.py", "a.lnk", "a", "a.pdf ", "a.pdf."] {
            assert!(!is_plain(Path::new(name)), "{name}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_mark_leaves_the_file_as_it_was() {
        let f = std::env::temp_dir().join(format!("telelink-mark-{}.txt", std::process::id()));
        std::fs::write(&f, "hello").unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::new(1_700_000_000, 123_456_700);
        std::fs::OpenOptions::new().write(true).open(&f).unwrap().set_modified(old).unwrap();
        mark(&f);
        let copy = f.with_extension("copy");
        std::fs::copy(&f, &copy).unwrap();
        for f in [&f, &copy] {
            let mut stream = f.as_os_str().to_owned();
            stream.push(":Zone.Identifier");
            assert!(std::fs::read_to_string(stream).unwrap().contains("ZoneId=3"));
            assert_eq!(std::fs::read_to_string(f).unwrap(), "hello");
        }
        assert_eq!(std::fs::metadata(&f).unwrap().modified().unwrap(), old);
        std::fs::remove_file(f).unwrap();
        std::fs::remove_file(copy).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_mark_leaves_the_file_as_it_was() {
        let f = std::env::temp_dir().join(format!("telelink-mark-{}.txt", std::process::id()));
        std::fs::write(&f, "hello").unwrap();
        let old = std::fs::metadata(&f).unwrap().modified().unwrap();
        mark(&f);
        let said = std::process::Command::new("xattr").args(["-p", "com.apple.quarantine"]).arg(&f).output().unwrap();
        assert!(String::from_utf8_lossy(&said.stdout).contains(";TeleLink;"), "{said:?}");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "hello");
        assert_eq!(std::fs::metadata(&f).unwrap().modified().unwrap(), old);
        std::fs::remove_file(f).unwrap();
    }

    #[test]
    fn reads_places() {
        let home = Some((6.9271, 79.8612));
        assert_eq!(place("6.9271, 79.8612"), home);
        assert_eq!(place("https://www.google.com/maps/@6.9271,79.8612,15z"), home);
        assert_eq!(place("https://www.openstreetmap.org/?mlat=6.9271&mlon=79.8612#map=16/6.9/79.8"), home);
        assert_eq!(place("-33.86,151.2"), Some((-33.86, 151.2)));
        assert_eq!(place("Colombo"), None);
        assert_eq!(place("123.5, 20.1"), None);
    }

    #[test]
    fn reads_a_film_header() {
        let boxed = |name: &[u8], body: &[u8]| [&(body.len() as u32 + 8).to_be_bytes()[..], name, body].concat();
        let mut head = vec![0; 100];
        head[12..16].copy_from_slice(&1000u32.to_be_bytes());
        head[16..20].copy_from_slice(&12_500u32.to_be_bytes());
        let mut track = vec![0; 84];
        track[40..44].copy_from_slice(&0x10000u32.to_be_bytes());
        track[76..80].copy_from_slice(&(1280u32 << 16).to_be_bytes());
        track[80..84].copy_from_slice(&(720u32 << 16).to_be_bytes());
        let trak = |t: &[u8]| boxed(b"trak", &boxed(b"tkhd", t));
        assert_eq!(moov(&[boxed(b"mvhd", &head), trak(&track)].concat()), Some((12, 1280, 720)));
        track[40..44].fill(0);
        assert_eq!(moov(&[boxed(b"mvhd", &head), trak(&track)].concat()), Some((12, 720, 1280)));
        assert_eq!(moov(&[1, 2, 3]), None);
    }
}
