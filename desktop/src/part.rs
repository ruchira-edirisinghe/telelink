//! The window in parts that are drawn one by one: what moves in a chat costs nothing in the list beside it.

use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// The window itself: the welcome pages, the login and whatever has no part of its own.
    Whole,
    Side,
    Chat,
    /// Menus, dialogs, large pictures and effects.
    Over,
}

pub const PLACES: usize = 4;

pub struct Part {
    of: WeakEntity<TeleLink>,
    place: Place,
}

pub struct Parts {
    side: Entity<Part>,
    chat: Entity<Part>,
    over: Entity<Part>,
}

impl Parts {
    pub fn new(cx: &mut Context<TeleLink>) -> Self {
        let whole = cx.entity();
        let mut part = |place| {
            cx.new(|cx| {
                // Whatever changes the window's state may change every part.
                cx.observe(&whole, |_, _, cx| cx.notify()).detach();
                Part { of: whole.downgrade(), place }
            })
        };
        Self { side: part(Place::Side), chat: part(Place::Chat), over: part(Place::Over) }
    }

    /// The list of chats, or whatever is shown in its place. Alone it takes the whole window.
    pub fn side(&self, alone: bool) -> AnyElement {
        let room = StyleRefinement::default().h_full();
        let room = if alone { room.flex_1().min_w_0() } else { room.w(px(SIDE)).flex_none() };
        AnyView::from(self.side.clone()).cached(room).into_any_element()
    }

    pub fn chat(&self) -> AnyElement {
        AnyView::from(self.chat.clone()).cached(StyleRefinement::default().flex_1().min_w_0().h_full()).into_any_element()
    }

    pub fn over(&self) -> AnyElement {
        AnyView::from(self.over.clone()).cached(StyleRefinement::default().absolute().inset_0().size_full()).into_any_element()
    }

    /// Draws one part again and leaves the others as they are.
    pub fn again(&self, place: Place, cx: &mut Context<TeleLink>) {
        match place {
            Place::Whole => cx.notify(),
            Place::Side => self.side.update(cx, |_, cx| cx.notify()),
            Place::Chat => self.chat.update(cx, |_, cx| cx.notify()),
            Place::Over => self.over.update(cx, |_, cx| cx.notify()),
        }
    }
}

/// How wide the list of chats is.
pub const SIDE: f32 = 362.;
/// From this width on the list and a chat are shown next to each other.
pub const BOTH: f32 = 760.;
/// Room for the panel with the emoji, the widest thing in a chat.
pub const LEAST: f32 = 460.;

impl Render for Part {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let place = self.place;
        self.of.update(cx, |t, cx| t.part(place, window, cx)).unwrap_or_else(|_| div().into_any_element())
    }
}

impl TeleLink {
    fn part(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.live.place.set(place);
        let Some(e) = self.engine.clone().filter(|_| !self.locked()) else { return div().into_any_element() };
        match place {
            Place::Whole => div().into_any_element(),
            Place::Side => div().size_full().flex().child(self.side(&e, cx)).into_any_element(),
            Place::Chat => div().size_full().flex().child(self.conversation(&e, window, cx)).into_any_element(),
            Place::Over => {
                let shown = self.over_all(window);
                let (viewer, large) = (self.viewer(window, cx), self.large_picture(window, cx));
                let dialog = self.dialog(window, cx);
                let editor = self.editor_view(window, cx);
                div().size_full().relative().children(viewer).children(large).children(dialog).children(editor).children(shown).into_any_element()
            }
        }
    }

    /// The last thing on the screen: everything in sight was asked for by now.
    pub fn end(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let me = cx.entity().downgrade();
        canvas(
            move |_, window, cx| {
                let _ = me.update(cx, |t, cx| t.go_on(window, cx));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }

    /// What comes after a part in the window belongs to the window again.
    pub fn no_part(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let me = cx.entity().downgrade();
        canvas(
            move |_, _, cx| {
                let _ = me.update(cx, |t, _| t.live.place.set(Place::Whole));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }
}
