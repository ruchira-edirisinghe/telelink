//! Everything before the chats: the launch animation, the first look around, and logging in.

use crate::style::*;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::sync::Arc;
use std::time::{Duration, Instant};
use telelink_core::*;

const CARDS: [(&str, &str, &str); 5] = [
    ("art_welcome", "Welcome to TeleLink", "Your Telegram chats, in a home that feels like yours."),
    ("art_fast", "No more waiting", "It keeps its own connection and mends it by itself when the network drops."),
    ("art_calls", "Hear them, see them", "Voice and video calls, end-to-end encrypted, one click from any chat."),
    ("art_media", "Send anything", "Photos, videos, music, places, voice messages, and the stickers you already have."),
    ("art_private", "Yours alone", "Chats are locked on this PC with a key only this PC holds."),
];

/// One piece of the launch picture: where it belongs (of 840), when it comes and from which side.
struct Part(u8, [f32; 4], f32, f32, f32);
const PARTS: [Part; 10] = [
    Part(1, [576., 67., 722., 161.], 0., 0.5, 0.),
    Part(7, [471., 657., 632., 763.], 0.04, 0.6, 0.),
    Part(3, [0., 167., 674., 797.], 0.02, -0.75, 0.55),
    Part(0, [162., 42., 354., 213.], 0.30, 0., 0.),
    Part(4, [671., 240., 840., 400.], 0.38, 0., 0.),
    Part(5, [617., 526., 782., 682.], 0.46, 0., 0.),
    Part(2, [380., 127., 408., 157.], 0.42, 0., 0.),
    Part(6, [111., 565., 146., 600.], 0.48, 0., 0.),
    Part(8, [324., 702., 364., 742.], 0.52, 0., 0.),
    Part(9, [403., 751., 426., 776.], 0.56, 0., 0.),
];
const LONG: f32 = 1.75;
const LEAVE: f32 = 0.38;

