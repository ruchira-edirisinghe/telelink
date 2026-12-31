#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// The nested elements of a whole window go deeper than the usual limit.
#![recursion_limit = "512"]

extern crate gpui_kit as gpui;

/// What people call the computer TeleLink runs on.
#[cfg(target_os = "macos")]
macro_rules! pc {
    () => {
        "Mac"
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! pc {
    () => {
        "PC"
    };
}

mod alert;
mod api;
mod assist;
mod attach;
mod aura;
mod call;
mod chat;
mod doing;
mod drop;
mod editor;
mod files;
mod find;
mod guard;
mod line;
mod lively;
mod lock;
mod more;
mod part;
mod picker;
mod react;
mod settings;
mod sheet;
mod sound;
mod stay;
mod store;
mod style;
mod update;
mod wall;
mod welcome;
mod window;
mod wire;
mod zoom;

use gpui_kit::component::TitleBar;
use gpui_kit::*;
use std::borrow::Cow;

#[derive(rust_embed::RustEmbed)]
#[folder = "../assets"]
#[include = "icons/*.svg"]
#[include = "fonts/*.ttf"]
#[include = "art/*.webp"]
#[include = "brand/icon.png"]
#[include = "brand/*.svg"]
#[include = "scenes/*.webp"]
#[include = "doodles.svg"]
struct Files;

/// One of the fonts that come with TeleLink.
pub fn font(name: &str) -> Cow<'static, [u8]> {
    Files::get(&format!("fonts/{name}.ttf")).map(|f| f.data).unwrap_or_default()
}

/// The pattern behind the chats.
pub fn doodles() -> Cow<'static, [u8]> {
    Files::get("doodles.svg").map(|f| f.data).unwrap_or_default()
}

impl AssetSource for Files {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Files::get(path) {
            Some(file) => Ok(Some(file.data)),
            // The toolkit's own icons, such as the window buttons.
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(Files::iter().filter(|f| f.starts_with(path)).map(|f| f.to_string().into()).collect())
    }
}

/// The bar at the top of a Mac's screen, with the keys people expect there.
#[cfg(target_os = "macos")]
fn menu(cx: &mut App) {
    actions!(telelink, [Hide, HideOthers, ShowAll, Minimize, CloseWindow, OpenWindow, Quit]);
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Quit, cx| cx.quit());
    // Later, because the window that has the key is borrowed right now.
    fn front(cx: &mut App, what: fn(&mut Window, &mut App)) {
        cx.defer(move |cx| {
            if let Some(w) = cx.active_window() {
                let _ = w.update(cx, |_, window, cx| what(window, cx));
            }
        });
    }
    cx.on_action(|_: &Minimize, cx| front(cx, |w, _| w.minimize_window()));
    cx.on_action(|_: &CloseWindow, cx| front(cx, stay::close));
    cx.on_action(|_: &OpenWindow, cx| stay::show(cx));
    cx.bind_keys([
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    cx.set_menus([
        Menu::new("TeleLink").items([
            MenuItem::action("Hide TeleLink", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit TeleLink", Quit),
        ]),
        Menu::new("Window").items([MenuItem::action("Minimise", Minimize), MenuItem::action("Close", CloseWindow), MenuItem::separator(), MenuItem::action("Open TeleLink", OpenWindow)]),
    ]);
}

/// Closing the window does not end TeleLink, so there is a key that does.
#[cfg(not(target_os = "macos"))]
fn keys(cx: &mut App) {
    actions!(telelink, [Quit]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.bind_keys([KeyBinding::new("ctrl-q", Quit, None)]);
}

fn main() {
    guard::harden();
    // Started by an AI assistant, to talk to the TeleLink that is open.
    let words: Vec<String> = std::env::args().skip(1).collect();
    if assist::go_between(&words) {
        return;
    }
    // The chat database belongs to one running copy. Tests start several with sample chats.
    if cfg!(not(feature = "driver")) && alert::already_open() {
        return;
    }
    store::sweep_outbox();
    let app = gpui_kit::application().with_assets(Files);
    // A click on the icon in the Dock while the window is closed.
    #[cfg(target_os = "macos")]
    app.on_reopen(stay::show);
    app.run(|cx| {
        gpui_kit::init(cx);
        cx.text_system().add_fonts(Files::iter().filter(|f| f.starts_with("fonts/")).filter_map(|f| Files::get(&f)).map(|f| f.data).collect()).ok();
        #[cfg(target_os = "macos")]
        menu(cx);
        #[cfg(not(target_os = "macos"))]
        keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        // macOS ends the program without coming back here. The window is gone by the time this runs.
        #[cfg(target_os = "macos")]
        cx.on_app_quit(|_| async { guard::leave() }).detach();
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some("TeleLink".into()), ..TitleBar::title_bar_options() }),
            window_bounds: Some(WindowBounds::centered(None, size(px(1180.), px(780.)), cx)),
            window_min_size: Some(size(px(part::LEAST), px(560.))),
            ..TitleBar::window_options()
        };
        let opened = gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| window::TeleLink::new(window, cx)));
        cx.spawn(async move |cx| {
            let (window, _) = opened.await?;
            cx.update(|cx| stay::begin(window.into(), cx));
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    #[cfg(windows)]
    stay::leave();
    guard::leave();
}
