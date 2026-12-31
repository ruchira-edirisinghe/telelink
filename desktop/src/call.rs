//! Calls. Each one has a window of its own: it rings above everything else and stays as the call's window.

use crate::alert;
use crate::line::{self, Heard, Line, Ready};
use crate::sound::Ring;
use crate::style::*;
use crate::window::{TeleLink, first_name, length};
use gpui_kit::component::TitleBar;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use telelink_core::*;

const REACTIONS: [(&str, &str, u32); 5] = [
    ("heart-fill", "Heart", 0xFF7A8A),
    ("thumbs-up-fill", "Thumbs up", 0xFFC65C),
    ("balloon-fill", "Balloon", 0x7FDDD1),
    ("confetti-fill", "Confetti", 0xC9B2FF),
    ("fire-fill", "Fire", 0xFF9B5E),
];
const GREEN: u32 = 0x1E9E5A;
const RED: u32 = 0xD93A2B;

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Ringing,
    Going,
    Over,
}

/// The call on the screen. Number 0 is a look at the screen with the sample chats.
pub struct Talk {
    id: i32,
    /// Counts the calls of this run, so late timers of an old one are ignored.
    run: usize,
    user: i64,
    name: String,
    avatar: Option<String>,
    video: bool,
    stage: Stage,
    /// Empty while both sides are connected.
    status: String,
    emoji: Vec<String>,
    since: Option<Instant>,
    muted: bool,
    camera: bool,
    effects: bool,
    theirs: Option<Arc<RenderImage>>,
    mine: Option<Arc<RenderImage>>,
    /// Number, icon and when it was thrown.
    flying: Vec<(usize, usize, Instant)>,
    thrown: usize,
    line: Option<Line>,
    ring: Option<Ring>,
    window: Option<AnyWindowHandle>,
}

impl Talk {
    fn seconds(&self) -> u32 {
        self.since.map_or(0, |s| s.elapsed().as_secs() as u32)
    }
}

/// Only a frame: what is in it belongs to the main window's state.
struct CallWindow(Entity<TeleLink>);

impl Render for CallWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = self.0.update(cx, |app, cx| app.call_screen(window, cx));
        let (toast, font) = (self.0.read(cx).toast(), self.0.read(cx).font);
        div().size_full().relative().bg(rgb(0x101A1C)).font_family(font).children(screen).children(toast)
    }
}

