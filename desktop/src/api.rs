//! Before the login: everybody brings the API details of their own Telegram app. This explains how to get them.

use crate::store;
use crate::style::*;
use crate::window::TeleLink;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::*;
use telelink_core::*;

/// The page before the steps, the steps, and the form after them.
const INTRO: usize = 0;

impl TeleLink {
    /// Shown instead of the login until there are details, and again when they should change.
    pub fn needs_guide(&self) -> bool {
        !self.choices.demo && (self.api.is_none() || self.guide.is_some())
    }

    fn guide_to(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.guide = Some(page);
        self.api_wrong = None;
        if page == self.steps.len() + 1 {
            let known = self.api.as_ref().map_or(String::new(), |a| a.id.to_string());
            if self.api_id.read(cx).value().is_empty() {
                self.api_id.update(cx, |i, cx| i.set_value(known, window, cx));
            }
            self.api_id.update(cx, |i, cx| i.focus(window, cx));
        }
        cx.notify();
    }

    pub fn change_api(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.guide_to(self.steps.len() + 1, window, cx);
    }

    pub fn save_api(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = |i: &Entity<InputState>| i.read(cx).value().to_string();
        match check_api(typed(&self.api_id), typed(&self.api_hash)) {
            ApiCheck::Bad { text } => self.api_wrong = Some(text),
            ApiCheck::Good { key } => match store::keep_api(&key) {
                Err(e) => self.api_wrong = Some(format!("The details could not be kept on this {}: {e}", pc!())),
                Ok(()) => {
                    self.empty_form(window, cx);
                    (self.api, self.guide) = (Some(key.clone()), Some(self.steps.len() + 2));
                    match &self.engine {
                        // The database belongs to the running engine, so it takes them over itself.
                        Some(e) => e.change_api(key),
                        None => self.start(false, window, cx),
                    }
                }
            },
        }
        cx.notify();
    }

