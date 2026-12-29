//! What appears over a chat while files are dragged onto it: where to let go, and what happens then.

use crate::files;
use crate::sheet::Sheet;
use crate::style::*;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::path::PathBuf;
use std::time::Duration;

/// Files over the chat. Pictures and films can go the quick way, everything else goes as it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Over {
    quick: bool,
    /// The pointer is over the lower half, the one for the quick way.
    lower: bool,
}

impl Over {
    fn of(all: &[PathBuf], at: Point<Pixels>, place: Bounds<Pixels>) -> Self {
        let quick = !all.is_empty() && all.iter().all(|f| files::is_photo(f) || files::is_film(f));
        Self { quick, lower: quick && at.y > place.center().y }
    }

    /// Whether they are sent as they are, without being made smaller.
    fn whole(self) -> bool {
        !self.lower
    }
}

impl TeleLink {
    pub fn dragged(&mut self, e: &DragMoveEvent<ExternalPaths>, _: &mut Window, cx: &mut Context<Self>) {
        let inside = e.bounds.contains(&e.event.position) && self.sheet.is_none() && self.chat().is_some_and(|c| c.can_send);
        let over = inside.then(|| Over::of(e.drag(cx).paths(), e.event.position, e.bounds));
        if self.x.over != over {
            self.x.over = over;
            cx.notify();
        }
    }

    pub fn dropped(&mut self, dropped: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let over = self.x.over.take();
        let all: Vec<PathBuf> = dropped.paths().iter().filter(|p| p.is_file()).cloned().collect();
        if self.chat().is_some_and(|c| c.can_send) && !all.is_empty() {
            self.open_sheet(Sheet::Files(all), window, cx);
            self.flag = over.is_some_and(Over::whole);
        }
        cx.notify();
    }

    /// Only for test builds, whose window nothing can be dragged onto from outside.
    #[cfg(feature = "driver")]
    pub fn drop_sample(&mut self, how: &str) {
        self.x.over = match how {
            "file" => Some(Over { quick: false, lower: false }),
            "upper" => Some(Over { quick: true, lower: false }),
            "lower" => Some(Over { quick: true, lower: true }),
            _ => None,
        };
    }

    pub fn drop_places(&self, cx: &App) -> Option<AnyElement> {
        // A drag that left the window or was given up ends without a word.
        let over = self.x.over.filter(|_| cx.has_active_drag() || cfg!(feature = "driver"))?;
        let p = self.p;
        let place = |id: &'static str, title: &'static str, about: &'static str, picture: &str, on: bool, wait: f32| {
            let ink = if on { p.accent } else { p.muted };
            let card = div()
                .relative()
                .flex_1()
                .min_h_0()
                .rounded(px(26.))
                .bg(p.solid)
                .shadow(lifted(&p))
                .p(px(12.))
                .child(
                    div()
                        .size_full()
                        .rounded(px(18.))
                        .border_2()
                        .border_dashed()
                        .border_color(if on { p.accent } else { alpha(p.muted, 0.4) })
                        .when(on, |d| d.bg(alpha(p.accent, 0.1)))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(5.))
                        .child(icon(picture, ink, if on { 46. } else { 40. }))
                        .child(div().pt(px(6.)).text_size(self.t(20.)).font_weight(FontWeight::SEMIBOLD).text_color(if on { p.accent } else { p.text }).child(title))
                        .child(div().text_size(self.t(15.)).text_color(if on { p.accent } else { p.muted }).child(about)),
                );
            if !self.motion {
                return card.into_any_element();
            }
            card.with_animation(id, Animation::new(Duration::from_millis(240)), move |d, t| {
                let t = over_soon(t, wait);
                d.opacity(t).top(px((1. - t) * 26.))
            })
            .into_any_element()
        };
        let quick = over.quick;
        Some(
            div()
                .absolute()
                .inset_0()
                .p(px(10.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .bg(alpha(p.base, 0.72))
                .rounded(px(22.))
                .child(place("drop-whole", if quick { "Drop here to send as files" } else { "Drop files here" }, if quick { "without making them smaller" } else { "to send them as they are" }, "file-fill", !over.lower, 0.))
                .when(quick, |d| d.child(place("drop-quick", "Drop here to send", "in the quick way", "image-fill", over.lower, 0.18)))
                .into_any_element(),
        )
    }
}

fn over_soon(t: f32, wait: f32) -> f32 {
    out(((t - wait) / (1. - wait)).clamp(0., 1.))
}

#[cfg(test)]
mod tests {
    use super::{Bounds, Over, PathBuf, point, px, size};

    #[test]
    fn the_lower_half_is_for_pictures_only() {
        let place = Bounds::new(point(px(100.), px(100.)), size(px(200.), px(200.)));
        let at = |y: f32, files: &[&str]| Over::of(&files.iter().map(PathBuf::from).collect::<Vec<_>>(), point(px(150.), px(y)), place);
        assert!(at(120., &["a.jpg", "b.mp4"]).whole());
        assert!(!at(280., &["a.jpg", "b.mp4"]).whole());
        let mixed = at(280., &["a.jpg", "b.pdf"]);
        assert!(mixed.whole() && !mixed.quick);
        assert!(at(280., &[]).whole());
    }
}
