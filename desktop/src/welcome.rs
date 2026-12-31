//! Everything before the chats: the launch animation, the first look around, and logging in.

use crate::style::*;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::{Duration, Instant};
use telelink_core::*;

/// Picture, title and sentence of the pages before the login. The pictures fill the window.
const PAGES: [(&str, &str, &str); 4] = [
    ("hello", "Your chats, in calm water", "All of your Telegram, in an app that is quick, simple and looks the way you like."),
    ("together", "Close, however far", "Messages, voice and video calls, photos and files. One click from any chat."),
    ("private", "Yours alone", concat!("Chats are encrypted on this ", pc!(), ". No ads of our own, no tracking, no password unless you want one.")),
    ("together", "Used TeleLink before?", "Bring your theme, text size and other settings along. On your other device, open Settings, Settings file, and save them to a file."),
];

/// The launch screen stays at least this long, and at most until nobody would wait any more.
const LONG: f32 = 0.85;
const LONGEST: f32 = 6.;
const LEAVE: f32 = 0.3;

fn piece(picture: &str, n: usize) -> Img {
    img(SharedString::from(format!("art/part_{picture}_{n}.webp"))).absolute()
}

/// Puts a piece where it belongs. While it grows it comes out of the middle of the picture.
fn place(piece: Img, b: ArtPart, side: f32, grown: f32, lower: f32) -> Img {
    let scale = side / 840.;
    let grown = grown.max(0.);
    let at = |from: f32, to: f32| (420. + ((from + to) / 2. - 420.) * grown - (to - from) * grown / 2.) * scale;
    piece.left(px(at(b.left, b.right))).top(px(at(b.top, b.bottom) + lower)).w(px((b.right - b.left) * scale * grown)).h(px((b.bottom - b.top) * scale * grown))
}

/// Soft light behind a picture.
fn glow(color: Rgba, side: f32) -> Div {
    let size = side * 0.36;
    div().absolute().left(px((side - size) / 2.)).top(px((side - size) / 2.)).size(px(size)).rounded_full().shadow(vec![BoxShadow {
        color: alpha(color, 0.3).into(),
        offset: point(px(0.), px(0.)),
        blur_radius: px(side * 0.22),
        spread_radius: px(side * 0.06),
        inset: false,
    }])
}

impl TeleLink {
    /// How far the start really is: the accounts open, Telegram knows who it is, the chats are read.
    fn started(&self) -> f32 {
        let waits = self.choices.welcomed && self.choices.agreed;
        match self.engine.as_ref().filter(|_| waits).map(|e| e.login()) {
            None => 1.,
            Some(Login::Starting) => 0.45,
            Some(Login::Ready) if self.chats.is_empty() => 0.8,
            Some(_) => 1.,
        }
    }