impl TeleLink {
    fn new_talk(&mut self, id: i32, user: i64, name: String, avatar: Option<String>, video: bool, cx: &mut Context<Self>) {
        self.calls += 1;
        let run = self.calls;
        self.talk = Some(Talk {
            id,
            run,
            user,
            name: if name.trim().is_empty() { "Someone".into() } else { name },
            avatar,
            video,
            stage: Stage::Going,
            status: "Calling".into(),
            emoji: vec![],
            since: None,
            muted: false,
            camera: video,
            effects: false,
            theirs: None,
            mine: None,
            flying: vec![],
            thrown: 0,
            line: None,
            ring: None,
            window: None,
        });
        // Moves the clock and clears reactions that have flown away.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let more = this.update(cx, |this, cx| {
                    let Some(t) = this.talk.as_mut().filter(|t| t.run == run) else { return false };
                    t.flying.retain(|f| f.2.elapsed() < Duration::from_secs(4));
                    cx.notify();
                    true
                });
                if !more.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    fn open_call_window(&mut self, ringing: bool, cx: &mut Context<Self>) {
        let Some(t) = &self.talk else { return };
        let (run, name, app) = (t.run, t.name.clone(), cx.entity());
        let area = cx.primary_display().map(|d| d.visible_bounds());
        let big = if ringing { size(px(380.), px(560.)) } else { size(px(900.), px(640.)) };
        let mut bounds = Bounds::centered(None, big, cx);
        if let (true, Some(a)) = (ringing, area) {
            bounds.origin = point(a.right() - big.width - px(24.), a.bottom() - big.height - px(24.));
        }
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some(format!("{} {name}", if ringing { "Call from" } else { "Call with" }).into()), ..TitleBar::title_bar_options() }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(340.), px(460.))),
            // Typing in another program must not answer a call by accident.
            focus: !ringing,
            ..TitleBar::window_options()
        };
        let mine = app.downgrade();
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            alert::keep_on_top(window, ringing);
            let closed = mine.clone();
            window.on_window_should_close(cx, move |_, cx| {
                let _ = closed.update(cx, |this, cx| {
                    if let Some(t) = this.talk.as_mut().filter(|t| t.run == run) {
                        t.window = None;
                        this.hang_up(cx);
                    }
                });
                true
            });
            cx.new(|cx| {
                cx.observe(&app, |_, _, cx| cx.notify()).detach();
                CallWindow(app)
            })
        });
        cx.spawn(async move |this, cx| {
            let made = opened.await;
            let _ = this.update(cx, |this, cx| match (made, this.talk.as_mut().filter(|t| t.run == run)) {
                (Ok((w, _)), Some(t)) => t.window = Some(w),
                // The call ended before its window was there.
                (Ok((w, _)), None) => drop(w.update(cx, |_, window, _| window.remove_window())),
                (Err(e), _) => this.tell(format!("The call window could not be opened: {e}"), cx),
            });
        })
        .detach();
    }

    /// Outside the current update, because the window draws with this very state.
    fn with_call_window(&self, cx: &mut Context<Self>, what: impl FnOnce(&mut Window) + 'static) {
        if let Some(w) = self.talk.as_ref().and_then(|t| t.window) {
            cx.defer(move |cx| drop(w.update(cx, |_, window, _| what(window))));
        }
    }

    pub fn start_call(&mut self, user: i64, name: String, video: bool, _: &mut Window, cx: &mut Context<Self>) {
        self.sheet = None;
        if self.talk.is_some() {
            return self.tell("Finish the call first.", cx);
        }
        if self.choices.demo {
            let avatar = self.people.iter().find(|p| p.user_id == user).and_then(|p| p.avatar.clone());
            self.new_talk(0, user, name, avatar, video, cx);
            if let Some(t) = &mut self.talk {
                t.since = Some(Instant::now());
                t.status = String::new();
            }
            self.open_call_window(false, cx);
            return cx.notify();
        }
        match line::protocol() {
            Ok(p) => {
                if let Some(e) = &self.engine {
                    self.wants_camera = video;
                    e.start_call(user, video, p);
                }
            }
            Err(e) => self.tell(format!("Calls do not work on this {}: {e}", pc!()), cx),
        }
    }

    /// Follows what Telegram says about the call.
    pub fn call_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.engine.as_ref().and_then(|e| e.live_call()) else { return };
        let ended = matches!(c.stage, CallStage::Ended { .. });
        if self.talk.as_ref().is_none_or(|t| t.id != c.id) {
            // An old call that is over needs no window any more, and one call at a time is enough.
            if ended || self.talk.is_some() {
                if let (CallStage::Incoming, Some(e)) = (&c.stage, &self.engine) {
                    e.end_call(c.id, 0, false);
                }
                return;
            }
            let ringing = c.stage == CallStage::Incoming;
            self.new_talk(c.id, c.user_id, c.name.clone(), c.avatar.clone(), c.video, cx);
            if let Some(t) = &mut self.talk {
                if ringing {
                    t.stage = Stage::Ringing;
                    t.ring = Ring::start(false);
                } else if !std::mem::take(&mut self.wants_camera) {
                    t.camera = false;
                }
            }
            self.open_call_window(ringing, cx);
            if ringing {
                window.request_attention();
                alert::show(c.name.clone(), if c.video { "Incoming video call" } else { "Incoming voice call" }.into(), true);
            }
        }
        let Some(t) = &mut self.talk else { return };
        t.emoji = c.emoji;
        match c.stage {
            CallStage::Incoming => t.status = if c.video { "TeleLink video call" } else { "TeleLink voice call" }.into(),
            CallStage::Waiting { ringing } => {
                t.status = if ringing { "Ringing" } else { "Calling" }.into();
                if ringing && t.ring.is_none() {
                    t.ring = Ring::start(true);
                }
            }
            CallStage::Securing => {
                (t.ring, t.stage) = (None, Stage::Going);
                t.status = "Securing the call".into();
            }
            CallStage::Ready { servers, key, versions, p2p, parameters } => {
                (t.ring, t.stage) = (None, Stage::Going);
                if t.line.is_none() {
                    t.status = "Connecting".into();
                    let line = Line::open(c.id, self.heard.clone());
                    line.mute(t.muted);
                    line.connect(Ready { outgoing: c.outgoing, camera: t.camera, servers, key, versions, p2p, parameters });
                    for data in std::mem::take(&mut self.early) {
                        line.signal(data);
                    }
                    t.line = Some(line);
                }
            }
            CallStage::Ended { reason } => self.over(if reason.is_empty() { "Call ended".into() } else { reason }, cx),
        }
        cx.notify();
    }

    /// Shows for a moment how it ended, then closes the window.
    fn over(&mut self, reason: String, cx: &mut Context<Self>) {
        self.early.clear();
        let Some(t) = self.talk.as_mut().filter(|t| t.stage != Stage::Over) else { return };
        (t.stage, t.status, t.ring, t.line, t.effects, t.camera) = (Stage::Over, reason, None, None, false, false);
        let run = t.run;
        let old = [t.theirs.take(), t.mine.take()];
        self.with_call_window(cx, |w| old.into_iter().flatten().for_each(|i| drop(w.drop_image(i))));
        self.later(2200, cx, move |this, cx| {
            if this.talk.as_ref().is_some_and(|t| t.run == run) {
                this.with_call_window(cx, |w| w.remove_window());
                this.talk = None;
            }
        });
        cx.notify();
    }

    pub fn call_signal(&mut self, call: i32, data: Vec<u8>) {
        match &self.talk {
            Some(Talk { line: Some(line), id, .. }) if *id == call => line.signal(data),
            // The other side may be talking before this one is ready.
            _ => self.early.push(data),
        }
    }

    pub fn heard(&mut self, call: i32, h: Heard, _: &mut Window, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let Some(t) = self.talk.as_mut().filter(|t| t.id == call && t.stage == Stage::Going) else { return };
        match h {
            Heard::Signal(data) => {
                if let Some(e) = engine {
                    e.send_call_signal(call, data);
                }
                return;
            }
            Heard::Connecting => t.status = if t.since.is_some() { "Reconnecting" } else { "Connecting" }.into(),
            Heard::Connected => {
                t.status.clear();
                t.since.get_or_insert_with(Instant::now);
            }
            Heard::Lost => {
                let seconds = t.seconds() as i32;
                if let Some(e) = engine {
                    e.end_call(call, seconds, true);
                }
            }
            Heard::Failed(what) => self.tell(format!("The call has a problem: {what}"), cx),
            Heard::Picture { mine, picture } => {
                let new = Some(crate::wall::picture(picture));
                let old = std::mem::replace(if mine { &mut t.mine } else { &mut t.theirs }, new);
                if let Some(old) = old {
                    self.with_call_window(cx, |w| drop(w.drop_image(old)));
                }
            }
            Heard::Dark => {
                if let Some(old) = t.theirs.take() {
                    self.with_call_window(cx, |w| drop(w.drop_image(old)));
                }
            }
        }
        cx.notify();
    }

    fn answer_call(&mut self, cx: &mut Context<Self>) {
        let (Some(t), Some(e)) = (&mut self.talk, &self.engine) else { return };
        match line::protocol() {
            Ok(p) => {
                (t.ring, t.stage) = (None, Stage::Going);
                t.status = "Answering".into();
                e.accept_call(t.id, p);
                self.with_call_window(cx, |w| {
                    alert::keep_on_top(w, false);
                    w.activate_window();
                });
            }
            Err(e) => self.tell(format!("The call could not be answered: {e}"), cx),
        }
        cx.notify();
    }

    fn hang_up(&mut self, cx: &mut Context<Self>) {
        let Some(t) = &self.talk else { return };
        if t.stage == Stage::Over {
            return;
        }
        if t.id == 0 {
            return self.over("Call ended".into(), cx);
        }
        if let Some(e) = &self.engine {
            e.end_call(t.id, t.seconds() as i32, false);
        }
    }

    fn on_talk(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Talk)) {
        if let Some(t) = &mut self.talk {
            change(t);
            cx.notify();
        }
    }

    pub fn call_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = self.talk.as_ref()?;
        if let Some(l) = &t.line {
            // These pictures are on their way to the screen now, so new ones may come.
            l.busy.iter().for_each(|b| b.store(false, Ordering::Relaxed));
        }
        // Calls look the same in every theme and at every time of the day.
        let p = palette("lagoon", true, self.p.panel != self.p.solid);
        let room = window.viewport_size();
        let ringing = t.stage == Stage::Ringing;
        let small = room.width < px(560.);
        let color = face_color(t.user);
        let black = rgb(0x000000);
        let filled = t.theirs.is_some();
        let picture = if small { 150. } else { 210. };
        let scene = div()
            .absolute()
            .inset_0()
            .bg(linear_gradient(180., linear_color_stop(mix(mix(color, rgb(0x7FC9C0), 0.3), black, 0.15), 0.), linear_color_stop(mix(color, black, 0.62), 1.)))
            .flex()
            .items_center()
            .justify_center()
            .map(|d| match &t.theirs {
                Some(i) => d.bg(black).child(img(i.clone()).size_full().object_fit(ObjectFit::Contain)),
                None => d.child(
                    div()
                        .relative()
                        .when(ringing && self.motion, |d| d.children([0., 0.5].map(|late| wave(picture, late))))
                        .child(div().rounded_full().border_3().border_color(rgba(0xFFFFFF59)).child(face(&p, t.user, &t.name, t.avatar.as_deref(), picture, false))),
                ),
            });
        let said = if !t.status.is_empty() {
            t.status.clone()
        } else if t.id == 0 {
            format!("Preview call, {}", length(t.seconds()))
        } else {
            length(t.seconds())
        };
        let head = div()
            .absolute()
            .top(px(if small { 56. } else { 44. }))
            .left_0()
            .right_0()
            .px(px(24.))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .child(div().max_w_full().truncate().text_size(px(if small { 32. } else { 44. })).line_height(px(if small { 42. } else { 56. })).font_weight(FontWeight::BOLD).child(t.name.clone()))
            .child(div().text_size(px(16.)).font_weight(FontWeight::MEDIUM).child(said))
            .when(!t.emoji.is_empty(), |d| {
                d.child(div().pt(px(10.)).text_size(px(26.)).child(t.emoji.join("  ")))
                    .child(div().text_size(px(13.)).text_color(rgba(0xFFFFFFCC)).child(format!("If {} sees the same four, nobody is listening in.", first_name(&t.name))))
            });

        let foot = div().absolute().bottom(px(24.)).left_0().right_0().flex().flex_col().items_center().gap(px(10.));
        let foot = match t.stage {
            Stage::Over => foot,
            Stage::Ringing => foot.pb(px(10.)).child(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .gap(px(74.))
                    .child(self.big("decline", "phone-disconnect-fill", "Decline", RED, false).on_click(cx.listener(|this, _, _, cx| this.hang_up(cx))))
                    .child(self.big("answer", if t.video { "video-camera-fill" } else { "phone-fill" }, "Answer", GREEN, self.motion).on_click(cx.listener(|this, _, _, cx| this.answer_call(cx)))),
            ),
            Stage::Going => foot
                .when(t.effects, |d| {
                    d.child(arrive(
                        self.motion,
                        "effects",
                        0.,
                        glass(&p).relative().px(px(12.)).py(px(8.)).rounded_full().flex().gap(px(6.)).children(REACTIONS.iter().enumerate().map(|(i, (picture, name, color))| {
                            self.tap(*name, *name).size(px(50.)).rounded_full().flex().items_center().justify_center().hover(|s| s.bg(rgba(0xFFFFFF26))).child(icon(picture, rgb(*color), 29.)).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.on_talk(cx, |t| {
                                        for _ in 0..12 {
                                            t.thrown += 1;
                                            t.flying.push((t.thrown, i, Instant::now()));
                                        }
                                    })
                                },
                            ))
                        })),
                    ))
                })
                .child(
                    glass(&p)
                        .px(px(if small { 12. } else { 20. }))
                        .py(px(12.))
                        .rounded(px(34.))
                        .flex()
                        .gap(px(if small { 10. } else { 18. }))
                        .child(self.control(if t.camera { "video-camera-fill" } else { "video-camera-slash-fill" }, "Camera", t.camera).on_click(cx.listener(|this, _, _, cx| {
                            if this.choices.demo {
                                return this.tell("The camera works in real calls.", cx);
                            }
                            this.on_talk(cx, |t| {
                                t.camera = !t.camera;
                                if let Some(l) = &t.line {
                                    l.camera(t.camera);
                                }
                                if !t.camera {
                                    t.mine = None;
                                }
                            })
                        })))
                        .child(self.control(if t.muted { "microphone-slash-fill" } else { "microphone-fill" }, "Mute", t.muted).on_click(cx.listener(|this, _, _, cx| {
                            this.on_talk(cx, |t| {
                                t.muted = !t.muted;
                                if let Some(l) = &t.line {
                                    l.mute(t.muted);
                                }
                            })
                        })))
                        .child(self.control("sparkle-fill", "Effects", t.effects).on_click(cx.listener(|this, _, _, cx| this.on_talk(cx, |t| t.effects = !t.effects))))
                        .child(self.control("phone-disconnect-fill", "End", false).on_click(cx.listener(|this, _, _, cx| this.hang_up(cx)))),
                ),
        };
        let flying: Vec<_> = t.flying.iter().map(|&(n, which, _)| fly(n, which, room)).collect();
        Some(
            div()
                .size_full()
                .relative()
                .text_color(white())
                .child(scene)
                // Keeps the name and the buttons readable on a bright picture.
                .when(filled, |d| d.child(div().absolute().inset_0().bg(linear_gradient(180., linear_color_stop(rgba(0x0000008C), 0.), linear_color_stop(rgba(0x00000000), 0.4)))))
                .children(flying)
                .children(t.mine.clone().filter(|_| t.camera).map(|i| {
                    div().absolute().right(px(18.)).bottom(px(130.)).w(px(200.)).h(px(130.)).rounded(px(22.)).overflow_hidden().bg(rgb(0x1B2527)).child(img(i).size_full().rounded(px(22.)).object_fit(ObjectFit::Cover))
                }))
                .child(head)
                .child(foot)
                .child(div().absolute().top_0().left_0().right_0().child(TitleBar::new().bg(transparent_black()).border_color(transparent_black())))
                .into_any_element(),
        )
    }

    fn control(&self, picture: &str, name: &'static str, on: bool) -> Tap {
        let end = name == "End";
        let back = if end { rgb(RED) } else if on { rgb(0xFFFFFF) } else { rgba(0xFFFFFF33) };
        self.tap(name, format!("{name}{}", if end { "" } else if on { ", on" } else { ", off" }))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .child(div().size(px(54.)).rounded_full().bg(back).flex().items_center().justify_center().child(icon(picture, if on { rgb(0x10201F) } else { rgb(0xFFFFFF) }, 24.)))
            .child(name)
    }

    fn big(&self, id: &'static str, picture: &str, name: &'static str, fill: u32, beat: bool) -> Tap {
        self.tap(id, name)
            .flex()
            .flex_col()
            .items_center()
            .gap(px(9.))
            .font_weight(FontWeight::MEDIUM)
            .child(
                div()
                    .relative()
                    .size(px(72.))
                    .when(beat, |d| {
                        d.child(div().absolute().rounded_full().bg(rgb(fill)).with_animation("beat", Animation::new(Duration::from_millis(1200)).repeat(), |d, t| {
                            let more = 34. * out(t);
                            d.size(px(72. + more)).left(px(-more / 2.)).top(px(-more / 2.)).opacity((1. - t) * 0.55)
                        }))
                    })
                    .child(div().absolute().inset_0().rounded_full().bg(rgb(fill)).flex().items_center().justify_center().child(icon(picture, rgb(0xFFFFFF), 32.))),
            )
            .child(name)
    }
}

