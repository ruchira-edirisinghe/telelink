//! Reactions, custom emoji and the effects of messages: everything that is chosen from many small pictures.

use crate::sheet::Sheet;
use crate::style::*;
use crate::window::TeleLink;
use gpui_kit::prelude::*;
use gpui_kit::*;
use telelink_core::*;

/// What stands in a message's menu until Telegram said what fits.
const QUICK: [&str; 7] = ["❤", "👍", "🔥", "🎉", "😁", "😢", "🙏"];

/// What to show for a reaction whose picture is not here yet.
fn stand_in(key: &str) -> &str {
    if key.parse::<i64>().is_ok() { "" } else { key }
}

type Pick = std::rc::Rc<dyn Fn(&mut TeleLink, String, bool, &mut Window, &mut Context<TeleLink>)>;

impl TeleLink {
    /// Runs something when the button of the mouse stays down for a moment. The click after it finds `held`.
    pub fn press(&mut self, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static) {
        self.pressed += 1;
        self.held = false;
        let mine = self.pressed;
        self.later(450, cx, move |this, cx| {
            if this.pressed == mine {
                this.held = true;
                then(this, cx);
            }
        });
    }

    /// One tap reacts, or takes the reaction back. A big one plays over the whole window.
    pub fn react(&mut self, m: &MessageRow, key: &str, big: bool, cx: &mut Context<Self>) {
        let on = big || !m.reactions.iter().any(|r| r.mine && r.key == key);
        if let Some(e) = &self.engine {
            e.react(m.chat_id, m.id, key.into(), on, big);
        }
        if on && self.motion {
            self.bursting += 1;
            let n = self.bursting;
            self.bursts.push((n, m.id, key.into()));
            self.later(1400, cx, move |this, _| this.bursts.retain(|b| b.0 != n));
        }
        cx.notify();
    }

