//! Asking GitHub for the newest version. The core decides when, and what the answer means.

use crate::sheet::Sheet;
use crate::style::icon;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use telelink_core::{Note, Update, UpdateStep};

/// How the name of the file for this computer ends.
fn ending() -> &'static str {
    if cfg!(target_os = "macos") {
        ".dmg"
    } else if cfg!(windows) {
        if cfg!(target_arch = "x86_64") { "-x64.exe" } else if cfg!(target_arch = "aarch64") { "-arm64.exe" } else { "-x86.exe" }
    } else if std::env::var_os("APPIMAGE").is_some() {
        ".AppImage"
    } else if std::env::current_exe().is_ok_and(|e| e.starts_with("/usr") || e.starts_with("/opt")) {
        ".deb"
    } else {
        "-linux-x86_64.tar.gz"
    }
}

/// curl, which every system comes with, so TeleLink needs no web library.
pub fn curl() -> Command {
    // With its whole path, so no other program of that name is started.
    let mut run = if cfg!(windows) {
        Command::new(Path::new(&std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join("curl.exe"))
    } else {
        Command::new("/usr/bin/curl")
    };
    run.args(["--disable", "--silent", "--proto", "=https", "--user-agent", "TeleLink"]).stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut run, 0x0800_0000);
    run
}

/// The answer, or nothing without a connection.
fn ask() -> String {
    // Tests of the window bring their own answer.
    #[cfg(feature = "driver")]
    if let Some(file) = std::env::var_os("TELELINK_RELEASE") {
        return std::fs::read_to_string(file).unwrap_or_default();
    }
    let out = curl().args(["--fail", "--max-time", "20", "--max-filesize", "1000000", &telelink_core::update_source()]).output();
    out.ok().filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default()
}

/// Where a new version waits. The name comes from the core, which allows only plain letters in it.
fn place(u: &Update) -> Option<PathBuf> {
    let name = u.file.rsplit('/').next().filter(|n| !n.is_empty() && !u.digest.is_empty() && u.size > 0)?;
    Some(crate::store::folder().join("update").join(name))
}

/// Loads the file and looks whether it is the right one. What was loaded before an interruption is kept and used.
fn load(u: &Update, to: &Path, said: impl Fn(u8)) -> Result<(), &'static str> {
    const CUT: &str = "The connection was lost. What is here already is kept.";
    let fits = |path: &Path| telelink_core::update_fits(path.to_string_lossy().into_owned(), u.digest.clone());
    if fits(to) {
        return Ok(());
    }
    let folder = to.parent().ok_or("There is no folder for it.")?;
    let half = to.with_extension("part");
    // Older versions are of no use any more.
    for old in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| *f != half) {
        let _ = std::fs::remove_file(old);
    }
    std::fs::create_dir_all(folder).map_err(|_| "TeleLink could not write to its folder.")?;
    let here = || std::fs::metadata(&half).map_or(0, |m| m.len());
    if here() < u.size {
        let mut run = curl()
            .args(["--fail", "--location", "--proto-redir", "=https", "--connect-timeout", "20", "--speed-limit", "200", "--speed-time", "40", "--retry", "4", "--continue-at", "-"])
            .args(["--max-filesize", &(u.size + 1).to_string(), "--output"])
            .arg(&half)
            .arg(&u.file)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "curl is missing on this computer.")?;
        let done = loop {
            said((here().min(u.size) * 100 / u.size).min(99) as u8);
            match run.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) => std::thread::sleep(Duration::from_millis(250)),
                Err(_) => break false,
            }
        };
        if !done {
            return Err(CUT);
        }
    }
    if !fits(&half) {
        let _ = std::fs::remove_file(&half);
        return Err("The file was damaged on its way, so it was thrown away.");
    }
    std::fs::rename(&half, to).map_err(|_| "TeleLink could not write to its folder.")
}