/// Rings going out from the caller's picture.
fn wave(from: f32, late: f32) -> AnyElement {
    div()
        .absolute()
        .rounded_full()
        .border_2()
        .border_color(white())
        .with_animation(("wave", (late * 10.) as usize), Animation::new(Duration::from_millis(2400)).repeat(), move |d, t| {
            let t = (t + late).fract();
            let more = 150. * out(t);
            d.size(px(from + more)).left(px(-more / 2.)).top(px(-more / 2.)).opacity((1. - t) * 0.4)
        })
        .into_any_element()
}

fn fly(n: usize, which: usize, room: Size<gpui_kit::Pixels>) -> AnyElement {
    let (name, _, color) = REACTIONS[which];
    // Spread by the golden ratio, so neighbours never fly on top of each other.
    let x = (n as f32 * 0.618).fract();
    let big = 28. + (n % 5) as f32 * 8.;
    let wait = (n % 12) as f32 * 0.05;
    div()
        .absolute()
        .child(icon(name, rgb(color), big))
        .with_animation(("fly", n), Animation::new(Duration::from_millis(3200)), move |d, t| {
            let t = ((t - wait) / (1. - wait)).clamp(0., 1.);
            d.left(room.width * (0.04 + 0.9 * x) + px((t * 7. + n as f32).sin() * 22.)).top(room.height * (0.86 - 0.86 * t)).opacity(if t == 0. { 0. } else { ((1. - t) * 3.).min(1.) })
        })
        .into_any_element()
}