    fn empty_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.api_wrong = None;
        for i in [&self.api_id, &self.api_hash] {
            i.update(cx, |i, cx| i.set_value("", window, cx));
        }
    }

    fn forget_api(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        store::forget_api();
        self.shut();
        self.empty_form(window, cx);
        (self.api, self.guide) = (None, None);
        cx.notify();
    }

    fn quiet_to(&self, id: &'static str, text: &'static str, page: usize, cx: &mut Context<Self>) -> Tap {
        self.quiet(id, text).on_click(cx.listener(move |this, _, window, cx| this.guide_to(page, window, cx)))
    }

    /// What to type into Telegram's form, or what its page shows.
    fn values(&self, values: &[ApiValue], cx: &mut Context<Self>) -> Div {
        let p = self.p;
        div().w(px(430.)).rounded(px(20.)).bg(p.card).p(px(6.)).children(values.iter().map(|v| {
            let (name, value) = (v.name.clone(), v.value.clone());
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .min_h(px(46.))
                .pl(px(14.))
                .pr(px(6.))
                .child(div().w(px(110.)).flex_none().text_color(p.muted).child(name.clone()))
                .child(div().flex_1().min_w_0().font_weight(FontWeight::MEDIUM).child(value.clone()))
                .when(v.copy, |d| {
                    let id = SharedString::from(format!("copy-{name}"));
                    d.child(self.soft(id, "copy", format!("Copy the {}", name.to_lowercase())).on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                        this.tell(format!("{name} copied"), cx);
                    })))
                })
        }))
    }

    fn aside(&self, picture: &str, text: impl Into<SharedString>) -> Div {
        div()
            .w(px(430.))
            .flex()
            .gap(px(9.))
            .text_size(self.t(13.))
            .text_color(self.p.muted)
            .child(div().pt(px(2.)).child(icon(picture, self.p.accent, 16.)))
            .child(div().flex_1().min_w_0().child(text.into()))
    }

    fn entry(&self, name: &'static str, state: &Entity<InputState>, cx: &mut Context<Self>) -> Div {
        div()
            .w(px(400.))
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(div().pl(px(16.)).text_size(self.t(13.)).text_color(self.p.muted).child(name))
            .child(self.field(state, None, cx).h(px(48.)).bg(self.p.solid))
    }

    pub fn api_guide(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let form = self.steps.len() + 1;
        let now = self.guide.unwrap_or(INTRO).min(form + 1);
        // The details are saved.
        let ready = now > form;
        let page = div().flex().flex_col().items_center().gap(px(14.));
        let page = if now == INTRO {
            page.child(self.alive("art_private", 190.))
                .child(self.words("Your own key to Telegram", "Telegram lets an app log in only with API details. TeleLink has none of its own, so you create yours on Telegram's website. It is free, takes three steps, and you do it only once."))
                .child(self.aside("shield-check", concat!("Your details are kept encrypted on this ", pc!(), " and go to Telegram only.")))
                .child(self.aside("info", "You need a Telegram account already. Telegram watches accounts in independent apps more closely, so never use yours for spam."))
                .child(self.papers("continuing"))
        } else if ready {
            page.child(self.alive("art_ready", 270.))
                .child(self.words("You're all set", "TeleLink now has a key of its own to Telegram. From here on you only log in, like in any other Telegram app."))
                .child(self.pill("to-login", "Log in to Telegram").w(px(280.)).on_click(cx.listener(|this, _, _, cx| {
                    this.guide = None;
                    cx.notify();
                })))
        } else if let Some(s) = self.steps.get(now - 1).cloned() {
            page.child(self.alive(["art_site", "art_create", "art_values"][(now - 1).min(2)], 170.))
                .child(div().px(px(14.)).py(px(5.)).rounded_full().bg(alpha(p.accent, 0.15)).text_color(p.accent).text_size(self.t(13.)).font_weight(FontWeight::SEMIBOLD).child(format!("Step {now} of {}", self.steps.len())))
                .child(self.words(s.title, s.text))
                .when(!s.values.is_empty(), |d| d.child(self.values(&s.values, cx)))
                .child(
                    self.tap("open-page", s.button.clone())
                        .h(px(44.))
                        .px(px(20.))
                        .rounded_full()
                        .bg(alpha(p.accent, 0.15))
                        .hover(|s| s.bg(alpha(p.accent, 0.28)))
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .text_color(p.accent)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(icon("globe", p.accent, 19.))
                        .child(s.button)
                        .on_click(move |_, _, cx| crate::files::open_link(&s.url, cx)),
                )
                .child(self.aside("info", s.hint))
        } else {
            page.child(img("brand/icon.png").size(px(72.)))
                .child(self.words("Enter your API details", "Copy both values from your app's page on my.telegram.org."))
                .child(self.entry("App api_id", &self.api_id, cx))
                .child(self.entry("App api_hash", &self.api_hash, cx))
                .children(self.api_wrong.clone().map(|t| div().id("api-wrong").max_w(px(400.)).text_center().text_color(p.danger).child(t)))
                .child(self.pill("save-api", "Save my details").w(px(400.)).on_click(cx.listener(|this, _, window, cx| this.save_api(window, cx))))
                .child(self.quiet_to("where", "Where do I find them?", 1, cx))
                .when(self.api.is_some(), |d| {
                    d.child(
                        div()
                            .flex()
                            .child(self.quiet("keep-api", "Keep the ones I have").on_click(cx.listener(|this, _, window, cx| {
                                this.empty_form(window, cx);
                                this.guide = None;
                                cx.notify();
                            })))
                            .child(self.quiet("forget-api", concat!("Remove them from this ", pc!())).text_color(p.danger).on_click(cx.listener(|this, _, window, cx| this.forget_api(window, cx)))),
                    )
                })
        };
        let step = now > INTRO && now < form;
        let next = ["art_site", "art_create", "art_values", "art_ready"][now.min(3)];
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .child(self.soon(next))
            .child(div().w_full().h(px(44.)).px(px(16.)).flex().justify_end().when(!ready, |d| d.child(self.quiet("skip-api", "Skip for now").on_click(cx.listener(|this, _, window, cx| {
                // Without details only the sample chats can be shown. The settings lead back here.
                this.guide = None;
                this.start(true, window, cx);
                this.tell("These are sample chats. Settings, Leave sample chats brings you back.", cx);
            })))))
            .child(
                div()
                    .id("guide")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(div().min_h_full().flex().flex_col().items_center().justify_center().py(px(8.)).child(arrive(self.motion, ("guide", now), 0., page.relative()))),
            )
            .child(div().p(px(14.)).flex().gap(px(7.)).when(ready, |d| d.invisible()).children((0..=form).map(|i| div().h(px(8.)).w(px(if i == now { 26. } else { 8. })).rounded_full().bg(if i == now { p.accent } else { alpha(p.muted, 0.35) }))))
            .child(
                div().pb(px(26.)).min_h(px(70.)).px(px(16.)).flex().flex_wrap().justify_center().gap(px(10.)).when(now == INTRO, |d| {
                    d.child(self.pill("show-steps", "Show me how").w(px(220.)).on_click(cx.listener(|this, _, window, cx| this.guide_to(1, window, cx))))
                        .child(self.quiet_to("have-api", "I already have my API details", form, cx))
                }).when(now > INTRO && !ready, |d| d.child(self.quiet_to("guide-back", "Back", now - 1, cx))).when(step, |d| {
                    d.child(self.pill("step-done", "I have done this").w(px(220.)).on_click(cx.listener(move |this, _, window, cx| this.guide_to(now + 1, window, cx))))
                        .when(now + 1 < form, |d| d.child(self.quiet_to("all-done", "Already completed? Enter details", form, cx)))
                }),
            )
            .into_any_element()
    }
}
