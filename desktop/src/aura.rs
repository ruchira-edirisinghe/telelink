//! The colours that flow around the message field while an assistant writes or is about to.

use crate::style::*;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::time::Instant;

/// How many pieces the rim is made of. Each runs from one colour to the next.
const PIECES: usize = 10;
/// How far the rim reaches out of the field.
const RIM: f32 = 2.5;

impl TeleLink {
    /// Puts the field into its glow. It lights up with a swell, then the colours go round for as long as it is
    /// needed: quicker while an assistant is at work.
    pub fn aura(&self, on: bool, busy: bool, field: Div) -> Div {
        let since = &self.assist.glows;
        if !on {
            since.set(None);
            return field;
        }
        let p = self.p;
        let began = since.get().unwrap_or_else(Instant::now);
        since.set(Some(began));
        let (turn, t) = if self.motion { (self.phase(if busy { 2.4 } else { 6. }, 30), (began.elapsed().as_secs_f32() / 0.7).min(1.)) } else { (0., 1.) };
        let n = p.aura.len();
        let color = |x: f32| {
            let x = (x - turn).rem_euclid(1.) * n as f32;
            let i = x as usize;
            mix(p.aura[i % n], p.aura[(i + 1) % n], x.fract())
        };
        let breath = if self.motion { 0.5 + 0.5 * (self.phase(if busy { 1.2 } else { 3. }, 30) * std::f32::consts::TAU).sin() } else { 0.5 };
        // It flares up and settles.
        let flare = (t * std::f32::consts::PI).sin();
        let size = 9. + 5. * breath + 16. * flare;
        let glow = |x: f32, at: f32| BoxShadow {
            color: alpha(color(x), t * (if p.dark { 0.5 } else { 0.42 } + 0.25 * flare)).into(),
            offset: point(px(at), px(0.)),
            blur_radius: px(size),
            spread_radius: px(-1.),
            inset: false,
        };
        let round = px(28. + RIM);
        let rim = div().absolute().top(px(-RIM)).bottom(px(-RIM)).left(px(-RIM)).right(px(-RIM)).flex().opacity(t).children((0..PIECES).map(|i| {
            let at = |i: usize| color(i as f32 / PIECES as f32);
            div()
                .flex_1()
                .h_full()
                .when(i == 0, |d| d.rounded_l(round))
                .when(i == PIECES - 1, |d| d.rounded_r(round))
                .bg(linear_gradient(90., linear_color_stop(at(i), 0.), linear_color_stop(at(i + 1), 1.)))
        }));
        div()
            .relative()
            .rounded(round)
            .shadow(vec![glow(0.1, -size * 0.35), glow(0.9, size * 0.35), glow(0.5, 0.)])
            .child(rim)
            .child(field.relative())
    }

    /// Says that an assistant answers in this chat by itself, with a way to end it.
    pub fn helper_strip(&self, chat: i64, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let strip = div()
            .relative()
            .pl(px(16.))
            .pr(px(6.))
            .py(px(5.))
            .rounded(px(20.))
            .bg(p.solid)
            .shadow(lifted(&p))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(icon("robot", p.aura[0], 22.))
            .child(div().flex_1().min_w_0().child(div().font_weight(FontWeight::SEMIBOLD).child("Your assistant answers in this chat")).child(div().text_size(self.t(13.)).text_color(p.muted).child("You can still write here yourself.")))
            .child(
                self.tap("helper-stop", "Stop it here")
                    .px(px(16.))
                    .py(px(9.))
                    .rounded_full()
                    .bg(alpha(p.accent, 0.14))
                    .hover(|s| s.bg(alpha(p.accent, 0.22)))
                    .text_color(p.accent)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Stop")
                    .on_click(cx.listener(move |this, _, _, _| this.answer_myself(chat))),
            );
        arrive(self.motion, "helper-strip-in", 0., strip)
    }
}
