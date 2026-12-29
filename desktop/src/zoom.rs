//! Making a picture larger while it is looked at: with the wheel, two fingers, a double click, buttons or keys.

use crate::style::icon;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::path::{Path, PathBuf};

const MOST: f32 = 8.;

/// How a picture lies in the window. It starts anew with every other picture.
#[derive(Clone, Default)]
pub struct Zoom {
    of: PathBuf,
    /// The picture's own size.
    size: (f32, f32),
    scale: f32,
    /// How far its middle is from the middle of its place.
    off: (f32, f32),
    /// Where the pointer and the picture were when it was taken hold of.
    held: Option<((f32, f32), (f32, f32))>,
    moved: bool,
}

impl Zoom {
    fn fit(&self, room: (f32, f32)) -> (f32, f32) {
        let by = (room.0 / self.size.0).min(room.1 / self.size.1).min(1.);
        (self.size.0 * by, self.size.1 * by)
    }

    /// The part of the picture that is under `at` stays there. `at` is counted from the middle.
    fn to(&mut self, scale: f32, at: (f32, f32), room: (f32, f32)) {
        let scale = scale.clamp(1., MOST);
        let by = scale / self.scale;
        self.off = (at.0 - (at.0 - self.off.0) * by, at.1 - (at.1 - self.off.1) * by);
        self.scale = scale;
        self.hold(room);
    }

    /// Never lets go of the edges: no empty space where there is picture left.
    fn hold(&mut self, room: (f32, f32)) {
        let fit = self.fit(room);
        let far = |fit: f32, room: f32| ((fit * self.scale - room) / 2.).max(0.);
        let (x, y) = (far(fit.0, room.0), far(fit.1, room.1));
        self.off = (self.off.0.clamp(-x, x), self.off.1.clamp(-y, y));
    }
}

fn pair(p: Point<Pixels>) -> (f32, f32) {
    (p.x.into(), p.y.into())
}

impl TeleLink {
    /// The place for a picture between the arrows, and where its middle is in the window.
    fn zoom_room(window: &Window) -> (f32, f32) {
        let s = window.viewport_size();
        ((f32::from(s.width) - 180.).max(60.), (f32::from(s.height) - 170.).max(60.))
    }

    fn zoom_by(&mut self, by: f32, at: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        let room = Self::zoom_room(window);
        let middle = self.x.zoom_middle;
        let at = at.map_or((0., 0.), |p| (f32::from(p.x) - middle.0, f32::from(p.y) - middle.1));
        let z = &mut self.x.zoom;
        z.to(z.scale * by, at, room);
        cx.notify();
    }

