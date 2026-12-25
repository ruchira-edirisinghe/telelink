//! The settings tab. The core says what is on every page; the galleries for looks and tags are drawn here.

use crate::assist::is_ours;
use crate::files;
use crate::sheet::Sheet;
use crate::store;
use crate::style::*;
use crate::wall::DRAWN;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::path::PathBuf;
use telelink_core::*;

pub const MODES: [(&str, &str); 3] = [("system", if cfg!(target_os = "macos") { "Same as macOS" } else { "Same as Windows" }), ("light", "Light"), ("dark", "Dark")];
/// These only do something on a phone.
const PHONE_ONLY: [&str; 2] = ["pref/icon", "pref/background"];
/// Drawn as a gallery above the page.
const DRAWN_HERE: &str = "pref/theme";

impl TeleLink {
    /// Opens a settings page on top of the ones before it.
    pub fn go(&mut self, page: String) {
        if let Some(e) = self.engine.as_ref().filter(|_| !is_ours(&page)) {
            e.open_settings(page.clone());
            if page.starts_with("wallpaper") {
                e.load_wallpapers();
            }
        }
        self.pages.push(page);
    }

    pub fn set_pref(&mut self, name: &str, value: &str, _: &mut Window, cx: &mut Context<Self>) {
        // The answer comes back as a change of the settings and paints the window again.
        if let Some(e) = &self.engine {
            e.set_pref(name.into(), value.into());
        }
        cx.notify();
    }

    fn group(&self, rows: Vec<AnyElement>) -> AnyElement {
        div().rounded(px(20.)).bg(self.p.card).p(px(4.)).children(rows).into_any_element()
    }

    fn setting(&self, id: impl Into<ElementId>, picture: &str, title: &str, detail: &str, danger: bool, more: bool) -> Tap {
        let p = self.p;
        let ink = if danger { p.danger } else { p.text };
        self.tap(id, title.to_owned())
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(46.))
            .px(px(12.))
            .py(px(7.))
            .rounded(px(16.))
            .hover(|s| s.bg(alpha(p.accent, 0.1)))
            .when(!picture.is_empty(), |d| d.child(icon(picture, if danger { ink } else { p.accent }, 20.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_color(ink).font_weight(FontWeight::MEDIUM).child(title.to_owned()))
                    .when(!detail.is_empty(), |d| d.child(div().text_size(self.t(13.)).text_color(p.muted).child(detail.to_owned()))),
            )
            .when(more, |d| d.child(icon("caret-right", p.muted, 13.)))
    }

    pub fn settings(&mut self, e: &Engine, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let id = self.pages.last().cloned().unwrap_or("root".into());
        let page = self.page_of(e, &id);
        let mut out = Vec::new();
        if page.loading {
            out.push(self.note("Reading your settings"));
        }
        match id.as_str() {
            "root" => out.extend(self.me_first(e, cx)),
            "look" => out.push(self.themes(cx)),
            "tags" => out.extend(self.tag_page(e, cx)),
            w if w.starts_with("wallpaper") => out.extend(self.gallery(e, w.strip_prefix("wallpaper/").unwrap_or_default(), cx)),
            _ => {}
        }
        for s in &page.sections {
            let rows: Vec<AnyElement> =
                s.rows.iter().filter(|r| r.id != DRAWN_HERE && !PHONE_ONLY.contains(&r.id.as_str()) && !(self.choices.demo && r.id == "log-out")).map(|r| self.setting_row(&page.id, r, cx)).collect();
            if !s.title.is_empty() && (!rows.is_empty() || s.rows.is_empty()) {
                out.push(self.section(s.title.clone()));
            }
            if !rows.is_empty() {
                out.push(self.group(rows));
            }
            if !s.note.is_empty() {
                out.push(self.note(s.note.replace("Stay connected keeps messages and calls coming in without Google services.", "Messages and calls arrive while TeleLink is open.")));
            }
        }
        if id == "root" {
            let n = e.reconnects().len();
            let state = if e.link_is_slow() { "Reconnecting" } else { "Connected" };
            out.push(self.note(format!(
                "{state}. Reconnected by itself {n} {} since the app opened. TeleLink {}, an independent app that uses the Telegram API.",
                if n == 1 { "time" } else { "times" },
                env!("CARGO_PKG_VERSION")
            )));
        }
        out
    }