impl TeleLink {
    /// The first two seconds. The chats load behind it, so it hides the wait instead of adding one.
    pub fn launching(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let since = self.launch?.elapsed().as_secs_f32();
        if since > LONG + LEAVE || !self.motion {
            self.launch = None;
            return None;
        }
        window.request_animation_frame();
        let p = self.p;
        let time = (since / LONG).min(1.);
        let gone = ((since - LONG) / LEAVE).clamp(0., 1.);
        let room = window.viewport_size();
        let side = (f32::from(room.height) * 0.5).min(f32::from(room.width) * 0.6) * (1. + gone * 0.4);
        let scale = side / 840.;
        let parts = PARTS.iter().enumerate().map(|(i, Part(n, [l, t, r, b], at, x, y))| {
            let raw = ((time - at) / 0.36).clamp(0., 1.);
            let grown = over(raw);
            let size = if *x == 0. { grown.max(0.) } else { 1. };
            let (w, h) = ((r - l) * scale, (b - t) * scale);
            // Small waves, each piece in its own time.
            let float = (since * 2.6 + i as f32).sin() * 4. * raw;
            img(SharedString::from(format!("art/launch_{n}.webp")))
                .absolute()
                .left(px(l * scale + w * (1. - size) / 2. + (1. - grown) * x * side))
                .top(px(t * scale + h * (1. - size) / 2. + (1. - grown) * y * side + float))
                .w(px(w * size))
                .h(px(h * size))
                .opacity((raw * 4.).min(1.))
        });
        let letters = "TeleLink".chars().enumerate().map(|(i, c)| {
            let raw = ((time - 0.4 - i as f32 * 0.03) / 0.26).clamp(0., 1.);
            div().relative().top(px((1. - over(raw)) * 30.)).opacity(raw).child(c.to_string())
        });
        let done = ((time - 0.3) / 0.7).clamp(0., 1.);
        Some(
            div()
                .id("launch")
                .absolute()
                .inset_0()
                .occlude()
                .opacity(1. - gone)
                .bg(linear_gradient(135., linear_color_stop(mix(p.base, p.sea, 0.8), 0.), linear_color_stop(mix(p.base, p.sand, 0.8), 1.)))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(14.))
                .child(div().relative().size(px(side)).children(parts))
                .child(div().flex().text_size(px(42.)).line_height(px(52.)).font_weight(FontWeight::BOLD).children(letters))
                .child(div().w(px(132.)).h(px(5.)).rounded_full().bg(alpha(p.accent, 0.2)).opacity(((time - 0.3) * 5.).clamp(0., 1.)).child(div().h_full().w(relative(done)).rounded_full().bg(p.accent)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.launch = Instant::now().checked_sub(Duration::from_secs_f32(LONG));
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    /// A picture that breathes a little.
    pub fn alive(&self, name: &'static str, size: f32) -> AnyElement {
        let picture = art(name, size).relative();
        if !self.motion {
            return picture.into_any_element();
        }
        picture
            .with_animation(name, Animation::new(Duration::from_secs(5)).repeat(), |i, t| i.top(px((t * std::f32::consts::TAU).sin() * 7.)))
            .into_any_element()
    }

    pub fn words(&self, title: impl Into<SharedString>, text: impl Into<SharedString>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(px(6.))
            .child(div().text_size(self.t(31.)).line_height(self.t(40.)).font_weight(FontWeight::BOLD).child(title.into()))
            .child(div().max_w(px(460.)).text_size(self.t(16.)).text_color(self.p.muted).child(text.into()))
            .into_any_element()
    }

    /// What somebody agrees to by logging in.
    fn papers(&self) -> Div {
        let link = |id: &'static str, text: &'static str, name: &'static str| {
            self.tap(id, text)
                .text_color(self.p.accent)
                .font_weight(FontWeight::SEMIBOLD)
                .hover(|s| s.opacity(0.75))
                .child(text)
                .on_click(move |_, _, cx| crate::files::open_link(&telelink_core::paper(name.into()), cx))
        };
        div()
            .flex()
            .gap(px(4.))
            .text_size(self.t(13.))
            .text_color(self.p.muted)
            .child("By logging in you agree to TeleLink's")
            .child(link("terms", "terms", "TERMS"))
            .child("and")
            .child(link("privacy-policy", "privacy policy", "PRIVACY"))
    }

    pub fn quiet(&self, id: &'static str, text: &'static str) -> Tap {
        self.tap(id, text).px(px(16.)).py(px(9.)).rounded_full().hover(|s| s.bg(alpha(self.p.accent, 0.12))).text_color(self.p.accent).font_weight(FontWeight::SEMIBOLD).child(text)
    }

    fn welcomed(&mut self, cx: &mut Context<Self>) {
        self.choices.welcomed = true;
        self.choices.save();
        cx.notify();
    }

    pub fn welcome(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let step = self.step.min(CARDS.len());
        let last = step == CARDS.len();
        // The colours are kept by an account's engine, so without one there is nothing to choose yet.
        let choice = self.engine.is_some();
        let body = if let Some((picture, title, text)) = CARDS.get(step) {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(self.alive(picture, 300.))
                .child(self.words(*title, *text))
                // Telegram asks every independent app to say this up front.
                .when(step == 0, |d| d.child(div().text_size(self.t(14.)).text_color(p.muted).child("An independent app that uses the Telegram API. It is not made by Telegram.")))
        } else {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.))
                .child(img("brand/icon.png").size(px(84.)))
                .child(self.words("Pick your colours", "You can change them whenever you like."))
                .when(choice, |d| d.child(div().max_w(px(420.)).child(self.themes(cx))).child(self.mode_picker(cx)))
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .child(div().w_full().h(px(44.)).px(px(16.)).flex().justify_end().when(!last, |d| d.child(self.quiet("skip", "Skip").on_click(cx.listener(|this, _, _, cx| this.welcomed(cx))))))
            .child(div().flex_1().min_h_0().flex().items_center().child(arrive(self.motion, ("card", step), 0., body.relative())))
            .child(div().p(px(16.)).flex().gap(px(7.)).children((0..=CARDS.len()).map(|i| div().h(px(8.)).w(px(if i == step { 26. } else { 8. })).rounded_full().bg(if i == step { p.accent } else { alpha(p.muted, 0.35) }))))
            .child(
                div()
                    .pb(px(30.))
                    .flex()
                    .gap(px(10.))
                    .when(step > 0, |d| {
                        d.child(self.quiet("before", "Back").on_click(cx.listener(|this, _, _, cx| {
                            this.step = this.step.saturating_sub(1);
                            cx.notify();
                        })))
                    })
                    .child(self.pill("next", if last { "Start" } else { "Next" }).w(px(220.)).on_click(cx.listener(move |this, _, _, cx| {
                        if last {
                            return this.welcomed(cx);
                        }
                        this.step = step + 1;
                        cx.notify();
                    }))),
            )
            .into_any_element()
    }

    /// The code for a phone that is logged in already, drawn once for every new link.
    fn code_picture(&mut self, link: &str) -> Option<Arc<RenderImage>> {
        if self.qr.as_ref().is_none_or(|(l, _)| l != link) {
            let code = qrcode::QrCode::new(link).ok()?;
            let (n, dots) = (code.width() as u32, code.to_colors());
            const DOT: u32 = 8;
            // White around it is part of the code, also at night.
            let made = image::RgbaImage::from_fn((n + 6) * DOT, (n + 6) * DOT, |x, y| {
                let (x, y) = ((x / DOT).wrapping_sub(3), (y / DOT).wrapping_sub(3));
                let dark = x < n && y < n && dots[(y * n + x) as usize] == qrcode::Color::Dark;
                image::Rgba(if dark { [14, 39, 37, 255] } else { [255; 4] })
            });
            self.qr = Some((link.into(), crate::wall::picture(made)));
        }
        self.qr.as_ref().map(|q| q.1.clone())
    }

    pub fn login(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let step = self.engine.as_ref().map(|e| e.login());
        let several = self.choices.accounts.len() > 1;
        let hint = match &step {
            Some(Login::Phone) => "+94 77 123 4567",
            Some(Login::Code { .. } | Login::EmailCode { .. }) => "Code",
            Some(Login::Password { .. }) => "Password",
            Some(Login::Email) => "Email",
            _ => "",
        };
        let ask = |button: &'static str, cx: &mut Context<Self>| {
            div()
                .w(px(360.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(self.field(&self.answer, None).h(px(50.)).bg(self.p.solid))
                .when(!hint.is_empty(), |d| d.child(div().text_center().text_size(self.t(13.)).text_color(self.p.muted).child(match hint {
                    "Code" | "Password" => "Press enter when you are done.".to_owned(),
                    "Email" => "For example name@mail.com".into(),
                    h => format!("With the country code, for example {h}"),
                })))
                .child(self.pill("log-in", button).on_click(cx.listener(|this, _, window, cx| this.log_in(window, cx))))
        };
        let on_engine = |what: fn(&Engine), cx: &mut Context<Self>| -> crate::sheet::Click {
            Box::new(cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                if let Some(e) = &this.engine {
                    what(e);
                }
                cx.notify();
            }))
        };
        let page = div().flex().flex_col().items_center().gap(px(14.));
        let brand = || img("brand/icon.png").size(px(96.));
        let (key, page): (u32, Div) = match &step {
            None => (0, page.child(self.alive("art_welcome", 230.)).child(self.words("Look around", "The chat database could not be opened."))),
            Some(Login::Phone) => (
                1,
                page.child(brand())
                    .child(self.words("Your phone number", "Telegram sends a code to a device where you are signed in, or by text message."))
                    .child(ask("Send code", cx))
                    .child(self.quiet("use-qr", "Scan a code with my phone instead").on_click(on_engine(|e| e.use_qr(), cx)))
                    .child(self.papers()),
            ),
            Some(Login::Code { sent_to }) => (
                2,
                page.child(self.alive("art_code", 200.))
                    .child(self.words("Enter the code", format!("Look in {sent_to}.")))
                    .child(ask("Log in", cx))
                    .child(self.quiet("resend", "Send it another way").on_click(on_engine(|e| e.resend_code(), cx))),
            ),
            Some(Login::Password { hint }) => (
                3,
                page.child(self.alive("art_private", 200.))
                    .child(self.words("Your two-step password", if hint.trim().is_empty() { "The password you set in Telegram.".into() } else { format!("Hint: {hint}") }))
                    .child(ask("Log in", cx)),
            ),
            Some(Login::Email) => (4, page.child(self.alive("art_code", 200.)).child(self.words("Your email address", "Telegram wants to send this account's codes by email.")).child(ask("Send code", cx))),
            Some(Login::EmailCode { sent_to }) => (5, page.child(self.alive("art_code", 200.)).child(self.words("Check your email", format!("The code went to {sent_to}."))).child(ask("Log in", cx))),
            Some(Login::Qr { link }) => {
                let link = link.clone();
                let code = self.code_picture(&link);
                (
                    6,
                    page.children(code.map(|c| img(c).size(px(230.)).rounded(px(24.))))
                        .child(self.words("Scan with your phone", "In Telegram on your phone: Settings, Devices, Link Desktop Device. Then point the camera at this code."))
                        .child(self.quiet("use-phone", "Use my phone number instead").on_click(cx.listener(|this, _, _, cx| {
                            // Telegram only goes back to the number after a log out.
                            this.over_again = true;
                            if let Some(e) = &this.engine {
                                e.log_out();
                            }
                            cx.notify();
                        })))
                        .child(self.papers()),
                )
            }
            Some(Login::Unsupported { reason }) => (7, page.child(self.alive("art_empty", 200.)).child(self.words("One more step elsewhere", reason.clone()))),
            Some(Login::LoggedOut) => (
                8,
                page.child(self.alive("art_empty", 200.)).child(self.words("You are logged out", "Your chats are safe on Telegram.")).child(dots(self.motion, "again", self.p.accent)),
            ),
            _ => (9, page.child(brand()).child(self.words("Opening", "This only takes a moment.")).child(dots(self.motion, "opening", self.p.accent))),
        };
        // One set of details serves every account, so it stays once one of them is logged in.
        let page = if !several && matches!(step, Some(Login::Phone | Login::Qr { .. })) {
            page.child(self.quiet("change-api", "Change my API details").on_click(cx.listener(|this, _, window, cx| this.change_api(window, cx))))
        } else {
            page
        };
        let page = if several {
            page.child(self.quiet("other-account", "Back to my other account").on_click(cx.listener(|this, _, window, cx| {
                this.drop_account(window, cx);
                cx.notify();
            })))
        } else if matches!(step, None | Some(Login::Phone | Login::Qr { .. } | Login::Unsupported { .. })) {
            page.child(self.quiet("samples", "Look around with sample chats").on_click(cx.listener(|this, _, window, cx| {
                this.start(true, window, cx);
                cx.notify();
            })))
        } else {
            page
        };
        div().flex_1().min_h_0().flex().items_center().justify_center().child(arrive(self.motion, ("login", key), 0., page.relative())).into_any_element()
    }
}