    /// Plus, minus and nought. True if it was one of them.
    pub fn zoom_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.viewing.is_none() && self.large.is_none() {
            return false;
        }
        match key {
            "+" | "=" => self.zoom_by(1.4, None, window, cx),
            "-" => self.zoom_by(1. / 1.4, None, window, cx),
            "0" => self.zoom_by(0., None, window, cx),
            _ => return false,
        }
        true
    }

    pub fn zoomable(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.x.zoom.of != path {
            // Of the header only, so it costs next to nothing.
            let size = image::image_dimensions(path).map_or((900., 600.), |(w, h)| (w.max(1) as f32, h.max(1) as f32));
            self.x.zoom = Zoom { of: path.to_owned(), size, scale: 1., ..Default::default() };
        }
        let room = Self::zoom_room(window);
        self.x.zoom.hold(room);
        let z = self.x.zoom.clone();
        let (w, h) = z.fit(room);
        let me = cx.entity().downgrade();
        div()
            .id("zoom")
            .relative()
            .w(px(room.0))
            .h(px(room.1))
            .overflow_hidden()
            .child(canvas(move |b, _, cx| {
                let _ = me.update(cx, |this, _| this.x.zoom_middle = pair(b.center()));
            }, |_, _, _, _| {}).absolute().size_full())
            .child(
                img(path.to_owned())
                    .absolute()
                    .left(px((room.0 - w * z.scale) / 2. + z.off.0))
                    .top(px((room.1 - h * z.scale) / 2. + z.off.1))
                    .w(px(w * z.scale))
                    .h(px(h * z.scale))
                    .rounded(px(if z.scale > 1. { 0. } else { 14. }))
                    .object_fit(ObjectFit::Fill),
            )
            .cursor(if z.scale > 1. { if z.held.is_some() { CursorStyle::ClosedHand } else { CursorStyle::OpenHand } } else { CursorStyle::default() })
            .on_scroll(cx.listener(|this, e: &ScrollEvent, window, cx| {
                cx.stop_propagation();
                let lines = match e.delta {
                    ScrollDelta::Pixels(p) => f32::from(p.y) / 60.,
                    ScrollDelta::Lines(l) => l.y / 3.,
                };
                this.zoom_by(1.25f32.powf(lines.clamp(-3., 3.)), Some(e.position), window, cx);
            }))
            .on_pinch(cx.listener(|this, e: &PinchEvent, window, cx| this.zoom_by((1. + e.delta).max(0.2), Some(e.position), window, cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, _, _| {
                let z = &mut this.x.zoom;
                (z.held, z.moved) = (Some((pair(e.position), z.off)), false);
            }))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                let z = &mut this.x.zoom;
                let Some((from, off)) = z.held else { return };
                if e.pressed_button != Some(MouseButton::Left) {
                    z.held = None;
                    return;
                }
                let at = pair(e.position);
                let by = (at.0 - from.0, at.1 - from.1);
                z.moved |= by.0.abs() + by.1.abs() > 4.;
                if z.scale > 1. {
                    z.off = (off.0 + by.0, off.1 + by.1);
                    z.hold(Self::zoom_room(window));
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                let z = &mut this.x.zoom;
                z.held = None;
                let at = e.position();
                let middle = this.x.zoom_middle;
                let beside = (f32::from(at.x) - middle.0).abs() > w * z.scale / 2. || (f32::from(at.y) - middle.1).abs() > h * z.scale / 2.;
                // A click next to the picture closes it, as everywhere around it.
                if beside && !z.moved {
                    return;
                }
                cx.stop_propagation();
                if e.click_count() == 2 {
                    let by = if z.scale > 1. { 0. } else { 2.5 };
                    this.zoom_by(by, Some(at), window, cx);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// The buttons for it, with how large it is.
    pub fn zoom_buttons(&self, cx: &mut Context<Self>) -> AnyElement {
        let one = |id: &'static str, picture: &str, label: &'static str, by: f32, cx: &mut Context<Self>| {
            self.tap(id, label).size(px(48.)).flex_none().rounded_full().hover(|s| s.bg(rgba(0xFFFFFF30))).flex().items_center().justify_center().child(icon(picture, white(), 22.)).on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.zoom_by(by, None, window, cx);
            }))
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .rounded_full()
            .bg(rgba(0xFFFFFF26))
            .child(one("zoom-out", "magnifying-glass-minus", "Smaller", 1. / 1.4, cx))
            .child(div().w(px(48.)).text_center().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(format!("{}%", (self.x.zoom.scale.max(1.) * 100.).round())))
            .child(one("zoom-in", "magnifying-glass-plus", "Larger", 1.4, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{MOST, Zoom};

    #[test]
    fn grows_around_the_pointer_and_keeps_its_edges() {
        let room = (800., 600.);
        let mut z = Zoom { size: (1600., 1200.), scale: 1., ..Default::default() };
        assert_eq!(z.fit(room), (800., 600.));
        z.to(2., (100., 50.), room);
        assert_eq!((z.scale, z.off), (2., (-100., -50.)));
        z.off = (9000., -9000.);
        z.hold(room);
        assert_eq!(z.off, (400., -300.));
        z.to(0., (0., 0.), room);
        assert_eq!((z.scale, z.off), (1., (0., 0.)));
        z.to(99., (0., 0.), room);
        assert_eq!(z.scale, MOST);
        // A small picture is not blown up by itself.
        assert_eq!(Zoom { size: (100., 50.), ..Default::default() }.fit(room), (100., 50.));
    }
}
