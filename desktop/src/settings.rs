//! The settings tab. The core says what is on every page; the galleries for looks and tags are drawn here.

use crate::assist::is_ours;
use crate::files;
use crate::sheet::Sheet;
use crate::store;
use crate::style::*;
use crate::wall::DRAWN;
use crate::wall;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::path::PathBuf;
use std::time::Instant;
use telelink_core::*;

/// These only do something on a phone.
const PHONE_ONLY: [&str; 2] = ["pref/icon", "pref/background"];
impl TeleLink {
    /// Opens a settings page on top of the ones before it.
    pub fn go(&mut self, page: String) {
        if let Some(e) = self.engine.as_ref().filter(|_| !is_ours(&page)) {
            e.open_settings(page.clone());
            if page.starts_with("wallpaper") {
                e.load_wallpapers();
            }
            if page == "profile" {
                e.load_pictures(e.my_id());
                self.slide = (0, Instant::now());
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

    pub fn save_settings(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.x.settings_window, true) {
            return;
        }
        let asked = cx.prompt_for_new_path(&crate::files::downloads(), Some("TeleLink settings.json"));
        cx.spawn_in(window, async move |this, cx| {
            let asked = asked.await;
            let _ = this.update(cx, |this, _| this.x.settings_window = false);
            let Ok(Ok(Some(to))) = asked else { return };
            let said = std::fs::write(&to, text).map_or_else(|e| format!("It could not be saved: {e}"), |()| "Saved. Open it in TeleLink on your other device: Settings, Settings file".into());
            let _ = this.update(cx, |this, cx| this.tell(said, cx));
        })
        .detach();
    }

    pub fn load_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.x.settings_window, true) {
            return;
        }
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Use these settings".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let asked = asked.await;
            let _ = this.update(cx, |this, _| this.x.settings_window = false);
            let Ok(Ok(Some(all))) = asked else { return };
            let Some(from) = all.into_iter().next() else { return };
            // Somebody may pick a film by mistake, so only the beginning is read.
            let mut text = Vec::new();
            let read = std::fs::File::open(&from).and_then(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, 1 << 20), &mut text));
            let _ = this.update_in(cx, |this, window, cx| {
                let text = String::from_utf8_lossy(&text).into_owned();
                let done = match (&this.engine, read) {
                    (_, Err(e)) => Carried { good: false, said: format!("The file could not be read: {e}") },
                    (Some(e), _) => e.use_settings_file(text),
                    (None, _) => crate::store::use_settings(text),
                };
                if done.good && !this.choices.welcomed {
                    this.welcomed(window, cx);
                }
                this.paint(window, cx);
                this.tell(done.said, cx);
            });
        })
        .detach();
    }

    /// The rows of one part of a page, with its title and note.
    pub fn boxed(&self, page: &str, s: &Section, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rows: Vec<AnyElement> = s.rows.iter().map(|r| self.setting_row(page, r, cx)).collect();
        let mut out = Vec::new();
        if !s.title.is_empty() && !rows.is_empty() {
            out.push(self.section(s.title.clone()));
        }
        if !rows.is_empty() {
            out.push(self.group(rows));
        }
        if !s.note.is_empty() {
            out.push(self.note(s.note.clone()));
        }
        out
    }

    fn group(&self, rows: Vec<AnyElement>) -> AnyElement {
        div().rounded(px(20.)).bg(self.p.card).shadow(resting(&self.p)).p(px(4.)).children(rows).into_any_element()
    }

    /// White on a coloured tile, so the main settings are found by their colour too.
    fn tile(&self, picture: &str, tint: u8) -> Div {
        div().size(px(32.)).flex_none().rounded(px(10.)).bg(tile(tint)).flex().items_center().justify_center().child(icon(picture, rgb(0xFFFFFF), 19.))
    }

    fn setting(&self, id: impl Into<ElementId>, picture: &str, title: &str, detail: &str, danger: bool, more: bool) -> Tap {
        let p = self.p;
        let ink = if danger { p.danger } else { p.text };
        let state = detail.strip_prefix("state:").map(|s| s == "on");
        let (title, detail) = (crate::more::human(title), if state.is_some() { String::new() } else { crate::more::human(detail) });
        self.tap(id, title.clone())
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(46.))
            .px(px(12.))
            .py(px(7.))
            .rounded(px(16.))
            .hover(|s| s.bg(alpha(p.accent, 0.1)))
            .map(|d| match picture.split_once('#') {
                Some((name, tint)) => d.child(self.tile(name, tint.parse().unwrap_or(0))),
                None if picture.starts_with("face:") => {
                    let who = picture[5..].parse().unwrap_or(0);
                    let one = self.engine.as_ref().map(|e| e.person(who));
                    d.children(one.map(|o| face(&p, who, if o.name.is_empty() { &title } else { &o.name }, o.avatar.as_deref(), 34., o.online)))
                }
                None if picture.is_empty() => d,
                None => d.child(icon(picture, if danger { ink } else { p.accent }, 20.)),
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().flex().items_center().gap(px(9.)).child(div().min_w_0().text_color(ink).font_weight(FontWeight::MEDIUM).child(title)).children(state.map(|on| {
                        div()
                            .flex_none()
                            .px(px(9.))
                            .py(px(2.))
                            .rounded_full()
                            .bg(rgb(if on { 0x1B7F3B } else { 0xC62F2F }))
                            .text_color(rgb(0xFFFFFF))
                            .text_size(px(11.))
                            .line_height(px(15.))
                            .font_weight(FontWeight::BOLD)
                            .child(if on { "ACTIVE" } else { "INACTIVE" })
                    })))
                    .when(!detail.is_empty(), |d| d.child(div().text_size(self.t(13.)).text_color(p.muted).child(detail))),
            )
            .when(more, |d| d.child(icon("caret-right", p.muted, 13.)))
    }

    /// What the search over the settings found.
    fn hits(&self, e: &Engine, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut all = e.search_settings(query.into());
        let low = query.to_lowercase();
        if ["assistants", "ai", "mcp", "rules"].iter().any(|w| w.starts_with(&low)) {
            all.insert(0, SettingHit { page: "ai".into(), row: String::new(), title: "AI assistants".into(), path: String::new(), icon: "sparkle".into() });
        }
        all.retain(|h| !PHONE_ONLY.contains(&h.row.as_str()) && !(self.choices.demo && h.row == "log-out"));
        if all.is_empty() {
            return vec![self.nothing("art_empty", "Nothing found", "Try another word, such as sound or font.")];
        }
        let rows = all.into_iter().take(40).enumerate().map(|(i, h)| {
            self.setting(("hit", i), &h.icon, &h.title, &h.path, false, true)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.search.update(cx, |s, cx| s.set_value("", window, cx));
                    this.pages.clear();
                    if h.page != "root" {
                        this.go(h.page.clone());
                    }
                    // It is lit for a moment, so nobody has to look for it again.
                    this.lit_row = Some(h.row.clone());
                    this.later(2200, cx, |this, _| this.lit_row = None);
                    cx.notify();
                }))
                .into_any_element()
        }).collect();
        vec![self.group(rows)]
    }

    /// The picture and the sentence at the top of a page.
    fn intro(&self, page: &Page) -> Option<AnyElement> {
        (!page.intro.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .px(px(20.))
                .pb(px(8.))
                .when(!page.picture.is_empty(), |d| d.child(art(&page.picture, 112.)))
                .child(div().text_center().text_size(self.t(14.)).text_color(self.p.muted).child(page.intro.clone()))
                .into_any_element()
        })
    }

    /// A ring with what takes how much, and the words to it.
    fn ring(&mut self, parts: &[Slice], cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let colors: Vec<(i64, u32)> = parts.iter().enumerate().map(|(i, s)| (s.value, slice(p.dark, i))).collect();
        let all: i64 = parts.iter().map(|s| s.value).sum();
        let picture = self.drawn(format!("ring|{colors:?}"), cx, move || wall::ring(&colors, 300));
        div()
            .p(px(14.))
            .flex()
            .items_center()
            .gap(px(18.))
            .child(
                div()
                    .relative()
                    .size(px(116.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(picture.map(|i| img(i).absolute().inset_0().size_full()))
                    .child(div().text_size(self.t(16.)).font_weight(FontWeight::BOLD).child(crate::chat::size_name(all))),
            )
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(7.)).children(parts.iter().enumerate().map(|(i, s)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(self.t(13.))
                    .child(div().size(px(9.)).flex_none().rounded_full().bg(rgb(slice(p.dark, i))))
                    .child(div().flex_1().min_w_0().child(s.label.clone()))
                    .child(div().flex_none().text_color(p.muted).child(s.shown.clone()))
            })))
            .into_any_element()
    }

    /// All answers next to each other, if they are few and short.
    fn segments(&self, key: SharedString, page: &str, r: &Row, options: &[Pick], selected: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        div()
            .px(px(12.))
            .py(px(9.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .when(!r.icon.is_empty(), |d| d.child(icon(&r.icon, p.accent, 20.)))
                    .child(div().font_weight(FontWeight::MEDIUM).child(r.title.clone())),
            )
            .child(div().p(px(3.)).rounded(px(15.)).bg(alpha(p.muted, 0.16)).flex().children(options.iter().map(|o| {
                let on = o.value == selected;
                let (page, id, value) = (page.to_owned(), r.id.clone(), o.value.clone());
                self.tap(SharedString::from(format!("{key}/{}", o.value)), format!("{}: {}", r.title, o.label))
                    .flex_1()
                    .min_w_0()
                    .h(px(34.))
                    .px(px(4.))
                    .rounded(px(12.))
                    .flex()
                    .items_center()
                    .justify_center()
                    // They share one line, so they grow less than the rest.
                    .text_size(px(13. * self.scale.min(1.1)))
                    .font_weight(FontWeight::SEMIBOLD)
                    .map(|d| if on { d.bg(p.accent).text_color(p.on_accent) } else { d.hover(|s| s.bg(alpha(p.muted, 0.14))) })
                    .child(o.label.clone())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_setting(&page, &id, vec![value.clone()], window, cx);
                    }))
            })))
            .into_any_element()
    }

    /// Sizes from small to large, as steps on a line.
    fn steps(&self, key: SharedString, page: &str, r: &Row, options: &[Pick], selected: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let now = options.iter().position(|o| o.value == selected).unwrap_or(0);
        let last = options.len().saturating_sub(1);
        div()
            .px(px(12.))
            .py(px(9.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icon(&r.icon, p.accent, 20.))
                    .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(r.title.clone()))
                    .child(div().text_size(self.t(13.)).text_color(p.muted).child(r.detail.clone())),
            )
            .child(
                div().mt(px(6.)).flex().items_center().gap(px(8.)).child(div().text_size(px(13.)).text_color(p.muted).child("A")).child(div().relative().flex_1().h(px(30.)).flex().items_center().children(options.iter().enumerate().map(|(i, o)| {
                    let (page, id, value) = (page.to_owned(), r.id.clone(), o.value.clone());
                    let line = |on: bool, hidden: bool| div().flex_1().h(px(4.)).bg(if hidden { transparent_black() } else if on { p.accent.into() } else { Hsla::from(alpha(p.muted, 0.3)) });
                    let (size, color) = if i == now { (18., p.accent) } else if i < now { (8., p.accent) } else { (8., mix(p.solid, p.muted, 0.6)) };
                    self.tap(SharedString::from(format!("{key}/{}", o.value)), format!("{}: {}", r.title, o.label))
                        .flex_1()
                        .h_full()
                        .flex()
                        .items_center()
                        .child(line(i <= now, i == 0))
                        .child(div().size(px(size)).flex_none().rounded_full().bg(color))
                        .child(line(i < now, i == last))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set_setting(&page, &id, vec![value.clone()], window, cx);
                        }))
                }))).child(div().text_size(px(22.)).text_color(p.muted).child("A")),
            )
            .into_any_element()
    }

    /// Every font shows itself.
    fn fonts(&self, page: &str, r: &Row, options: &[Pick], selected: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        div()
            .p(px(8.))
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(options.iter().map(|o| {
                let on = o.value == selected;
                let (page, id, value) = (page.to_owned(), r.id.clone(), o.value.clone());
                self.tap(SharedString::from(format!("font/{}", o.value)), format!("Font: {}", o.label))
                    .w(px(95.))
                    .py(px(10.))
                    .rounded(px(16.))
                    .bg(alpha(p.accent, if on { 0.2 } else { 0. }))
                    .hover(|s| s.bg(alpha(p.accent, if on { 0.24 } else { 0.1 })))
                    .font_family(family(&o.value))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.))
                    .child(div().text_size(px(25.)).line_height(px(32.)).font_weight(FontWeight::SEMIBOLD).text_color(if on { p.accent } else { p.text }).child("Aa"))
                    .child(div().text_size(px(12.)).text_center().text_color(if on { p.accent } else { p.muted }).child(o.label.clone()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_setting(&page, &id, vec![value.clone()], window, cx);
                    }))
            }))
            .into_any_element()
    }

    /// Two bubbles on the chosen background, to see what a choice does.
    fn sample(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let (big, sharp) = (px(self.corners), px(0.));
        let say = |text: &'static str| div().px(px(12.)).py(px(7.)).text_size(self.t(15.)).child(text);
        let (theirs, mine) = (
            say("How does this look?").bg(p.theirs).rounded_r(big).rounded_tl(big).rounded_bl(sharp),
            say("Very nice!").bg(p.own()).text_color(p.on_mine).rounded_l(big).rounded_tr(big).rounded_br(sharp),
        );
        div()
            .relative()
            .h(px(128.))
            .rounded(px(20.))
            .overflow_hidden()
            .child(self.behind("", 20., cx))
            .child(div().relative().size_full().px(px(14.)).flex().flex_col().justify_center().gap(px(8.)).child(div().flex().child(theirs)).child(div().flex().justify_end().child(mine)))
            .into_any_element()
    }

    pub fn settings(&mut self, e: &Engine, page: Option<&Page>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let id = self.pages.last().cloned().unwrap_or("root".into());
        let Some(page) = page else { return vec![] };
        let query = self.search.read(cx).value().trim().to_owned();
        if id == "root" && !query.is_empty() {
            return self.hits(e, &query, cx);
        }
        let mut out: Vec<AnyElement> = self.intro(page).into_iter().collect();
        if page.loading {
            out.push(self.note("Reading your settings"));
        }
        match id.as_str() {
            "root" => out.extend(self.me_first(cx)),
            "profile" => out.extend(self.my_pictures(e, cx)),
            "look" => {
                out.push(self.sample(cx));
                out.push(self.themes(cx));
            }
            "look-more" => out.push(self.sample(cx)),
            "tags" => out.extend(self.tag_page(e, cx)),
            w if w.starts_with("wallpaper") => out.extend(self.gallery(e, w.strip_prefix("wallpaper/").unwrap_or_default(), cx)),
            _ => {}
        }
        for s in &page.sections {
            let mut rows: Vec<AnyElement> =
                s.rows.iter().filter(|r| !PHONE_ONLY.contains(&r.id.as_str()) && !(self.choices.demo && r.id == "log-out")).map(|r| self.setting_row(&page.id, r, cx)).collect();
            if !s.chart.is_empty() {
                rows.insert(0, self.ring(&s.chart, cx));
            }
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
            out.push(self.note(format!("TeleLink {}, an independent app that uses the Telegram API.", env!("CARGO_PKG_VERSION"))));
        }
        out
    }

    fn setting_row(&self, page: &str, r: &Row, cx: &mut Context<Self>) -> AnyElement {
        let to = if let RowKind::Link { page } = &r.kind { page.as_str() } else { "" };
        let key = SharedString::from(format!("{page}/{}/{}{to}", r.id, r.title));
        let (on_page, id) = (page.to_owned(), r.id.clone());
        let lit = self.lit_row.as_deref() == Some(r.id.as_str()) && !r.id.is_empty();
        let row = self.setting_line(page, r, key, on_page, id, cx);
        if lit { div().rounded(px(16.)).bg(alpha(self.p.accent, 0.25)).child(row).into_any_element() } else { row }
    }

    fn setting_line(&self, page: &str, r: &Row, key: SharedString, on_page: String, id: String, cx: &mut Context<Self>) -> AnyElement {
        match &r.kind {
            RowKind::Choice { options, selected } if r.id == "pref/font" => self.fonts(page, r, options, selected, cx),
            RowKind::Choice { options, selected } if r.id == "pref/text" => self.steps(key, page, r, options, selected, cx),
            RowKind::Choice { options, selected } if options.len() < 5 && options.iter().map(|o| o.label.chars().count()).sum::<usize>() < 27 => self.segments(key, page, r, options, selected, cx),
            RowKind::Toggle { on } if r.id == "app-lock" && !*on => self
                .setting(key, &r.icon, &r.title, &r.detail, false, false)
                .child(self.switch(false))
                .on_click(cx.listener(|this, _, window, cx| this.lock_wanted(window, cx)))
                .into_any_element(),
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
                let picture = if r.tint > 0 { format!("{}#{}", r.icon, r.tint) } else { r.icon.clone() };
                self.setting(key, &picture, &r.title, &r.detail, false, true)
                    .on_click(cx.listener(move |this, _, window, cx| this.lead(to.clone(), window, cx)))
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

    fn me_first(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let (me, name, photo) = self.me();
        let n = self.choices.accounts.len();
        let mut out = vec![
            self.row("profile", "My profile", false)
                .bg(p.card)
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
                self.setting("accounts", "user-circle#1", "Accounts", &if n > 1 { format!("{n} accounts. Hold your picture to switch") } else { "Add another one".into() }, false, true)
                    .on_click(cx.listener(|this, _, window, cx| this.open_sheet(Sheet::Accounts, window, cx)))
                    .into_any_element(),
            ]),
        ];
        if self.choices.demo {
            out.push(
                self.tap("leave-demo", "Leave sample chats")
                    .p(px(14.))
                    .rounded(px(20.))
                    .bg(p.own())
                    .text_color(p.on_mine)
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icon("sign-out", p.on_mine, 21.))
                    .child(div().child(div().font_weight(FontWeight::SEMIBOLD).child("Leave sample chats")).child(div().text_size(self.t(14.)).text_color(p.mine_muted).child("Go to the login screen")))
                    .on_click(cx.listener(|this, _, window, cx| this.leave_demo(window, cx)))
                    .into_any_element(),
            );
        }
        out
    }

    /// The user's own pictures, and what can be done with the one on the screen.
    fn my_pictures(&mut self, e: &Engine, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let (me, name, photo) = self.me();
        let all = e.pictures(me);
        let slides = self.slides(e, me, 334., cx);
        let top = match slides {
            Some(s) => s,
            None => div().flex().justify_center().py(px(8.)).child(face(&p, me, &name, photo.as_deref(), 120., false)).into_any_element(),
        };
        let mut rows = vec![
            self.setting("change-picture", "camera", if all.is_empty() { "Add a profile picture" } else { "Add another picture" }, "Your older ones stay, and people can look through them", false, false)
                .on_click(cx.listener(|this, _, window, cx| this.new_photo(window, cx)))
                .into_any_element(),
        ];
        let now = self.slide.0.min(all.len().saturating_sub(1));
        if let Some(shown) = all.get(now) {
            let id = shown.id;
            if now > 0 {
                rows.push(
                    self.setting("main-picture", "user-focus", "Make this the main picture", "", false, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(e) = &this.engine {
                                e.use_picture(id);
                            }
                            this.slide = (0, Instant::now());
                            cx.notify();
                        }))
                        .into_any_element(),
                );
            }
            rows.push(self.setting("remove-picture", "trash", "Remove this picture", "", true, false).on_click(cx.listener(move |this, _, window, cx| this.open_sheet(Sheet::RemovePicture(id), window, cx))).into_any_element());
        }
        vec![top, self.group(rows)]
    }

    fn new_photo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_photo(window, cx, |this, f, _, _| {
            if let Some(e) = &this.engine {
                e.set_photo(f.to_string_lossy().into_owned());
            }
        });
    }

    /// Lets the user pick a picture and hands over a copy the app may keep.
    pub fn choose_photo(&mut self, window: &mut Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static) {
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

    /// Every theme as a small chat on its own background.
    pub fn themes(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let now = self.engine.as_ref().map(|e| e.theme(self.p.dark).id).unwrap_or_default();
        let all = self.themes.clone();
        let groups = [
            ("From Telegram", all.iter().filter(|t| t.telegram && !t.id.starts_with("sent:")).cloned().collect::<Vec<_>>()),
            ("TeleLink", all.iter().filter(|t| !t.telegram).cloned().collect()),
            ("More from Telegram", all.iter().filter(|t| t.id.starts_with("sent:")).cloned().collect()),
        ];
        let mut out = div().flex().flex_col().gap(px(8.));
        for (title, themes) in groups.into_iter().filter(|g| !g.1.is_empty()) {
            let tiles: Vec<AnyElement> = themes.into_iter().map(|t| self.theme_tile(&t, now == t.id, cx)).collect();
            out = out.child(self.section(title)).child(div().flex().flex_wrap().gap(px(8.)).children(tiles));
        }
        out.into_any_element()
    }

    fn theme_tile(&mut self, t: &telelink_core::Theme, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::of(&t.colors, true);
        let picture = self.wall_in(&t.wallpaper, &p, true, false, cx);
        let ring = if on { self.p.accent } else { alpha(self.p.accent, 0.) };
        let id = t.id.clone();
        self.tap(SharedString::from(format!("theme/{id}")), format!("{} theme", t.name))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .child(
                div().p(px(3.)).rounded(px(20.)).border_2().border_color(ring).child(
                    div()
                        .relative()
                        .w(px(94.))
                        .h(px(112.))
                        .rounded(px(15.))
                        .overflow_hidden()
                        .bg(p.base)
                        .children(picture.map(|i| img(i).absolute().inset_0().size_full().rounded(px(15.)).object_fit(ObjectFit::Cover)))
                        .child(div().absolute().left(px(8.)).top(px(24.)).w(px(50.)).h(px(20.)).rounded_r(px(9.)).rounded_tl(px(9.)).bg(p.theirs))
                        .child(div().absolute().right(px(8.)).top(px(52.)).w(px(56.)).h(px(20.)).rounded_l(px(9.)).rounded_tr(px(9.)).bg(p.own()))
                        .when(on, |d| d.child(self.chosen(&p))),
                ),
            )
            .child(div().text_size(self.t(13.)).when(on, |d| d.font_weight(FontWeight::BOLD)).child(t.name.clone()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(e) = &this.engine {
                    e.set_theme(id.clone());
                }
                cx.notify();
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
            "" => tiles.push(("theme".into(), "Theme".into(), Some(e.theme(p.dark).wallpaper))),
            "home" => tiles.push((String::new(), "Theme colours".into(), Some(drawn("water")))),
            _ => tiles.push((String::new(), "As other chats".into(), Some(match e.wallpaper(String::new()) {
                w if w.id == "theme" => e.theme(p.dark).wallpaper,
                w => w,
            }))),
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
                            div().absolute().bottom(px(6.)).left_0().right_0().flex().justify_center().child(div().px(px(8.)).py(px(3.)).rounded_full().bg(p.solid).text_size(self.snug(11.)).font_weight(FontWeight::SEMIBOLD).child(name)),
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