    fn setting_row(&self, page: &str, r: &Row, cx: &mut Context<Self>) -> AnyElement {
        let key = SharedString::from(format!("{page}/{}/{}", r.id, r.title));
        let (on_page, id) = (page.to_owned(), r.id.clone());
        match &r.kind {
            RowKind::Toggle { on } => {
                let on = *on;
                self.setting(key, &r.icon, &r.title, &r.detail, false, false)
                    .child(self.switch(on))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_setting(&on_page, &id, vec![if on { "0" } else { "1" }.into()], window, cx);
                    }))
                    .into_any_element()
            }
            RowKind::Link { page } => {
                let to = page.clone();
                self.setting(key, &r.icon, &r.title, &r.detail, false, true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match to.strip_prefix("open:") {
                            Some(url) => files::open_link(url, cx),
                            None => this.go(to.clone()),
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            }
            RowKind::Info => self.setting(key, &r.icon, &r.title, &r.detail, false, false).cursor_default().into_any_element(),
            RowKind::Action { confirm, danger } => {
                let (now, sheet) = (confirm.is_empty(), Sheet::Setting(on_page.clone(), Box::new(r.clone())));
                self.setting(key, &r.icon, &r.title, &r.detail, *danger, !danger)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if now {
                            this.set_setting(&on_page, &id, vec![], window, cx);
                        } else {
                            this.open_sheet(sheet.clone(), window, cx);
                        }
                    }))
                    .into_any_element()
            }
            _ => {
                let sheet = Sheet::Setting(on_page, Box::new(r.clone()));
                self.setting(key, &r.icon, &r.title, &r.detail, false, true).on_click(cx.listener(move |this, _, window, cx| this.open_sheet(sheet.clone(), window, cx))).into_any_element()
            }
        }
    }

    fn me_first(&self, e: &Engine, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let me = e.my_id();
        let name = Some(e.my_name()).filter(|n| !n.is_empty()).unwrap_or("You".into());
        let photo = e.chat(me).and_then(|c| c.avatar);
        let n = self.choices.accounts.len();
        let mut out = vec![
            self.row("profile", "My profile", false)
                .p(px(14.))
                .child(face(&p, me, &name, photo.as_deref(), 62., false))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().text_size(self.t(20.)).font_weight(FontWeight::BOLD).child(name))
                        .child(div().text_size(self.t(14.)).text_color(p.muted).child(if self.choices.demo { "Looking around with sample chats" } else { "Edit your profile" })),
                )
                .child(self.soft("my-photo", "camera", "Change your photo").on_click(cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.new_photo(window, cx);
                })))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go("profile".into());
                    cx.notify();
                }))
                .into_any_element(),
            self.group(vec![
                self.setting("accounts", "user-circle", "Accounts", &if n > 1 { format!("{n} accounts. Hold your picture to switch") } else { "Add another one".into() }, false, true)
                    .on_click(cx.listener(|this, _, window, cx| this.open_sheet(Sheet::Accounts, window, cx)))
                    .into_any_element(),
            ]),
        ];
        if self.choices.demo {
            out.push(
                self.tap("leave-demo", "Leave sample chats")
                    .p(px(14.))
                    .rounded(px(20.))
                    .bg(p.mine)
                    .text_color(white())
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icon("sign-out", rgb(0xFFFFFF), 21.))
                    .child(div().child(div().font_weight(FontWeight::SEMIBOLD).child("Leave sample chats")).child(div().text_size(self.t(14.)).text_color(p.mine_muted).child("Go to the login screen")))
                    .on_click(cx.listener(|this, _, window, cx| this.leave_demo(window, cx)))
                    .into_any_element(),
            );
        }
        out
    }

    fn new_photo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_photo(window, cx, |this, f, _, _| {
            if let Some(e) = &this.engine {
                e.set_photo(f.to_string_lossy().into_owned());
            }
        });
    }

    /// Lets the user pick a picture and hands over a copy the app may keep.
    fn choose_photo(&mut self, window: &mut Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Use this picture".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(all))) = asked.await else { return };
            let Some(from) = all.into_iter().next() else { return };
            let made = cx
                .background_executor()
                .spawn(async move {
                    let folder = store::folder().join("pictures");
                    std::fs::create_dir_all(&folder).ok()?;
                    let to = folder.join(format!("{}.jpg", chrono::Local::now().timestamp_millis()));
                    let picture = if files::is_photo(&from) { image::open(&from).ok()? } else { return None };
                    let picture = if picture.width().max(picture.height()) > 2560 { picture.resize(2560, 2560, image::imageops::FilterType::Triangle) } else { picture };
                    picture.to_rgb8().save(&to).ok()?;
                    Some(to)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                match made {
                    Some(f) => then(this, f, window, cx),
                    None => this.tell("That picture could not be read.", cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Small live pictures of each theme.
    pub fn themes(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = self.pref("theme");
        let dark = self.p.dark;
        div()
            .flex()
            .flex_wrap()
            .justify_center()
            .gap(px(8.))
            .children(THEMES.map(|(id, name)| {
                let (p, on) = (palette(id, dark, true), now == id);
                self.tap(id, format!("{name} colours"))
                    .p(px(3.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        div()
                            .relative()
                            .w(px(72.))
                            .h(px(94.))
                            .rounded(px(19.))
                            .overflow_hidden()
                            .bg(linear_gradient(135., linear_color_stop(mix(p.base, p.sea, 0.9), 0.), linear_color_stop(mix(p.base, p.sand, 0.9), 1.)))
                            .child(div().absolute().left(px(8.)).top(px(28.)).w(px(38.)).h(px(17.)).rounded_full().bg(p.theirs))
                            .child(div().absolute().right(px(8.)).top(px(52.)).w(px(42.)).h(px(17.)).rounded_full().bg(p.mine))
                            .when(on, |d| d.child(self.chosen(&p))),
                    )
                    .child(div().text_size(px(13.)).when(on, |d| d.font_weight(FontWeight::BOLD)).child(name))
                    .on_click(cx.listener(move |this, _, window, cx| this.set_pref("theme", id, window, cx)))
            }))
            .into_any_element()
    }

    fn chosen(&self, p: &Palette) -> Div {
        div().absolute().top(px(6.)).right(px(6.)).size(px(22.)).rounded_full().bg(p.accent).flex().items_center().justify_center().child(icon("check-bold", p.on_accent, 13.))
    }

    fn tag_page(&self, e: &Engine, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if self.tags.is_empty() {
            out.push(self.nothing("art_empty", "Sort chats your way", "Put \"Work\" on work chats and \"Friends\" on friends. One chat can have several tags."));
        } else {
            out.push(self.group(
                self.tags
                    .iter()
                    .map(|t| {
                        let (id, n) = (t.id, e.chats(Filter::Tag { id: t.id }).len());
                        self.tag_row(t, false, Some(if n == 1 { "1 chat".into() } else { format!("{n} chats") }))
                            .on_click(cx.listener(move |this, _, window, cx| this.open_sheet(Sheet::TagEdit(id), window, cx)))
                            .into_any_element()
                    })
                    .collect(),
            ));
        }
        let grouped = self.on("group-tags");
        out.push(self.group(vec![
            self.setting("new-tag", "plus", "New tag", "", false, false).on_click(cx.listener(|this, _, window, cx| this.open_sheet(Sheet::TagEdit(0), window, cx))).into_any_element(),
            self.setting("group-tags", "sort-ascending", "Group my chats by tag", "", false, false)
                .child(self.switch(grouped))
                .on_click(cx.listener(move |this, _, window, cx| this.set_pref("group-tags", if grouped { "0" } else { "1" }, window, cx)))
                .into_any_element(),
        ]));
        out.push(self.ideas(None, cx));
        out.push(self.note(concat!("Only you see your tags. They are kept on this ", pc!(), ", not on Telegram. To sort chats on all your devices, use Chat folders.")));
        out
    }

    /// Wallpapers for all chats (""), the first screen ("home") or one chat.
    fn gallery(&mut self, e: &Engine, place: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let all = e.wallpapers();
        e.want_files(all.iter().map(|w| w.thumb_file).filter(|f| *f != 0).collect());
        let picked = e.picked_wallpaper(place.into());
        let now = if place.is_empty() { e.pref("wallpaper".into()) } else { picked };
        let drawn = |id: &str| Wallpaper { id: id.into(), ..Default::default() };
        let mut tiles: Vec<(String, String, Option<Wallpaper>)> = Vec::new();
        match place {
            "" => {}
            "home" => tiles.push((String::new(), "Theme colours".into(), Some(drawn("water")))),
            _ => tiles.push((String::new(), "As other chats".into(), Some(e.wallpaper(String::new())))),
        }
        let own = now.strip_prefix("file:").map(|f| Wallpaper { id: now.clone(), path: Some(f.into()), ..Default::default() });
        tiles.push(("photo".into(), "Your photo".into(), own));
        tiles.extend(DRAWN.map(|(id, name)| (id.to_owned(), name.to_owned(), Some(drawn(id)))));
        tiles.extend(all.into_iter().map(|w| (w.id.clone(), String::new(), Some(w))));
        let made: Vec<AnyElement> = tiles
            .into_iter()
            .enumerate()
            .map(|(i, (id, name, w))| {
                let on = if id == "photo" { now.starts_with("file:") } else { now == id };
                let picture = w.and_then(|w| self.wall(&w, true, false, cx));
                let to = place.to_owned();
                let label = if name.is_empty() { format!("Telegram wallpaper {}", i + 1) } else { name.clone() };
                self.tap(("wall", i), label)
                    .relative()
                    .w(px(104.))
                    .h(px(136.))
                    .rounded(px(20.))
                    .overflow_hidden()
                    .bg(p.card)
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match picture {
                        Some(f) => d.child(img(f).size_full().rounded(px(20.)).object_fit(ObjectFit::Cover)),
                        None if id == "photo" => d.child(icon("image-fill", p.accent, 28.)),
                        None => d,
                    })
                    .when(!name.is_empty(), |d| {
                        d.child(
                            div().absolute().bottom(px(6.)).left_0().right_0().flex().justify_center().child(div().px(px(8.)).py(px(3.)).rounded_full().bg(p.solid).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).child(name)),
                        )
                    })
                    .when(on, |d| d.child(self.chosen(&p)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if id == "photo" {
                            let to = to.clone();
                            this.choose_photo(window, cx, move |this, f, _, _| this.use_wall(&to, format!("file:{}", f.to_string_lossy())));
                        } else {
                            this.use_wall(&to, id.clone());
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        vec![
            div().flex().flex_wrap().justify_center().gap(px(8.)).children(made).into_any_element(),
            self.note(match place {
                "" => "To give one chat its own wallpaper, open the chat, click its name and choose Wallpaper.",
                "home" => "It is calmed down a little, so titles stay readable.",
                _ => concat!("Only you see it, on this ", pc!(), "."),
            }),
        ]
    }

    fn use_wall(&mut self, place: &str, id: String) {
        let Some(e) = &self.engine else { return };
        let before = e.picked_wallpaper(place.into());
        e.set_wallpaper(place.into(), id.clone());
        // Every own picture is copied for one place only, so nothing else uses the old one.
        if let Some(old) = before.strip_prefix("file:").filter(|_| before != id).map(PathBuf::from)
            && old.starts_with(store::folder().join("pictures"))
        {
            let _ = std::fs::remove_file(old);
        }
    }
}