/// What is started when this copy has ended.
static NEXT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The very last step of the program: the installer cannot replace what is running.
pub fn go_on() {
    let Some(file) = NEXT.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
    let mut run = Command::new(&file);
    #[cfg(windows)]
    run.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/OPEN=1"]);
    let _ = run.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// Puts the new version in place, or shows it where the user has to do that. Says what is left to do, or nothing
/// if TeleLink only has to end now.
fn install(file: &Path) -> Result<Option<&'static str>, &'static str> {
    let then = |file: PathBuf| *NEXT.lock().unwrap_or_else(PoisonError::into_inner) = Some(file);
    if cfg!(windows) {
        then(file.into());
        return Ok(None);
    }
    if let Some(me) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|_| cfg!(target_os = "linux")) {
        const DENIED: &str = "TeleLink may not change its own file. Download the new version from its page.";
        let new = me.with_extension("new");
        std::fs::copy(file, &new).map_err(|_| DENIED)?;
        #[cfg(unix)]
        std::fs::set_permissions(&new, std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(|_| DENIED)?;
        std::fs::rename(&new, &me).map_err(|_| DENIED)?;
        then(me);
        return Ok(None);
    }
    let packed = file.extension().is_some_and(|e| e == "gz");
    let (open, what) = if cfg!(target_os = "macos") { ("/usr/bin/open", file) } else { ("xdg-open", if packed { file.parent().unwrap_or(file) } else { file }) };
    Command::new(open).arg(what).spawn().map_err(|_| "The new version could not be opened.")?;
    Ok(Some(if cfg!(target_os = "macos") {
        "Close TeleLink, then drag the new one into Applications."
    } else if packed {
        "Close TeleLink, then unpack the new one over it."
    } else {
        "Close TeleLink, then install the package that was opened."
    }))
}

impl TeleLink {
    /// Looks now and then whether it is time to ask.
    pub fn watch_updates(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut wait = 15;
            loop {
                cx.background_executor().timer(Duration::from_secs(wait)).await;
                wait = 1800;
                let look = |this: &mut Self, _: &mut Context<Self>| if let Some(e) = this.engine.as_ref().filter(|e| e.update_due()) { e.look_for_update() };
                if this.update(cx, look).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn ask_for_update(&self, cx: &mut Context<Self>) {
        let Some(e) = self.engine.clone() else { return };
        cx.background_executor().spawn(async move { e.update_answer(ask(), ending().into()) }).detach();
    }

    /// Loads the new version, or installs it once it is here.
    pub fn get_update(&mut self, cx: &mut Context<Self>) {
        let Some((e, u)) = self.engine.clone().and_then(|e| e.update().map(|u| (e, u))) else { return };
        let Some(file) = place(&u) else {
            // The release does not say what the file has to be, so a person has to look at it.
            return crate::files::open_link(&u.file, cx);
        };
        match e.update_step() {
            UpdateStep::Loading { .. } => {}
            UpdateStep::Ready => match install(&file) {
                Ok(Some(left)) => self.tell(left, cx),
                Ok(None) => {
                    self.leave_chat(cx);
                    cx.quit();
                }
                Err(why) => e.set_update_step(UpdateStep::Failed { why: why.into() }),
            },
            UpdateStep::Idle | UpdateStep::Failed { .. } => {
                e.set_update_step(UpdateStep::Loading { percent: 0 });
                std::thread::spawn(move || {
                    let end = load(&u, &file, |percent| e.set_update_step(UpdateStep::Loading { percent }));
                    e.set_update_step(end.map_or_else(|why| UpdateStep::Failed { why: why.into() }, |()| UpdateStep::Ready));
                });
            }
        }
        cx.notify();
    }

    /// After an update: once, what changed.
    pub fn show_news(&mut self) {
        let Some(e) = &self.engine else { return };
        if e.login() != telelink_core::Login::Ready {
            return;
        }
        let waits = e.news_waits();
        e.news_shown();
        if waits {
            // The file this version came from.
            let _ = std::fs::remove_dir_all(crate::store::folder().join("update"));
        }
        if waits && self.sheet.is_none() {
            (self.sheet, self.at) = (Some(Sheet::News(true)), None);
        }
    }

    fn notes(&self, all: &[Note]) -> Vec<AnyElement> {
        let p = self.p;
        all.iter()
            .map(|n| {
                if n.title {
                    div().px(px(12.)).pt(px(12.)).pb(px(2.)).text_size(self.t(15.)).font_weight(FontWeight::SEMIBOLD).child(n.text.clone()).into_any_element()
                } else {
                    div()
                        .px(px(12.))
                        .py(px(4.))
                        .flex()
                        .gap(px(10.))
                        .text_size(self.t(14.))
                        .child(div().flex_none().mt(px(7.)).size(px(6.)).rounded_full().bg(p.accent))
                        .child(div().flex_1().min_w_0().child(n.text.clone()))
                        .into_any_element()
                }
            })
            .collect()
    }

    /// What is new in this version, or in the newer one.
    pub fn news_rows(&self, mine: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let new = self.engine.as_ref().and_then(|e| e.update()).filter(|_| !mine);
        let (version, all) = new.as_ref().map_or_else(|| (telelink_core::my_version(), telelink_core::news()), |u| (u.version.clone(), u.notes.clone()));
        let mut rows = vec![self.title(format!("New in TeleLink {version}"))];
        rows.extend(self.notes(&all));
        if let Some(u) = new {
            if all.is_empty() {
                let page = u.page.clone();
                rows.push(self.deed("news-page", "article", "Read about it on its page", false, cx, move |_, _, cx| crate::files::open_link(&page, cx)));
            }
            rows.push(div().pt(px(10.)).px(px(6.)).pb(px(6.)).flex().justify_center().child(self.get_button(&u, cx)).into_any_element());
        }
        rows
    }

    /// Download, how far that is, and Install, all in the same place.
    fn get_button(&self, u: &Update, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let step = self.engine.as_ref().map(|e| e.update_step()).unwrap_or_default();
        let (says, busy) = match &step {
            UpdateStep::Idle => ("Download".into(), None),
            UpdateStep::Loading { percent } => (format!("{percent} %"), Some(*percent)),
            UpdateStep::Ready => ("Install".into(), None),
            UpdateStep::Failed { .. } => ("Try again".into(), None),
        };
        let what = match step {
            UpdateStep::Ready => format!("Install TeleLink {}", u.version),
            _ => format!("Download TeleLink {}", u.version),
        };
        self.tap("update-get", what)
            .relative()
            .overflow_hidden()
            .flex_none()
            .min_w(px(86.))
            .flex()
            .justify_center()
            .px(px(13.))
            .py(px(7.))
            .rounded_full()
            .map(|d| if busy.is_some() { d.bg(crate::style::alpha(p.accent, 0.18)) } else { d.bg(p.own()).hover(|s| s.opacity(0.85)).text_color(p.on_mine) })
            .children(busy.map(|n| div().absolute().left_0().top_0().bottom_0().w(relative(f32::from(n) / 100.)).bg(crate::style::alpha(p.accent, 0.3))))
            .text_size(self.t(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().relative().child(says))
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.get_update(cx);
            }))
            .into_any_element()
    }

    /// Stands above the chats until the user puts it away.
    pub fn update_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let Some((e, u)) = self.engine.as_ref().and_then(|e| e.update_card().map(|u| (e, u))) else { return div().into_any_element() };
        let second = match e.update_step() {
            UpdateStep::Failed { why } => why,
            UpdateStep::Ready => "Ready to install".into(),
            _ => format!("{} MB", u.size.div_ceil(1_000_000)),
        };
        let first: Vec<_> = u.notes.iter().filter(|n| !n.title).take(3).cloned().collect();
        let more = u.notes.iter().filter(|n| !n.title).count() > first.len();
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(12.))
            .mb(px(6.))
            .rounded(px(20.))
            .bg(p.card)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .pl(px(4.))
                    .child(icon("download-simple-fill", p.accent, 22.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(self.t(15.)).font_weight(FontWeight::SEMIBOLD).truncate().child(format!("TeleLink {}", u.version)))
                            .child(div().text_size(self.t(13.)).text_color(p.muted).child(second)),
                    )
                    .child(self.get_button(&u, cx))
                    .child(self.tap("update-hide", "Not now").flex_none().p(px(5.)).rounded_full().hover(|s| s.opacity(0.7)).child(icon("x", p.muted, 15.)).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(e) = &this.engine {
                            e.hide_update_card();
                        }
                        cx.notify();
                    }))),
            )
            .children(first.into_iter().map(|n| {
                div()
                    .px(px(6.))
                    .flex()
                    .gap(px(8.))
                    .text_size(self.t(13.))
                    .child(div().flex_none().mt(px(7.)).size(px(5.)).rounded_full().bg(p.accent))
                    .child(div().flex_1().min_w_0().child(n.short))
            }))
            .when(more, |d| {
                d.child(
                    self.tap("update-news", "Everything that is new")
                        .px(px(6.))
                        .py(px(3.))
                        .text_size(self.t(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .hover(|s| s.opacity(0.75))
                        .child("Everything that is new")
                        .on_click(cx.listener(|this, _, _, cx| {
                            (this.sheet, this.at) = (Some(Sheet::News(false)), None);
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }
}