    /// The likeliest reactions, on a plate of their own over the menu of a message. It opens to all of them.
    pub fn quick_reactions(&self, m: &MessageRow, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let Some(e) = &self.engine else { return div().into_any_element() };
        let found = e.choices(m.chat_id, m.id);
        if found.is_none() && self.live.asked.borrow_mut().insert((m.chat_id, m.id)) {
            e.load_choices(m.chat_id, m.id);
        }
        let more = found.as_ref().is_some_and(|c| c.custom || c.keys.len() > 7);
        let keys = found.map_or_else(|| QUICK.map(String::from).to_vec(), |c| c.keys);
        if keys.is_empty() {
            return div().into_any_element();
        }
        let all = Sheet::Reactions(Box::new(m.clone()));
        div()
            .flex()
            .flex_none()
            .gap(px(3.))
            .p(px(5.))
            .rounded_full()
            .bg(p.solid)
            .shadow_xl()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(keys.into_iter().take(7).enumerate().map(|(i, key)| {
                let on = m.reactions.iter().any(|r| r.mine && r.key == key);
                arrive(self.motion, ("quick", i), i as f32 * 0.025, self.reaction(("react", i), m, key, 37., on, true, cx).relative())
            }))
            .when(more, |d| {
                d.child(self.round("react-more", "caret-down-bold", "All reactions", 37.).on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(e) = &this.engine {
                        e.load_emoji_shelf();
                    }
                    this.next_menu(all.clone(), window, cx);
                })))
            })
            .into_any_element()
    }

    /// One reaction to choose. Holding it makes it a big one.
    #[allow(clippy::too_many_arguments)]
    fn reaction(&self, id: impl Into<ElementId>, m: &MessageRow, key: String, wide: f32, on: bool, moving: bool, cx: &mut Context<Self>) -> Tap {
        let p = self.p;
        let (tapped, held) = ((m.clone(), key.clone()), (m.clone(), key.clone()));
        self.tap(id, if stand_in(&key).is_empty() { "Custom emoji".into() } else { key.clone() })
            .size(px(wide))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .when(on, |d| d.bg(alpha(p.accent, 0.3)))
            .hover(|s| s.bg(alpha(p.accent, 0.18)))
            .child(self.emoji(&key, stand_in(&key), wide * 0.76, moving, p.text))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                let (m, key) = held.clone();
                this.press(cx, move |this, cx| {
                    this.close_sheet(cx);
                    this.react(&m, &key, true, cx);
                });
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !std::mem::take(&mut this.held) {
                    this.close_sheet(cx);
                    this.react(&tapped.0, &tapped.1, false, cx);
                }
            }))
    }

    pub fn reaction_rows(&self, m: &MessageRow, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(e) = self.engine.clone() else { return vec![] };
        let mut c = e.choices(m.chat_id, m.id).unwrap_or_default();
        // The same emoji may be written with and without the sign that asks for colour.
        let plain = |s: &str| s.replace('\u{fe0f}', "");
        let words = self.typed(0, cx).trim().to_owned();
        let fits: Option<Vec<String>> = (!words.is_empty()).then(|| find_emoji(words).iter().map(|e| plain(&e.text)).collect());
        if let Some(fits) = &fits {
            c.keys.retain(|k| fits.contains(&plain(k)));
        }
        let mut rows = vec![self.title(if c.tags { "Tag this message" } else { "React" }), self.small("Hold one and it plays over the whole window."), self.form_field(0, cx)];
        if c.keys.is_empty() && fits.is_some() {
            rows.push(self.small("No reaction with this name can be used here."));
        }
        rows.push(
            div()
                .flex()
                .flex_wrap()
                .px(px(4.))
                .children(c.keys.iter().enumerate().map(|(i, key)| {
                    let on = m.reactions.iter().any(|r| r.mine && r.key == *key);
                    self.reaction(("react-all", i), m, key.clone(), 45., on, i < 16, cx)
                }))
                .into_any_element(),
        );
        if c.custom && fits.is_none() {
            let m = m.clone();
            rows.extend(self.custom_rows(&[], cx, std::rc::Rc::new(move |this, key, _, _, cx| {
                this.close_sheet(cx);
                this.react(&m, &key, false, cx);
            })));
        }
        rows
    }

    /// The custom emoji of this account, one set at a time. `first` stands in front of the sets.
    fn custom_rows(&self, first: &[i64], cx: &mut Context<Self>, pick: Pick) -> Vec<AnyElement> {
        let p = self.p;
        let sets = self.engine.as_ref().map(|e| e.emoji_shelf()).unwrap_or_default();
        let mut names: Vec<String> = sets.iter().map(|s| s.title.clone()).collect();
        if !first.is_empty() {
            names.insert(0, "Suggested".into());
        }
        if names.is_empty() {
            return vec![];
        }
        let now = self.x.set.min(names.len() - 1);
        let shown: Vec<(i64, String)> = match (now, first.is_empty()) {
            (0, false) => first.iter().map(|id| (*id, String::new())).collect(),
            (n, plain) => sets[if plain { n } else { n - 1 }].stickers.iter().map(|s| (s.custom, s.emoji.clone())).collect(),
        };
        let tabs = div().id("custom-sets").flex_none().overflow_x_scroll().px(px(6.)).py(px(8.)).flex().gap(px(5.)).children(names.into_iter().enumerate().map(|(i, name)| {
            let on = i == now;
            self.tap(("custom-set", i), name.clone())
                .flex_none()
                .px(px(12.))
                .py(px(5.))
                .rounded_full()
                .bg(alpha(if on { p.accent } else { p.muted }, if on { 0.22 } else { 0.12 }))
                .text_color(if on { p.accent } else { p.text })
                .text_size(self.t(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.x.set = i;
                    cx.notify();
                }))
        }));
        let grid = div().flex().flex_wrap().px(px(4.)).children(shown.into_iter().take(200).enumerate().map(|(i, (id, plain))| {
            let pick = pick.clone();
            self.tap(("custom", i), "Custom emoji")
                .size(px(45.))
                .rounded(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(alpha(p.accent, 0.16)))
                .child(self.emoji(&id.to_string(), &plain, 34., false, p.text))
                .on_click(cx.listener(move |this, _, window, cx| pick(this, id.to_string(), false, window, cx)))
        }));
        vec![tabs.into_any_element(), grid.into_any_element()]
    }

    /// The emoji next to the user's own name.
    pub fn status_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(e) = self.engine.clone() else { return vec![] };
        let has = e.person(e.my_id()).status != 0;
        let mut rows = vec![self.title("Emoji next to my name"), self.small("Everybody sees it behind your name.")];
        if has {
            rows.push(self.deed("no-status", "x", "Take it away", false, cx, |this, _, _| if let Some(e) = &this.engine { e.set_status(0, 0) }));
        }
        let found = self.custom_rows(&e.statuses(), cx, std::rc::Rc::new(|this, key, _, _, cx| {
            this.close_sheet(cx);
            if let (Some(e), Ok(id)) = (&this.engine, key.parse()) {
                e.set_status(id, 0);
            }
        }));
        if found.is_empty() {
            rows.push(div().py(px(18.)).flex().justify_center().child(self.dots(self.p.accent)).into_any_element());
        }
        rows.extend(found);
        rows
    }

    /// What can play when a message arrives.
    pub fn effect_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let all = self.engine.as_ref().map(|e| e.message_effects()).unwrap_or_default();
        let mut rows = vec![self.title("Send with an effect"), self.small("It plays once when the message is seen. Click one to try it.")];
        if all.is_empty() {
            rows.push(div().py(px(18.)).flex().justify_center().child(self.dots(p.accent)).into_any_element());
            return rows;
        }
        rows.push(
            div()
                .flex()
                .flex_wrap()
                .px(px(4.))
                .children(all.into_iter().enumerate().map(|(i, f)| {
                    self.tap(("effect", i), f.emoji.clone())
                        .size(px(45.))
                        .rounded(px(14.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(self.x.effect == f.id, |d| d.bg(alpha(p.accent, 0.3)))
                        .hover(|s| s.bg(alpha(p.accent, 0.16)))
                        .child(self.emoji(&f.emoji, &f.emoji, 32., false, p.text))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.x.effect = f.id;
                            this.with_chat(|e, chat| e.try_effect(chat, f.id));
                            cx.notify();
                        }))
                }))
                .into_any_element(),
        );
        if self.x.effect != 0 {
            rows.push(
                self.pill("effect-send", "Send")
                    .mx(px(6.))
                    .mt(px(8.))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let how = SendOptions { effect: std::mem::take(&mut this.x.effect), ..Default::default() };
                        this.close_sheet(cx);
                        this.send(how, window, cx);
                    }))
                    .into_any_element(),
            );
        }
        rows
    }
}
