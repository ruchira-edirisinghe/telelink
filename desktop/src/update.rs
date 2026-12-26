//! Asking GitHub for the newest version. The core decides when, and what the answer means.

use crate::style::icon;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::process::Command;
use std::time::Duration;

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

/// The answer, or nothing without a connection. Every system comes with curl, so TeleLink needs no web library.
fn ask() -> String {
    // Tests of the window bring their own answer.
    #[cfg(feature = "driver")]
    if let Some(file) = std::env::var_os("TELELINK_RELEASE") {
        return std::fs::read_to_string(file).unwrap_or_default();
    }
    // With its whole path, so no other program of that name is started.
    let mut run = if cfg!(windows) {
        Command::new(std::path::Path::new(&std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join("curl.exe"))
    } else {
        Command::new("/usr/bin/curl")
    };
    run.args(["--disable", "--silent", "--fail", "--proto", "=https", "--max-time", "20", "--max-filesize", "1000000", "--user-agent", "TeleLink", &telelink_core::update_source()]);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut run, 0x0800_0000);
    run.output().ok().filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default()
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

    /// Stands above the chats until the user puts it away.
    pub fn update_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let Some(u) = self.engine.as_ref().and_then(|e| e.update_card()) else { return div().into_any_element() };
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .p(px(12.))
            .pl(px(16.))
            .mb(px(6.))
            .rounded(px(20.))
            .bg(p.card)
            .child(icon("download-simple-fill", p.accent, 22.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(self.t(15.)).font_weight(FontWeight::SEMIBOLD).truncate().child("New version"))
                    .child(div().text_size(self.t(13.)).text_color(p.muted).truncate().child(format!("TeleLink {}", u.version))),
            )
            .child(
                self.tap("update-get", "Download the new version")
                    .flex_none()
                    .px(px(13.))
                    .py(px(7.))
                    .rounded_full()
                    .bg(p.own())
                    .hover(|s| s.opacity(0.85))
                    .text_color(p.on_mine)
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Download")
                    .on_click(cx.listener(move |_, _, _, cx| crate::files::open_link(&u.file, cx))),
            )
            .child(self.tap("update-hide", "Not now").flex_none().p(px(5.)).rounded_full().hover(|s| s.opacity(0.7)).child(icon("x", p.muted, 15.)).on_click(cx.listener(|this, _, _, cx| {
                if let Some(e) = &this.engine {
                    e.hide_update_card();
                }
                cx.notify();
            })))
            .into_any_element()
    }
}