    /// The first screen. Its bar shows how far the start is; nobody waits for the picture alone.
    pub fn launching(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let since = self.launch?.elapsed().as_secs_f32();
        let goal = if since > LONGEST { 1. } else { self.started() };
        // It follows what is done, but never jumps.
        self.bar += (goal * (since / LONG).min(1.) - self.bar).max(0.) * 0.16;
        if self.full.is_none() && since > LONG && goal >= 1. && self.bar > 0.97 {
            self.full = Some(Instant::now());
        }
        let gone = self.full.map_or(0., |f| f.elapsed().as_secs_f32() / LEAVE);
        if gone >= 1. || (gone > 0. && !self.motion) {
            (self.launch, self.full) = (None, None);
            return None;
        }
        window.request_animation_frame();
        let p = self.p;
        let time = if self.motion { (since / LONG).min(1.) } else { 1. };
        let room = window.viewport_size();
        let side = (f32::from(room.height) * 0.46).min(f32::from(room.width) * 0.6) * (1. + out(gone) * 0.12);
        let parts = art_parts("welcome".into()).into_iter().enumerate().map(|(i, b)| {
            let raw = ((time - if i == 0 { 0. } else { 0.2 + i as f32 * 0.045 }) / 0.36).clamp(0., 1.);
            // Small waves, each piece in its own time.
            let float = if self.motion { (since * 2.6 + i as f32).sin() * 4. * raw } else { 0. };
            place(piece("welcome", i), b, side, over(raw), if i == 0 { (1. - over(raw)) * side * 0.4 } else { float }).opacity((raw * 4.).min(1.))
        });
        let letters = "TeleLink".chars().enumerate().map(|(i, c)| {
            let raw = ((time - 0.4 - i as f32 * 0.03) / 0.26).clamp(0., 1.);
            div().relative().top(px((1. - over(raw)) * 30.)).opacity(raw).child(c.to_string())
        });
        let late = ((time - 0.45) / 0.4).clamp(0., 1.);
        Some(
            div()
                .id("launch")
                .absolute()
                .inset_0()
                .occlude()
                .opacity(1. - out(gone))
                .bg(linear_gradient(135., linear_color_stop(mix(p.base, p.sea, 0.8), 0.), linear_color_stop(mix(p.base, p.sand, 0.8), 1.)))
                .flex()
                .flex_col()
                .items_center()
                .child(div().flex_1())
                .child(div().relative().size(px(side)).children(parts))
                .child(div().flex().text_size(px(42.)).line_height(px(52.)).font_weight(FontWeight::BOLD).children(letters))
                .child(
                    div()
                        .mt(px(18.))
                        .w(px(220.))
                        .h(px(6.))
                        .rounded_full()
                        .bg(alpha(p.accent, 0.2))
                        .overflow_hidden()
                        .child(div().h_full().w(relative(self.bar.clamp(0.03, 1.))).rounded_full().bg(p.accent)),
                )
                .child(div().flex_1())
                .child(self.made_by(190.).pb(px(26.)).opacity(late))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.full.get_or_insert_with(Instant::now);
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    /// Who made it, in the colours of the theme.
    pub fn made_by(&self, wide: f32) -> Div {
        let p = self.p;
        let layer = |name: &str, color: Rgba| svg().path(SharedString::from(format!("brand/{name}.svg"))).absolute().inset_0().size_full().text_color(color);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .child(div().text_size(px(12.)).text_color(p.muted).child("Made by"))
            .child(div().relative().w(px(wide)).h(px(wide * 237. / 1034.)).child(layer("wordmark", p.text)).child(layer("wordmark-spark", p.accent)))
    }

    /// A picture whose pieces spring out of its middle, and then float, each in its own time.
    pub fn alive(&self, name: &'static str, side: f32) -> AnyElement {
        let short = name.trim_start_matches("art_");
        let parts = art_parts(short.into());
        if !self.motion || parts.is_empty() {
            return art(name, side).into_any_element();
        }
        const POP: f32 = 0.8;
        div()
            .relative()
            .flex_none()
            .size(px(side))
            .child(glow(self.p.accent, side).with_animation((name, parts.len()), Animation::new(Duration::from_secs(5)).repeat(), |d, t| d.opacity(0.75 + (t * TAU).sin() * 0.25)))
            .children(parts.into_iter().enumerate().map(|(i, b)| {
                let wait = (i as f32 * 0.07).min(0.7);
                let long = POP + wait;
                let phase = i as f32 * 1.7;
                let small = (b.right - b.left).max(b.bottom - b.top) < 100.;
                let reach = if i == 0 { 4. } else { 8. };
                let turn = Duration::from_millis(4200 + 550 * (i as u64 % 4));
                piece(short, i).with_animations((name, i), vec![Animation::new(Duration::from_secs_f32(long)), Animation::new(turn).repeat()], move |e, stage, t| {
                    if stage == 0 {
                        let raw = ((t * long - wait) / POP).clamp(0., 1.);
                        return place(e, b, side, over(raw), 0.).opacity((raw * 4.).min(1.));
                    }
                    // It starts where the first part ended.
                    let wave = (t * TAU + phase).sin() - phase.sin();
                    place(e, b, side, 1., wave * reach * side / 300.).opacity(if small { 1. - (t * TAU).sin().powi(2) * 0.45 } else { 1. })
                })
            }))
            .into_any_element()
    }

    /// Loads the pieces of the next page's picture, so that they are there when it opens.
    pub fn soon(&self, name: &str) -> Div {
        let short = name.trim_start_matches("art_");
        let parts = if self.motion { art_parts(short.into()).len() } else { 0 };
        div().absolute().size(px(1.)).overflow_hidden().opacity(0.).children((0..parts).map(|i| piece(short, i).size(px(1.))))
    }

    pub fn words(&self, title: impl Into<SharedString>, text: impl Into<SharedString>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .px(px(16.))
            .gap(px(6.))
            .child(div().text_size(self.t(31.)).line_height(self.t(40.)).font_weight(FontWeight::BOLD).child(title.into()))
            .child(div().max_w(px(460.)).text_size(self.t(16.)).text_color(self.p.muted).child(text.into()))
            .into_any_element()
    }

    /// What somebody agrees to. It stands on every page before the chats.
    pub fn papers(&self, by: &'static str) -> Div {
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
            .flex_wrap()
            .justify_center()
            .gap_x(px(4.))
            .text_size(self.t(13.))
            .text_color(self.p.muted)
            .child(format!("By {by} you agree to TeleLink's"))
            .child(link("terms", "terms", "TERMS"))
            .child("and")
            .child(link("privacy-policy", "privacy policy", "PRIVACY"))
    }

    pub fn quiet(&self, id: &'static str, text: &'static str) -> Tap {
        self.tap(id, text).px(px(16.)).py(px(9.)).rounded_full().hover(|s| s.bg(alpha(self.p.accent, 0.12))).text_color(self.p.accent).font_weight(FontWeight::SEMIBOLD).child(text)
    }

    pub fn welcomed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choices.welcomed = true;
        self.choices.save();
        self.paint(window, cx);
        cx.notify();
    }

    /// The picture that fills the window before the chats. It fades into the dark where the words stand.
    pub fn scene(&mut self) -> AnyElement {
        let welcoming = !self.choices.welcomed || !self.choices.agreed;
        let name = if welcoming { PAGES[self.step.min(PAGES.len() - 1)].0 } else if self.needs_guide() { "private" } else { "hello" };
        let base = self.p.base;
        let picture = |name: &str| img(SharedString::from(format!("scenes/{name}.webp"))).absolute().inset_0().size_full().object_fit(ObjectFit::Cover);
        let shown = picture(name);
        let shown = if self.motion {
            shown.with_animation(("scene", PAGES.iter().position(|p| p.0 == name).unwrap_or(0)), Animation::new(Duration::from_millis(450)), |d, t| d.opacity(out(t))).into_any_element()
        } else {
            shown.into_any_element()
        };
        let fade = if welcoming {
            div().absolute().inset_0().bg(linear_gradient(180., linear_color_stop(alpha(base, 0.), 0.42), linear_color_stop(alpha(base, 0.94), 0.82)))
        } else {
            // Forms have to be read easily, so the picture is only a mood behind them.
            div().absolute().inset_0().bg(alpha(base, 0.72))
        };
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(base)
            .child(shown)
            .child(fade)
            // The next one is loaded already when it is needed.
            .children(PAGES.get(self.step + 1).filter(|_| welcoming).map(|n| div().absolute().size(px(1.)).overflow_hidden().opacity(0.).child(picture(n.0))))
            .into_any_element()
    }

    pub fn welcome(&mut self, cx: &mut Context<Self>) -> AnyElement {
        // Nothing else opens before the terms and the privacy policy are accepted.
        let agreed = self.choices.agreed;
        let step = if agreed { self.step.min(PAGES.len() - 1) } else { 0 };
        let last = step + 1 == PAGES.len();
        let (_, title, text) = PAGES[step];
        let next = if !agreed { "Agree and continue" } else if last { "Use my settings file" } else { "Next" };
        let words = div()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .px(px(16.))
            .gap(px(8.))
            .child(div().text_size(self.t(40.)).line_height(self.t(48.)).font_weight(FontWeight::BOLD).child(title))
            .child(div().max_w(px(520.)).text_size(self.t(17.)).line_height(self.t(25.)).text_color(rgb(0xD5D8DE)).child(text));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w_full()
                    .h(px(48.))
                    .px(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(img("brand/icon.png").size(px(34.)))
                    .child(div().flex_1().text_size(px(19.)).font_weight(FontWeight::BOLD).child("TeleLink"))
                    .when(!last && agreed, |d| d.child(self.quiet("skip", "Skip").text_color(white()).on_click(cx.listener(|this, _, window, cx| this.welcomed(window, cx))))),
            )
            .child(div().flex_1())
            .child(arrive(self.motion, ("page", step), 0.05, words))
            .child(div().py(px(18.)).flex().gap(px(7.)).children((0..PAGES.len()).map(|i| div().h(px(6.)).w(px(if i == step { 26. } else { 6. })).rounded_full().bg(if i == step { rgb(0xFFFFFF) } else { rgba(0xFFFFFF55) }))))
            .child(
                self.tap("next", next)
                    .w(px(340.))
                    .h(px(52.))
                    .rounded(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(self.p.accent)
                    .text_color(self.p.on_accent)
                    .text_size(self.t(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .hover(|s| s.opacity(0.9))
                    .child(next)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if last {
                            return this.load_settings(window, cx);
                        }
                        if !agreed {
                            this.choices.agreed = true;
                            this.choices.save();
                        }
                        this.step = step + 1;
                        cx.notify();
                    })),
            )
            .child(
                div().min_h(px(74.)).px(px(16.)).pt(px(12.)).pb(px(8.)).flex().flex_col().items_center().gap(px(3.)).map(|d| {
                    if !agreed {
                        // Telegram asks every independent app to say this up front.
                        d.child(self.papers("continuing")).child(div().text_center().text_size(self.t(13.)).text_color(self.p.muted).child("An independent app that uses the Telegram API. It is not made by Telegram."))
                    } else if last {
                        d.child(self.quiet("fresh", "Skip, I'm new here").text_color(white()).on_click(cx.listener(|this, _, window, cx| this.welcomed(window, cx))))
                    } else if step > 0 {
                        d.child(self.quiet("before", "Back").text_color(white()).on_click(cx.listener(|this, _, _, cx| {
                            this.step = this.step.saturating_sub(1);
                            cx.notify();
                        })))
                    } else {
                        d
                    }
                }),
            )
            .into_any_element()
    }

    /// Right after the first login: everything the first screens need is fetched once, with a bar to watch.
    pub fn setting_up(&mut self, s: Setup, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let part = (s.percent as f32 / 100.).clamp(0.02, 1.);
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(16.))
            .child(self.alive("art_ready", 260.))
            .child(self.words("Setting things up for you", "This happens only once. After it, your chats open right away."))
            .child(div().w(px(360.)).h(px(10.)).rounded_full().bg(alpha(p.accent, 0.2)).child(div().h_full().w(relative(part)).rounded_full().bg(p.accent)))
            .child(div().flex().gap(px(8.)).text_size(self.t(14.)).text_color(p.muted).child(s.step).child(format!("{}%", s.percent)))
            .child(self.quiet("skip-setup", "Go to my chats now").on_click(cx.listener(|this, _, _, cx| {
                if let Some(e) = &this.engine {
                    e.skip_setup();
                }
                cx.notify();
            })))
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
            Some(Login::Password { .. }) => "Telegram password",
            Some(Login::Email) => "Email",
            _ => "",
        };
        let ask = |button: &'static str, cx: &mut Context<Self>| {
            div()
                .w(px(360.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(self.field(&self.answer, None, cx).h(px(50.)).bg(self.p.solid))
                .when(!hint.is_empty(), |d| d.child(div().text_center().text_size(self.t(13.)).text_color(self.p.muted).child(match hint {
                    "Code" | "Telegram password" => "Press enter when you are done.".to_owned(),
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
                    .child(self.words("Your Telegram password", format!(
                        concat!("Your Telegram account has a two-step password, and Telegram asks for it on every new device. It is not the password of this ", pc!(), " or of your phone.{}"),
                        if hint.trim().is_empty() { String::new() } else { format!(" Your hint: {hint}") }
                    )))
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
                        }))),
                )
            }
            Some(Login::Unsupported { reason }) => (7, page.child(self.alive("art_empty", 200.)).child(self.words("One more step elsewhere", reason.clone()))),
            Some(Login::LoggedOut) => (
                8,
                page.child(self.alive("art_empty", 200.)).child(self.words("You are logged out", "Your chats are safe on Telegram.")).child(self.dots(self.p.accent)),
            ),
            _ => (9, page.child(brand()).child(self.words("Opening", "This only takes a moment.")).child(self.dots(self.p.accent))),
        };
        // One set of details serves every account, so it stays once one of them is logged in.
        let page = if !several && matches!(step, Some(Login::Phone | Login::Qr { .. })) {
            page.child(self.quiet("change-api", "Change my API details").on_click(cx.listener(|this, _, window, cx| this.change_api(window, cx))))
        } else {
            page
        };
        let asks = matches!(step, Some(Login::Phone | Login::Qr { .. } | Login::Code { .. } | Login::Password { .. } | Login::Email | Login::EmailCode { .. }));
        let page = page.when(asks, |d| d.child(self.papers("logging in")));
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
