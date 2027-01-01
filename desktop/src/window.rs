//! The window: what it remembers, what happens when something changes, and the panel on the left.

use crate::assist::Assist;
use crate::call::Talk;
use crate::line::Heard;
use crate::lock::Lock;
use crate::picker::Shelf;
use crate::sheet::Sheet;
use crate::sound::{Player, Recorder};
use crate::store::{self, Choices, News};
use crate::style::*;
use crate::wall;
use chrono::{DateTime, Local};
use futures::StreamExt;
use futures::channel::{mpsc, oneshot};
use gpui_kit::accesskit::Role;
use gpui_kit::component::input::{Input, InputEvent, InputState, TextareaState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use telelink_core::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Chats,
    Calls,
    People,
    Settings,
}

/// What the side panel and the bars show, read once per change instead of once per picture on the screen.
#[derive(Default)]
struct Seen {
    chat: Option<ChatRow>,
    folders: Vec<Folder>,
    caught: CatchUp,
    /// How many chats are in the archive, and how many of them have something new.
    archived: (usize, u32),
    /// Unread messages in the accounts that are not on the screen.
    waiting: u32,
    me: (i64, String, Option<String>),
    walls: HashMap<String, Wallpaper>,
}

/// One line of the lists on the left. Only the ones in sight are drawn.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    Choose,
    Update,
    Caught,
    Title(i32),
    Chat(i64, usize),
    Empty,
    New,
    Person(i64, usize),
}

impl Line {
    /// Where the line gets its text from does not matter for its place.
    fn same(self, o: Self) -> bool {
        match (self, o) {
            (Line::Chat(a, _), Line::Chat(b, _)) | (Line::Person(a, _), Line::Person(b, _)) => a == b,
            (a, b) => a == b,
        }
    }
}

/// Habits of the messages, read once when a setting changes.
#[derive(Clone, Copy, Default)]
pub struct Style {
    pub plain: bool,
    pub big: bool,
    pub share: bool,
    /// Telegram's own pictures in place of the computer's emoji, and whether they move by themselves.
    pub art: bool,
    pub play: bool,
}

/// The connections stay with their own account; everything else here belongs to the one on the screen.
pub struct TeleLink {
    engines: BTreeMap<u8, Arc<Engine>>,
    pub engine: Option<Arc<Engine>>,
    news: mpsc::UnboundedSender<News>,
    /// Goes up when all engines are replaced, so late news from the old ones is ignored.
    run: u32,
    pub choices: Choices,

    pub p: Palette,
    pub motion: bool,
    pub scale: f32,
    pub corners: f32,

    pub tab: Tab,
    pub filter: Filter,
    pub pages: Vec<String>,
    pub open: Option<i64>,
    pub chats: Vec<ChatRow>,
    pub messages: Vec<MessageRow>,
    pub tags: Vec<Tag>,
    pub people: Vec<Person>,
    seen: Seen,
    lines: Vec<Line>,
    side_list: ListState,
    /// The button to the newest messages is there.
    pub far: bool,
    /// The list on the screen, and when it came. Its first lines slide in then, but not while scrolling.
    side_key: usize,
    side_since: Instant,
    /// How wide a hard space is, to leave room for the time at the end of a text.
    pub gap: f32,
    /// The space an emoji stands in, for the font that is chosen.
    pub stand: String,
    pub font: &'static str,
    pub themes: Vec<telelink_core::Theme>,
    /// What the search field over the chats found.
    pub found: Option<Findings>,

    pub search: Entity<InputState>,
    pub draft: Entity<TextareaState>,
    pub answer: Entity<InputState>,

    /// The API details of the user's own Telegram app, the page of the guide to them, and its form.
    pub api: Option<ApiKey>,
    pub guide: Option<usize>,
    pub steps: Vec<ApiStep>,
    pub api_id: Entity<InputState>,
    pub api_hash: Entity<InputState>,
    pub api_wrong: Option<String>,

    pub finder: Entity<InputState>,
    /// Counts typing in a search field; only the last one is looked up.
    pub asked: usize,
    pub finds: mpsc::UnboundedSender<(usize, Findings)>,

    pub history: ListState,
    /// A message to go to as soon as it is loaded, and the one that is lit for a moment.
    pub target: Option<i64>,
    pub lit: Option<i64>,
    /// The same for a setting the search led to.
    pub lit_row: Option<String>,
    /// An older part of the chat is shown, without the newest messages.
    pub apart: bool,
    pub commands: Vec<Command>,
    pub command_at: usize,
    pub command_scroll: ScrollHandle,
    /// The newest message when the chat was opened. Only what comes after it moves.
    pub known: i64,
    pub reply: Option<MessageRow>,
    /// The part of it that is answered, if it is not the whole.
    pub quote: Option<Quote>,
    pub edit: Option<MessageRow>,
    typed: Option<Instant>,
    /// What was written but not sent, by chat.
    pub drafts: HashMap<i64, String>,
    pub style: Style,
    /// The open part of the picker, and the one to open next time.
    pub shelf: Option<Shelf>,
    pub last_shelf: Shelf,
    pub pick_find: Entity<InputState>,
    pub pick_scroll: UniformListScrollHandle,
    pub pick_count: usize,
    pub recent: Vec<String>,
    pub set: i64,
    pub finding: Option<Findings>,
    pub profile: bool,
    /// Whose details these are, the bio, and the user name with the number.
    pub about: (i64, String, String),
    pub shared: Shared,
    pub viewing: Option<MessageRow>,
    pub votes: HashMap<i64, Vec<i32>>,
    /// Reactions flying up: number, message and emoji.
    pub bursts: Vec<(usize, i64, String)>,
    pub bursting: usize,

    pub sheet: Option<Sheet>,
    /// Where a right-click menu belongs; nothing for sheets in the middle.
    pub at: Option<Point<Pixels>>,
    pub fields: Vec<Entity<InputState>>,
    pub picked: Vec<i64>,
    pub flag: bool,
    pub tint: u8,
    pub pixels: Vec<u32>,
    pub key_image: Option<Arc<RenderImage>>,
    /// Logging out only to begin the login again.
    pub over_again: bool,

    pub player: Player,
    pub recorder: Option<Recorder>,
    walls: HashMap<String, Option<Arc<RenderImage>>>,
    pub qr: Option<(String, Arc<RenderImage>)>,
    pub talk: Option<Talk>,
    pub calls: usize,
    /// The camera was asked for when this call was started.
    pub wants_camera: bool,
    /// Connection data that came before the call was ready.
    pub early: Vec<Vec<u8>>,
    pub heard: mpsc::UnboundedSender<(i32, Heard)>,

    pub lock: Lock,
    pub assist: Assist,

    pub x: crate::more::Extras,
    /// The window has room for the list or a chat, not for both.
    pub narrow: bool,
    pub live: crate::lively::Lively,
    pub parts: crate::part::Parts,
    pub problem: Option<SharedString>,
    problem_count: usize,
    pub launch: Option<Instant>,
    /// How far the bar of the launch screen is, and since when it is full.
    pub bar: f32,
    pub full: Option<Instant>,
    /// Which of somebody's pictures is on the screen, since when, and whether it fills the window.
    pub slide: (usize, Instant),
    pub slide_waits: Option<Instant>,
    pub large: Option<i64>,
    pub step: usize,
    /// Counts presses of the picture, to tell a long one from a click.
    pub pressed: usize,
    pub held: bool,
}

/// Brings one answer from the engine's thread back to the window.
struct Back<T>(Mutex<Option<oneshot::Sender<T>>>);

impl<T> Back<T> {
    fn give(&self, v: T) {
        if let Some(to) = self.0.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = to.send(v);
        }
    }
}
impl Answer for Back<String> {
    fn done(&self, json: String) {
        self.give(json);
    }
}
impl Pixels_ for Back<Vec<u32>> {
    fn done(&self, colors: Vec<u32>) {
        self.give(colors);
    }
}
use telelink_core::Pixels as Pixels_;
type Pixels = gpui_kit::Pixels;

impl TeleLink {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (news, mut from) = mpsc::unbounded::<News>();
        cx.spawn_in(window, async move |this, cx| {
            while let Some(n) = from.next().await {
                if this.update_in(cx, |this, window, cx| this.arrived(n, window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let (heard, mut from) = mpsc::unbounded::<(i32, Heard)>();
        cx.spawn_in(window, async move |this, cx| {
            while let Some((call, h)) = from.next().await {
                if this.update_in(cx, |this, window, cx| this.heard(call, h, window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        let (finds, mut from) = mpsc::unbounded::<(usize, Findings)>();
        cx.spawn(async move |this, cx| {
            while let Some((number, f)) = from.next().await {
                if this.update(cx, |this, cx| this.answered(number, f, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        Self::watch_updates(cx);
        // What was typed but not sent is kept, also when the program ends.
        let me = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| me.update(cx, |this, cx| this.closing(window, cx)).unwrap_or(true));
        cx.on_app_quit(|this, cx| {
            this.leave_chat(cx);
            async {}
        })
        .detach();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let finder = cx.new(|cx| InputState::new(window, cx).placeholder("Search in this chat"));
        let draft = cx.new(|cx| TextareaState::new(window, cx).placeholder("Message").auto_grow(1, 7).submit_on_enter(true));
        let answer = cx.new(|cx| InputState::new(window, cx));
        let pick_find = cx.new(|cx| InputState::new(window, cx).placeholder("Search emoji"));
        cx.subscribe_in(&pick_find, window, |this, _, e: &InputEvent, _, cx| {
            if matches!(e, InputEvent::Change) {
                this.pick_typed(cx);
            }
        })
        .detach();
        let api_id = cx.new(|cx| InputState::new(window, cx).placeholder("A number"));
        let api_hash = cx.new(|cx| InputState::new(window, cx).placeholder("32 letters and numbers"));
        cx.subscribe_in(&search, window, |this, _, e: &InputEvent, window, cx| {
            match e {
                InputEvent::Change => this.look_outside(window, cx),
                InputEvent::Focus => {
                    if let Some(e) = &this.engine {
                        e.prepare_search();
                    }
                }
                _ => {}
            }
        })
        .detach();
        cx.subscribe_in(&finder, window, |this, _, e: &InputEvent, window, cx| {
            if matches!(e, InputEvent::Change) {
                this.look_inside(window, cx);
            }
        })
        .detach();
        cx.subscribe_in(&draft, window, |this, _, e: &InputEvent, window, cx| match e {
            InputEvent::PressEnter { secondary, shift } => {
                // The field is behind the paperclip's panel then. What is in it must not be sent without the files.
                if matches!(this.sheet, Some(Sheet::Attach)) {
                    if *secondary || (!shift && this.on("enter")) {
                        this.shelf_next(window, cx);
                    }
                    return;
                }
                if !shift && this.hint_key("enter", window, cx) {
                    return;
                }
                if !shift && this.command_key("enter", window, cx) {
                    return;
                }
                if *secondary || (!shift && this.on("enter")) {
                    if this.lent() {
                        return this.submit(window, cx);
                    }
                    this.send(SendOptions::default(), window, cx);
                }
            }
            InputEvent::Change => {
                this.command_at = 0;
                this.hint_typed(cx);
                // What is for the assistant is not typed to the other person.
                let quiet = { let d = this.draft.read(cx).value(); d.is_empty() || crate::assist::wish_in(&d).is_some() };
                if !quiet && this.typed.is_none_or(|t| t.elapsed() > Duration::from_secs(4)) {
                    this.typed = Some(Instant::now());
                    this.with_chat(|e, id| e.typing(id));
                }
                cx.notify();
            }
            _ => {}
        })
        .detach();
        // Selecting words brings up their styles. Everything else the field does is no reason to draw the window again.
        cx.observe(&draft, |this, d, cx| {
            let on = !d.read(cx).selected_range().is_empty();
            if this.x.marking != on {
                this.x.marking = on;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe_in(&answer, window, |this, _, e: &InputEvent, window, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                this.log_in(window, cx);
            }
        })
        .detach();
        cx.subscribe_in(&api_id, window, |this, _, e: &InputEvent, window, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                this.api_hash.update(cx, |i, cx| i.focus(window, cx));
            }
        })
        .detach();
        cx.subscribe_in(&api_hash, window, |this, _, e: &InputEvent, window, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                this.save_api(window, cx);
            }
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            let front = window.is_window_active();
            if let Some(e) = &this.engine {
                e.set_foreground(front);
            }
            this.lock_moved(front, window, cx);
            if front && !this.locked() {
                this.read(window);
            }
            cx.notify();
        })
        .detach();
        cx.observe_window_appearance(window, |this, window, cx| this.paint(window, cx)).detach();
        // Before the message field gets the key: it would copy what is marked there, which is nothing.
        let me = cx.entity().downgrade();
        cx.intercept_keystrokes(move |e, _, cx| {
            let Some(words) = me.read_with(cx, |this, _| this.x.picked.as_ref().filter(|_| !this.locked()).map(|p| p.words.clone())).ok().flatten().filter(|w| !w.is_empty()) else { return };
            let keys = e.keystroke.modifiers;
            if e.keystroke.key == "c" && !keys.shift && !keys.alt && keys.secondary(cx) {
                cx.write_to_clipboard(ClipboardItem::new_string(words));
                return cx.stop_propagation();
            }
            // Any other key is for something else, and Escape only takes the marking away.
            let _ = me.update(cx, |this, cx| {
                this.x.picked = None;
                this.parts.again(crate::part::Place::Chat, cx);
            });
            if e.keystroke.key == "escape" {
                cx.stop_propagation();
            }
        })
        .detach();
        cx.observe_keystrokes(|this, e, window, cx| {
            if this.locked() {
                return;
            }
            let caption = matches!(this.sheet, Some(Sheet::Files(_))) && this.fields.first().is_some_and(|f| f.focus_handle(cx).is_focused(window));
            let writing = this.draft.focus_handle(cx).is_focused(window);
            let keys = e.keystroke.modifiers;
            match e.keystroke.key.as_str() {
                key if writing && (if cfg!(target_os = "macos") { keys.platform } else { keys.control }) && this.on("markdown") => {
                    let sign = match (key, keys.shift) {
                        ("b", false) => "**",
                        ("i", false) => "__",
                        ("x", true) => "~~",
                        ("p", true) => "||",
                        ("m", true) => "`",
                        ("k", false) => "[",
                        _ => return,
                    };
                    this.wrap(sign, window, cx);
                }
                "escape" | "up" | "down" | "tab" if (writing || caption) && this.hint_key(&e.keystroke.key, window, cx) => {}
                "escape" if this.draft.focus_handle(cx).is_focused(window) && this.command_key("escape", window, cx) => {}
                "escape" => this.back(window, cx),
                key @ ("+" | "=" | "-" | "0") if this.zoom_key(key, window, cx) => {}
                key @ ("up" | "down" | "tab") if this.draft.focus_handle(cx).is_focused(window) => drop(this.command_key(key, window, cx)),
                _ => {}
            }
        })
        .detach();

        let mut this = Self {
            engines: BTreeMap::new(),
            engine: None,
            news,
            run: 0,
            choices: Choices::load(),
            p: palette("lagoon", false, true),
            motion: true,
            scale: 1.,
            corners: 20.,
            tab: Tab::Chats,
            filter: Filter::All,
            pages: vec![],
            open: None,
            chats: vec![],
            messages: vec![],
            tags: vec![],
            people: vec![],
            seen: Seen::default(),
            lines: vec![],
            narrow: false,
            far: false,
            side_list: ListState::new(0, ListAlignment::Top, px(300.)),
            side_key: usize::MAX,
            side_since: Instant::now(),
            gap: 4.,
            stand: String::new(),
            font: "Onest",
            themes: vec![],
            found: None,
            search,
            draft,
            answer,
            api: store::api(),
            guide: None,
            steps: api_steps(),
            api_id,
            api_hash,
            api_wrong: None,
            finder,
            asked: 0,
            finds,
            history: ListState::new(0, ListAlignment::Bottom, px(600.)),
            target: None,
            lit: None,
            lit_row: None,
            apart: false,
            commands: vec![],
            command_at: 0,
            command_scroll: ScrollHandle::new(),
            known: 0,
            reply: None,
            quote: None,
            edit: None,
            typed: None,
            drafts: HashMap::new(),
            style: Style::default(),
            shelf: None,
            last_shelf: Shelf::Emoji,
            pick_find,
            pick_scroll: UniformListScrollHandle::new(),
            pick_count: 0,
            recent: vec![],
            set: 0,
            finding: None,
            profile: false,
            about: Default::default(),
            shared: Shared::PhotosAndVideos,
            viewing: None,
            votes: HashMap::new(),
            bursts: vec![],
            bursting: 0,
            sheet: None,
            at: None,
            fields: vec![],
            picked: vec![],
            flag: false,
            tint: 0,
            pixels: vec![],
            key_image: None,
            over_again: false,
            player: Player::default(),
            recorder: None,
            walls: HashMap::new(),
            qr: None,
            talk: None,
            calls: 0,
            wants_camera: false,
            early: vec![],
            heard,
            lock: Lock::default(),
            assist: Assist::new(window, cx),
            x: Default::default(),
            live: Default::default(),
            parts: crate::part::Parts::new(cx),
            problem: None,
            problem_count: 0,
            launch: Some(Instant::now()),
            bar: 0.,
            full: None,
            slide: (0, Instant::now()),
            slide_waits: None,
            large: None,
            step: 0,
            pressed: 0,
            held: false,
        };
        if this.choices.demo || this.api.is_some() {
            this.start(this.choices.demo, window, cx);
        }
        this.lock_at_start();
        this.paint(window, cx);
        Self::tick(window, cx);
        this
    }

    // Accounts

    /// Closes every connection and opens the saved accounts, or one with samples.
    pub fn start(&mut self, demo: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shut();
        self.choices.sample(demo);
        self.choices.save();
        for slot in self.choices.accounts.clone() {
            self.engine_for(slot, cx);
        }
        self.show(self.choices.now, window, cx);
        self.assist_begins();
        if demo && let Some(first) = self.chats.iter().find(|c| c.kind == ChatKind::Person).map(|c| c.id) {
            self.open_chat(first, window, cx);
        }
    }

    pub fn every_engine(&self) -> impl Iterator<Item = &Arc<Engine>> {
        self.engines.values()
    }

    pub fn every_slot(&self) -> Vec<(u8, Arc<Engine>)> {
        self.engines.iter().map(|(s, e)| (*s, e.clone())).collect()
    }

    pub fn shut(&mut self) {
        self.run += 1;
        self.assist.end();
        self.engine = None;
        std::mem::take(&mut self.engines).values().for_each(|e| e.shut_down());
    }

    fn engine_for(&mut self, slot: u8, cx: &mut Context<Self>) -> Option<Arc<Engine>> {
        if let Some(e) = self.engines.get(&slot) {
            return Some(e.clone());
        }
        match store::start(slot, self.choices.demo, self.api.clone(), self.run, self.news.clone()) {
            Ok(e) => {
                self.engines.insert(slot, e.clone());
                self.assist_meets(slot, &e);
                Some(e)
            }
            Err(e) => {
                self.tell(format!("The chat database could not be opened: {e}"), cx);
                None
            }
        }
    }

    fn show(&mut self, slot: u8, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_chat(cx);
        self.drafts.clear();
        if let Some(e) = &self.engine {
            e.set_foreground(false);
        }
        self.engine = self.engine_for(slot, cx);
        (self.live.shelf, self.live.all, self.set) = (None, None, 0);
        self.choices.now = slot;
        self.choices.save();
        (self.filter, self.tab) = (Filter::All, Tab::Chats);
        self.pages.clear();
        self.found = None;
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.sheet = None;
        self.answer.update(cx, |a, cx| a.set_value("", window, cx));
        if let Some(e) = &self.engine {
            e.set_foreground(window.is_window_active());
        }
        self.fresh();
        self.paint(window, cx);
        self.call_changed(window, cx);
    }

    pub fn switch_to(&mut self, slot: u8, window: &mut Window, cx: &mut Context<Self>) {
        if self.talk.is_some() {
            return self.tell("Finish the call first.", cx);
        }
        self.sheet = None;
        if slot != self.choices.now {
            if !self.choices.accounts.contains(&slot) {
                self.choices.accounts.push(slot);
            }
            self.show(slot, window, cx);
        }
        cx.notify();
    }

    /// As many as Telegram's own apps give everybody.
    pub fn free_slot(&self) -> Option<u8> {
        (0..3).find(|s| !self.choices.accounts.contains(s))
    }

    /// Leaves a login that was only started. The account can be added again later.
    pub fn drop_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let gone = self.choices.now;
        self.choices.accounts.retain(|s| *s != gone);
        if self.choices.accounts.is_empty() {
            self.choices.accounts.push(0);
        }
        self.show(self.choices.accounts[0], window, cx);
    }

    pub fn leave_demo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shut();
        self.choices.sample(false);
        self.choices.save();
        self.leave_chat(cx);
        self.pages.clear();
        if self.api.is_some() {
            self.start(false, window, cx);
        }
        self.paint(window, cx);
    }

    /// Slot, number, name, picture and unread messages.
    pub fn every_account(&self) -> Vec<(u8, i64, String, Option<String>, u32)> {
        let list = self.choices.accounts.iter().filter_map(|s| {
            let e = self.engines.get(s)?;
            let me = e.my_id();
            let name = Some(e.my_name()).filter(|n| !n.is_empty()).unwrap_or_else(|| if e.login() == Login::Ready { "You" } else { "Not logged in" }.into());
            Some((*s, me, name, e.chat(me).and_then(|c| c.avatar), e.catch_up().messages))
        });
        list.collect()
    }

    // News

    fn arrived(&mut self, n: News, window: &mut Window, cx: &mut Context<Self>) {
        if n.run != self.run {
            return;
        }
        if n.change == Change::Login {
            // Somebody else may be logged in now.
            if let Some(e) = self.engines.get(&n.slot).cloned() {
                self.assist_meets(n.slot, &e);
            }
        }
        if n.slot != self.choices.now {
            let quiet = matches!(n.change, Change::Messages { .. });
            self.elsewhere(n.slot, n.change, window, cx);
            if quiet {
                return;
            }
            self.look_again();
            return cx.notify();
        }
        let Some(e) = self.engine.clone() else { return };
        match n.change {
            Change::Problem { text } => self.tell(text, cx),
            Change::Login => {
                self.fresh();
                self.paint(window, cx);
                self.show_news();
                self.answer.update(cx, |a, cx| {
                    a.set_value("", window, cx);
                    if e.login() != Login::Ready {
                        a.focus(window, cx);
                    }
                });
                if e.login() == Login::LoggedOut {
                    self.leave_chat(cx);
                    self.pages.clear();
                    // The engine opens a fresh login by itself.
                    if std::mem::take(&mut self.over_again) {
                        return cx.notify();
                    }
                    // The others go on; only the last one leads back to the login screen.
                    if self.choices.accounts.len() > 1 {
                        self.drop_account(window, cx);
                    }
                }
            }
            Change::Messages { chat_id } if self.open == Some(chat_id) => {
                self.look_again();
                self.load(&e, chat_id);
                self.read(window);
                if let Some(id) = self.target {
                    self.jump(id, cx);
                }
            }
            // Of a chat that is not open: nothing in the window shows it.
            Change::Messages { .. } => return,
            Change::Chats | Change::Folders => self.fresh(),
            Change::Settings => {
                self.lock_chosen();
                self.guard(window);
                self.fresh();
                self.paint(window, cx);
            }
            // Pictures of wallpapers, and the themes Telegram sends.
            Change::Wallpapers => {
                self.seen.walls.clear();
                self.paint(window, cx);
            }
            Change::Opened { chat_id } => self.open_chat(chat_id, window, cx),
            Change::OpenedAt { chat_id, message_id } => {
                self.close_sheet(cx);
                if self.open != Some(chat_id) {
                    self.open_chat(chat_id, window, cx);
                }
                // A locked chat opens later, or not at all.
                if self.open == Some(chat_id) && message_id != 0 {
                    self.jump(message_id, cx);
                }
            }
            Change::Seen { .. } => self.x.asks_seen = false,
            Change::Effect { chat_id, message_id, key, sticker, full } if self.open == Some(chat_id) && !self.locked() => self.show_effect(message_id, key, sticker, full),
            Change::Card { page } => self.card(page, cx),
            Change::Go { page } if matches!(self.sheet, Some(Sheet::Page | Sheet::Setting(..))) => {
                self.sheet = Some(Sheet::Page);
                self.card(page, cx);
            }
            Change::Go { page } if self.tab == Tab::Settings => self.go(page),
            Change::Go { page } => self.card(page, cx),
            Change::Invited { invite } => (self.sheet, self.at) = (Some(Sheet::Invited(Box::new(invite))), None),
            Change::Stickers => (self.live.shelf, self.live.all) = (None, None),
            Change::Pack { id } => (self.sheet, self.at) = (Some(Sheet::Pack(id)), None),
            Change::Copy { text, said } => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.tell(said, cx);
            }
            Change::Said { text } => self.tell(text, cx),
            Change::Browse { url } => crate::files::open_link(&url, cx),
            Change::LookForUpdate => self.ask_for_update(cx),
            Change::GetUpdate => self.get_update(cx),
            Change::News { mine } => (self.sheet, self.at) = (Some(Sheet::News(mine)), None),
            Change::Update { version } => crate::alert::show(format!("TeleLink {version} is here"), "Open TeleLink to see what is new and to get it.".into(), false),
            Change::Commands { chat_id } if self.open == Some(chat_id) => self.commands = e.commands(chat_id),
            Change::Web { url } => (self.sheet, self.at) = (Some(Sheet::Leaving(url)), None),
            Change::Call => self.call_changed(window, cx),
            Change::CallSignal { call_id, data } => self.call_signal(call_id, data),
            Change::Notify { chat_id, title, sender, text, silent, .. }
                if (!window.is_window_active() || self.open != Some(chat_id)) => {
                    let mine = (self.choices.accounts.len() > 1).then(|| e.my_name());
                    self.alert(&e, chat_id, title, sender, text, silent, mine);
                }
            _ => {}
        }
        cx.notify();
    }

    /// News from an account that is not on the screen.
    fn elsewhere(&mut self, slot: u8, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.engines.get(&slot).cloned() else { return };
        match change {
            Change::Notify { chat_id, title, sender, text, silent, .. } => self.alert(&e, chat_id, title, sender, text, silent, Some(e.my_name())),
            Change::Call => {
                if let Some(c) = e.live_call() {
                    // One call at a time. A free window answers in the account that was called.
                    if self.talk.is_none() {
                        self.show(slot, window, cx);
                    } else if c.stage == CallStage::Incoming {
                        e.end_call(c.id, 0, false);
                    }
                }
            }
            Change::Login if e.login() == Login::LoggedOut => {
                self.choices.accounts.retain(|s| *s != slot);
                self.choices.save();
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn alert(&self, e: &Engine, chat: i64, title: String, sender: String, text: String, silent: bool, account: Option<String>) {
        if self.choices.demo {
            return;
        }
        let secret = e.chat(chat).is_some_and(|c| c.secret.is_some());
        let text = if secret || !self.on("previews") { "New message".into() } else if sender.is_empty() || sender == title { text } else { format!("{sender}: {text}") };
        let title = account.filter(|a| !a.is_empty()).map_or(title.clone(), |a| format!("{title} (to {a})"));
        // Behind the lock not even the name is shown.
        let (title, text) = if self.locked() { ("TeleLink".into(), "New message".into()) } else { (title, text) };
        let quiet = e.is_quiet(chrono::Timelike::hour(&Local::now()));
        crate::alert::show(title, text, silent || quiet);
    }

    /// Reads the lists again.
    pub fn fresh(&mut self) {
        let Some(e) = &self.engine else { return };
        self.tags = e.tags();
        if let Filter::Tag { id } = self.filter
            && !self.tags.iter().any(|t| t.id == id)
        {
            self.filter = Filter::All;
        }
        self.chats = e.chats(self.filter);
        self.people = e.contacts();
        self.people.sort_by_cached_key(|p| p.name.to_lowercase());
        self.look_again();
    }

    /// Everything around the lists that would be slow to ask for again and again.
    pub fn look_again(&mut self) {
        let Some(e) = self.engine.clone() else { return self.seen = Seen::default() };
        let me = e.my_id();
        ME.store(me, Ordering::Relaxed);
        self.seen = Seen {
            chat: self.open.and_then(|id| e.chat(id)),
            folders: e.folders(),
            caught: e.catch_up(),
            archived: {
                let all = e.chats(Filter::Archived);
                (all.len(), all.iter().filter(|c| c.unread > 0).count() as u32)
            },
            waiting: self.every_account().iter().filter(|a| a.0 != self.choices.now).map(|a| a.4).sum(),
            me: (me, Some(e.my_name()).filter(|n| !n.is_empty()).unwrap_or("You".into()), e.chat(me).and_then(|c| c.avatar)),
            walls: std::mem::take(&mut self.seen.walls),
        };
    }

    /// Somebody closes the window. Says whether it may go, which ends TeleLink.
    fn closing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(e) = self.engine.clone().filter(|_| self.stays()) else {
            self.leave_chat(cx);
            return true;
        };
        if e.pref("stay-told".into()) != "1" {
            e.set_pref("stay-told".into(), "1".into());
            crate::alert::show("TeleLink is still running".into(), format!("Messages and calls keep coming. {}. You can change this in Settings, Notifications.", crate::stay::HOW), true);
        }
        crate::stay::hide(window, cx);
        false
    }

    /// Whether TeleLink goes on without its window. Before the login there is nothing to go on with.
    fn stays(&self) -> bool {
        self.choices.welcomed && self.choices.agreed && self.engine.as_ref().is_some_and(|e| e.login() == Login::Ready) && self.on("stay")
    }

    /// The dark look, as chosen: always, never, as the computer has it, or in the evening.
    pub fn looks_dark(&self, window: &Window) -> bool {
        let system = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        self.engine.as_ref().map_or(system, |e| e.is_dark(system, chrono::Timelike::hour(&Local::now())))
    }

    /// Looks and habits from the settings.
    pub fn paint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dark = self.looks_dark(window);
        crate::stay::keep(self.stays(), cx);
        H24.store(self.pref("clock") == "24", Ordering::Relaxed);
        self.style = Style { plain: self.pref("bubbles") == "0", big: self.on("big-emoji"), share: self.on("share"), art: self.on("art"), play: self.on("autoplay") };
        // Before the chats everything stands on night pictures.
        let ready = self.choices.welcomed && self.choices.agreed && self.engine.as_ref().is_some_and(|e| e.login() == Login::Ready);
        let glass = self.on("glass");
        self.p = match self.engine.as_ref().filter(|_| ready) {
            Some(e) => Palette::of(&e.theme(dark).colors, glass),
            None => palette("lagoon", true, true),
        };
        let dark = self.p.dark;
        self.themes = self.engine.as_ref().filter(|_| ready).map(|e| e.themes(dark)).unwrap_or_default();
        self.seen.walls.clear();
        self.font = family(&self.pref("font"));
        self.side_list.remeasure();
        self.motion = self.on("motion");
        self.scale = self.pref("text").parse::<f32>().unwrap_or(100.) / 100.;
        self.corners = self.pref("corners").parse().unwrap_or(20.);
        let text = cx.text_system();
        let id = text.resolve_font(&gpui_kit::font(self.font));
        self.gap = text.advance(id, px(15. * self.scale), '\u{a0}').map_or(4., |s| f32::from(s.width)).max(2.);
        self.stand = crate::more::room_for_emoji(|t| {
            let run = TextRun { len: t.len(), font: gpui_kit::font(self.font), color: self.p.text.into(), background_color: None, underline: None, strikethrough: None };
            f32::from(window.text_system().shape_line(t.to_owned().into(), px(100.), &[run], None).width) / 100.
        });
        // Another size or font gives every message another height.
        self.history.remeasure();
        let enter = self.on("enter");
        self.draft.update(cx, |d, cx| d.set_submit_on_enter(enter, cx));
        Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx);
        let p = self.p;
        let theme = Theme::global_mut(cx);
        theme.font_family = self.font.into();
        theme.foreground = p.text.into();
        theme.muted_foreground = p.muted.into();
        theme.caret = p.accent.into();
        cx.notify();
    }

    /// Without an account yet, what the core would answer for a new one.
    pub fn pref(&self, name: &str) -> String {
        match &self.engine {
            Some(e) => e.pref(name.into()),
            None => match name {
                "mode" => "system",
                "font" => "onest",
                "app-lock" => "0",
                "theme" => "lagoon",
                "text" => "100",
                "corners" => "20",
                _ => "1",
            }
            .into(),
        }
    }

    pub fn on(&self, name: &str) -> bool {
        self.pref(name) == "1"
    }

    pub fn tell(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        // Long enough to read it.
        let ms = 5000.max(text.chars().count() as u64 * 60);
        self.problem = Some(text);
        self.problem_count += 1;
        let mine = self.problem_count;
        self.later(ms, cx, move |this, _| {
            if this.problem_count == mine {
                this.problem = None;
            }
        });
        cx.notify();
    }

    pub fn later(&self, ms: u64, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            let _ = this.update(cx, |this, cx| {
                then(this, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Waits for one answer from the engine.
    fn wait<T: Send + 'static>(window: &Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static) -> Arc<Back<T>> {
        let (to, from) = oneshot::channel();
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(v) = from.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    then(this, v, window, cx);
                    cx.notify();
                });
            }
        })
        .detach();
        Arc::new(Back(Mutex::new(Some(to))))
    }

    /// One request to TDLib.
    pub fn ask(&self, request: Value, window: &Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, Value, &mut Window, &mut Context<Self>) + 'static) {
        if let Some(e) = &self.engine {
            let back = Self::wait(window, cx, move |this, json: String, window, cx| then(this, serde_json::from_str(&json).unwrap_or_default(), window, cx));
            e.ask(request.to_string(), back);
        }
    }

    pub fn key_picture(&self, chat: i64, window: &Window, cx: &mut Context<Self>) {
        if let Some(e) = &self.engine {
            e.secret_picture(chat, Self::wait(window, cx, |this, v, _, _| this.pixels = v));
        }
    }

    /// Escape closes what is on top.
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.x.editor.is_some() {
            self.close_editor(cx);
        } else if self.card_back(cx) {
        } else if self.sheet.is_some() {
            self.close_sheet(cx);
        } else if self.viewing.is_some() || self.large.is_some() {
            (self.viewing, self.large) = (None, None);
            self.guard(window);
        } else if self.found.is_some() && self.search.focus_handle(cx).is_focused(window) {
            self.clear_search(window, cx);
        } else if self.shelf.is_some() {
            self.shelf = None;
        } else if !self.x.chosen.is_empty() {
            self.x.chosen.clear();
        } else if self.finding.is_some() {
            self.stop_finding();
        } else if self.edit.is_some() || self.reply.is_some() {
            self.stop_editing(window, cx);
        } else if self.profile {
            self.close_profile();
        } else if self.open.is_some() {
            self.leave_chat(cx);
            self.look_again();
            self.guard(window);
            window.blur(cx);
        } else if self.found.is_some() {
            self.clear_search(window, cx);
        } else if matches!(self.filter, Filter::CatchUp | Filter::Archived) {
            self.show_filter(Filter::All);
        } else {
            self.pages.pop();
        }
        cx.notify();
    }

    /// Drops the answer or the change that was begun. What was written before the change is there again.
    pub fn stop_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() {
            let begun = std::mem::take(&mut self.x.begun);
            self.write(begun, window, cx);
        }
        (self.edit, self.reply, self.quote) = (None, None, None);
    }

    /// Starts an answer to this message, or to a part of it. A change that was begun is dropped.
    pub fn answer_to(&mut self, m: &MessageRow, quote: Option<Quote>, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_editing(window, cx);
        (self.reply, self.quote) = (Some(m.clone()), quote);
        self.draft.update(cx, |d, cx| d.focus(window, cx));
        cx.notify();
    }

    /// Puts this into the message field, with the cursor behind it.
    pub fn write(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.update(cx, |d, cx| {
            d.set_value(text, window, cx);
            let end = d.value().len();
            d.set_selected_range(end..end, cx);
        });
    }

    /// Empties a search field and shows everything again.
    fn erase(&mut self, field: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>) {
        field.update(cx, |f, cx| {
            f.set_value("", window, cx);
            f.focus(window, cx);
        });
        if *field == self.search {
            self.look_outside(window, cx);
        } else if *field == self.pick_find {
            self.pick_typed(cx);
        }
        cx.notify();
    }

    /// The cross that empties a field, there while something is typed.
    pub fn eraser(&self, state: &Entity<InputState>, cx: &mut Context<Self>) -> Option<AnyElement> {
        if state.read(cx).value().is_empty() {
            return None;
        }
        let (p, field) = (self.p, state.clone());
        Some(
            self.tap(("erase", state.entity_id()), "Cancel the search")
                .size(px(26.))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(p.muted, 0.2))
                .hover(|s| s.bg(alpha(p.accent, 0.25)))
                .child(icon("x", p.text, 12.))
                .on_click(cx.listener(move |this, _, window, cx| this.erase(&field, window, cx)))
                .into_any_element(),
        )
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.found = None;
    }

    // The open chat

    pub fn chat(&self) -> Option<ChatRow> {
        self.seen.chat.clone().filter(|c| self.open == Some(c.id))
    }

    /// Whether faces stand next to the messages.
    pub fn in_group(&self) -> bool {
        self.seen.chat.as_ref().is_some_and(|c| c.kind == ChatKind::Group)
    }

    pub fn with_chat(&self, what: impl FnOnce(&Engine, i64)) {
        if let (Some(e), Some(id)) = (&self.engine, self.open) {
            what(e, id);
        }
    }

    pub fn read(&self, window: &Window) {
        if window.is_window_active()
            && !self.locked()
            && !self.apart
            && let Some(last) = self.messages.iter().rev().find(|m| !m.outgoing)
        {
            self.with_chat(|e, id| e.mark_read(id, vec![last.id]));
        }
    }

    pub fn open_chat(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.engine.clone() else { return };
        let behind = e.chat(id).is_some_and(|c| c.locked);
        if behind && self.open != Some(id) && self.x.passed.take() != Some(id) {
            return self.pass(id, window, cx);
        }
        if self.open != Some(id) {
            self.leave_chat(cx);
            e.open_chat(id);
            self.open = Some(id);
            // What was begun here earlier is still there.
            let begun = self.drafts.remove(&id).unwrap_or_else(|| e.draft(id));
            self.write(begun, window, cx);
        }
        self.target = None;
        self.seen.chat = e.chat(id);
        self.load(&e, id);
        self.commands = e.commands(id);
        self.known = self.messages.last().map_or(0, |m| m.id);
        self.history.scroll_to_end();
        self.draft.update(cx, |d, cx| d.focus(window, cx));
        self.guard(window);
        self.read(window);
        cx.notify();
    }

    /// Reads the messages again. What is being read stays where it is when others come above or below it.
    pub fn load(&mut self, e: &Engine, chat: i64) {
        let new = e.messages(chat);
        let old = &self.messages;
        self.apart = e.is_apart(chat);
        let first = old.iter().zip(&new).take_while(|(a, b)| a.id == b.id).count();
        let last = old[first..].iter().rev().zip(new[first..].iter().rev()).take_while(|(a, b)| a.id == b.id).count();
        let sent = new.last().is_some_and(|m| m.delivery == Delivery::Sending) && last == 0;
        // The sponsored message, if there is one, keeps the last place.
        if self.history.item_count() != old.len() + 1 {
            self.history.reset(new.len() + 1);
        } else {
            self.history.splice(first..old.len() - last, new.len() - first - last);
            // A changed text or picture can have another height, also where it is not on the screen now.
            for (i, (a, b)) in old[..first].iter().zip(&new).enumerate() {
                if a != b {
                    self.history.remeasure_items(i..i + 1);
                }
            }
        }
        self.messages = new;
        if sent {
            self.history.scroll_to_end();
        }
    }

    pub fn leave_chat(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.open {
            let begun = if self.edit.is_some() { std::mem::take(&mut self.x.begun) } else { self.draft.read(cx).value().to_string() };
            if let Some(e) = &self.engine
                && e.draft(id).trim() != begun.trim()
                && e.chat(id).is_some_and(|c| c.can_send)
            {
                // The other devices get it too.
                e.keep_draft(id, begun.clone());
            }
            if !begun.trim().is_empty() {
                self.drafts.insert(id, begun);
            } else {
                self.drafts.remove(&id);
            }
        }
        self.with_chat(|e, id| e.close_chat(id));
        if self.profile {
            self.close_profile();
        }
        // These files were meant for this chat, and their words have become its draft.
        if matches!(self.sheet, Some(Sheet::Files(_))) {
            self.sheet = None;
            self.fields.clear();
        }
        self.open = None;
        self.messages.clear();
        self.commands.clear();
        self.history.reset(0);
        (self.target, self.lit, self.apart) = (None, None, false);
        (self.reply, self.edit, self.finding, self.viewing, self.recorder) = (None, None, None, None, None);
        self.quote = None;
        self.shelf = None;
        self.x = crate::more::Extras { cards: std::mem::take(&mut self.x.cards), passed: self.x.passed, ..Default::default() };
    }

    /// Secret chats, and chats that may not be copied, cannot be photographed by other programs either.
    pub fn guard(&self, window: &Window) {
        let once = self.viewing.as_ref().is_some_and(|m| m.once);
        let on = !self.choices.demo && (self.on("no-capture") || once || self.chat().is_some_and(|c| c.protected || c.secret.is_some()));
        crate::alert::hide_from_capture(window, on);
    }

    pub fn send(&mut self, how: SendOptions, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.draft.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        // Test builds have no hands for the system's file window.
        #[cfg(feature = "driver")]
        if let Some(how) = text.strip_prefix("//drop ") {
            self.drop_sample(how);
            self.draft.update(cx, |d, cx| d.set_value("", window, cx));
            return cx.notify();
        }
        #[cfg(feature = "driver")]
        if let Some(files) = text.strip_prefix("//files ") {
            let all = files.split(' ').map(Into::into).collect();
            self.draft.update(cx, |d, cx| d.set_value("", window, cx));
            return self.open_sheet(Sheet::Files(all), window, cx);
        }
        if let Some(words) = crate::assist::wish_in(&text).filter(|_| self.edit.is_none()) {
            return self.ask_assistant(words, window, cx);
        }
        let emoji = std::mem::take(&mut self.x.custom);
        match self.edit.take() {
            Some(m) => self.with_chat(|e, id| e.edit_text(id, m.id, text, emoji)),
            None => self.give(Outgoing::Text { text }, SendOptions { emoji, ..how }),
        }
        let begun = std::mem::take(&mut self.x.begun);
        self.write(begun, window, cx);
        cx.notify();
    }

    /// Sends anything, as an answer if one was started.
    pub fn give(&mut self, what: Outgoing, mut how: SendOptions) {
        (how.reply_to, how.quote) = (self.reply.take().map_or(0, |m| m.id), self.quote.take());
        self.with_chat(|e, id| e.send(id, what, how));
        self.history.scroll_to_end();
    }

    /// Files that go together: as albums, or one by one.
    pub fn give_all(&mut self, id: i64, all: Vec<Outgoing>, mut how: SendOptions, together: bool) {
        let picture = |o: &Outgoing| matches!(o, Outgoing::Photo { .. } | Outgoing::Video { .. });
        // Pictures and files can't stand in one album.
        let one_kind = all.iter().all(picture) || all.iter().all(|o| matches!(o, Outgoing::File { .. })) || all.iter().all(|o| matches!(o, Outgoing::Audio { .. }));
        let Some(e) = &self.engine else { return };
        if together && one_kind && all.len() > 1 {
            e.send_album(id, all, how);
        } else {
            for o in all {
                e.send(id, o, how.clone());
                how.reply_to = 0;
            }
        }
        if self.open == Some(id) {
            self.history.scroll_to_end();
        }
    }

    pub fn log_in(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let typed = self.answer.read(cx).value().to_string();
        let text = typed.trim().to_owned();
        let Some(e) = self.engine.as_ref().filter(|_| !text.is_empty()) else { return };
        match e.login() {
            Login::Phone => e.send_phone(text),
            Login::Code { .. } => e.send_code(text),
            Login::Password { .. } => e.send_password(typed),
            Login::Email => e.send_email(text),
            Login::EmailCode { .. } => e.send_email_code(text),
            _ => {}
        }
    }

    // Small parts everything is made of

    pub fn toast(&self) -> Option<AnyElement> {
        let (p, text) = (self.p, self.problem.clone()?);
        Some(
            div()
                .absolute()
                .top(px(46.))
                .left_0()
                .right_0()
                .px(px(16.))
                .flex()
                .justify_center()
                .child(arrive(
                    self.motion,
                    ("problem", self.problem_count),
                    0.,
                    div().relative().min_w_0().max_w(px(560.)).px(px(18.)).py(px(11.)).rounded(px(22.)).bg(p.text).text_color(p.base).font_weight(FontWeight::MEDIUM).child(text),
                ))
                .into_any_element(),
        )
    }

    pub fn t(&self, size: f32) -> Pixels {
        px(size * self.scale)
    }

    /// The same where there is little room, such as under the pictures of the bar at the bottom.
    pub fn snug(&self, size: f32) -> Pixels {
        px(size * self.scale.min(1.2))
    }

    /// Something to press, with a name for people who cannot see it.
    pub fn tap(&self, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Tap {
        let motion = self.motion;
        tappable(div().id(id)).role(Role::Button).aria_label(label).cursor_pointer().active(move |s| if motion { s.opacity(0.65).top(px(1.)) } else { s.opacity(0.8) })
    }

    pub fn round(&self, id: impl Into<ElementId>, picture: &str, label: impl Into<SharedString>, size: f32) -> Tap {
        let (p, label) = (self.p, label.into());
        self.tap(id, label.clone())
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .size(px(size))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(|s| s.bg(alpha(p.accent, 0.18)))
            .child(icon(picture, p.text, size * 0.48))
    }

    pub fn soft(&self, id: impl Into<ElementId>, picture: &str, label: impl Into<SharedString>) -> Tap {
        let (p, label) = (self.p, label.into());
        self.tap(id, label.clone())
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .size(px(38.))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(alpha(p.accent, 0.15))
            .hover(|s| s.bg(alpha(p.accent, 0.3)))
            .child(icon(picture, p.accent, 18.))
    }

    pub fn pill(&self, id: impl Into<ElementId>, text: impl Into<SharedString>) -> Tap {
        let (p, text) = (self.p, text.into());
        self.tap(id, text.clone())
            .h(px(44.))
            .px(px(20.))
            .rounded_full()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .bg(p.accent)
            .text_color(p.on_accent)
            .text_size(self.t(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .hover(|s| s.opacity(0.88))
            .child(text)
    }

    pub fn row(&self, id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Tap {
        self.row_on(id, label, on, None)
    }

    /// `fill` is for themes that have a colour of their own for what is open, and one for its text.
    fn row_on(&self, id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool, fill: Option<(Rgba, Rgba)>) -> Tap {
        let p = self.p;
        self.tap(id, label)
            .flex()
            .items_center()
            .gap(px(11.))
            .p(px(9.))
            .rounded(px(20.))
            .when(on, |d| d.bg(alpha(p.accent, 0.2)))
            .when_some(fill, |d, (fill, ink)| d.bg(fill).text_color(ink))
            .hover(|s| s.bg(fill.map_or(alpha(p.accent, if on { 0.24 } else { 0.1 }), |f| f.0)))
    }

    pub fn section(&self, text: impl Into<SharedString>) -> AnyElement {
        div().px(px(6.)).pt(px(10.)).text_size(self.t(13.)).font_weight(FontWeight::SEMIBOLD).text_color(self.p.muted).child(text.into()).into_any_element()
    }

    pub fn note(&self, text: impl Into<SharedString>) -> AnyElement {
        div().px(px(6.)).text_size(self.t(13.)).text_color(self.p.muted).child(text.into()).into_any_element()
    }

    pub fn nothing(&self, picture: &str, title: &'static str, text: impl Into<SharedString>) -> AnyElement {
        div()
            .py(px(26.))
            .px(px(20.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .text_center()
            .child(art(picture, 170.))
            .child(div().text_size(self.t(17.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().text_size(self.t(14.)).text_color(self.p.muted).child(text.into()))
            .into_any_element()
    }

    /// With a picture it is a search field, which can be emptied with one click.
    pub fn field(&self, state: &Entity<InputState>, picture: Option<&str>, cx: &mut Context<Self>) -> Div {
        div()
            .h(px(42.))
            .pl(px(14.))
            .pr(px(if picture.is_some() { 8. } else { 14. }))
            .rounded_full()
            .bg(self.p.card)
            .shadow(resting(&self.p))
            .flex()
            .items_center()
            .gap(px(6.))
            .children(picture.map(|n| icon(n, self.p.muted, 17.)))
            .child(div().flex_1().min_w_0().child(Input::new(state).appearance(false).text_size(self.t(15.)).line_height(self.t(21.))))
            .children(picture.and_then(|_| self.eraser(state, cx)))
    }

    /// Slot, name and picture of the account on the screen.
    pub fn me(&self) -> (i64, String, Option<String>) {
        self.seen.me.clone()
    }

    /// A finished wallpaper, or nothing while it is being drawn.
    pub fn wall(&mut self, w: &Wallpaper, small: bool, calm: bool, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        self.wall_in(w, &self.p.clone(), small, calm, cx)
    }

    pub fn wall_in(&mut self, w: &Wallpaper, p: &Palette, small: bool, calm: bool, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        let p = *p;
        let key = format!("{}|{:?}|{}|{:?}|{:?}|{:?}|{small}|{calm}", w.id, w.colors, p.dark, p.base, w.path, w.thumb);
        let w = w.clone();
        self.drawn(key, cx, move || wall::paint(&w, &p, if small { (208, 272) } else { (1600, 1000) }, small, calm))
    }

    /// A picture made on another thread, once.
    pub fn drawn(&mut self, key: String, cx: &mut Context<Self>, draw: impl FnOnce() -> image::RgbaImage + Send + 'static) -> Option<Arc<RenderImage>> {
        if let Some(have) = self.walls.get(&key) {
            return have.clone();
        }
        self.walls.insert(key.clone(), None);
        cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async move { draw() }).await;
            let _ = this.update(cx, |this, cx| {
                this.walls.insert(key, Some(wall::picture(made)));
                cx.notify();
            });
        })
        .detach();
        None
    }

    pub fn behind(&mut self, place: &str, round: f32, cx: &mut Context<Self>) -> AnyElement {
        if !self.seen.walls.contains_key(place) {
            let mut w = self.engine.as_ref().map(|e| e.wallpaper(place.into())).unwrap_or_default();
            if w.id.is_empty() {
                w.id = "water".into();
            }
            if w.id == "theme" && let Some(e) = &self.engine {
                w = e.theme(self.p.dark).wallpaper;
            }
            self.seen.walls.insert(place.into(), w);
        }
        let w = self.seen.walls[place].clone();
        let made = self.wall(&w, false, place == "home", cx);
        div()
            .absolute()
            .inset_0()
            .rounded(px(round))
            .bg(self.p.base)
            .children(made.map(|i| img(i).size_full().rounded(px(round)).object_fit(ObjectFit::Cover)))
            .into_any_element()
    }

    // Side panel

    pub fn side(&mut self, e: &Engine, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let sub = self.pages.last().cloned().filter(|_| self.tab == Tab::Settings);
        let page = (self.tab == Tab::Settings).then(|| self.page_of(e, sub.as_deref().unwrap_or("root")));
        let long = match self.tab {
            Tab::Chats => self.found.is_none(),
            tab => tab == Tab::People,
        };
        let rows: Vec<AnyElement> = match self.tab {
            _ if long => vec![],
            Tab::Calls => self.call_rows(e, cx),
            Tab::Settings => self.settings(e, page.as_ref(), cx),
            _ => self.found.as_ref().map(|f| self.results(f, &self.query(cx), cx)).unwrap_or_default(),
        };
        let catching = self.tab == Tab::Chats && self.filter == Filter::CatchUp;
        let stored = self.tab == Tab::Chats && self.filter == Filter::Archived;
        let title: SharedString = match (&page, self.tab) {
            (Some(p), _) if sub.is_some() => p.title.clone().into(),
            (_, Tab::Chats) => if catching { "New messages" } else if stored { "Archive" } else { "Chats" }.into(),
            (_, Tab::Calls) => "Calls".into(),
            (_, Tab::People) => "People".into(),
            (_, Tab::Settings) => "Settings".into(),
        };
        let note = if e.link_is_slow() {
            Some(("wifi-high", "Getting new messages"))
        } else if self.choices.demo {
            Some(("sparkle", "Sample chats. Nothing here is sent."))
        } else {
            None
        };
        let ((me, name, photo), waiting) = (self.seen.me.clone(), self.seen.waiting);
        let picture = self
            .tap("me", "Settings. Hold or right-click for your accounts")
            .relative()
            .rounded_full()
            .child(face(&p, me, &name, photo.as_deref(), 40., false))
            .when(waiting > 0, |d| d.child(div().absolute().top(px(-2.)).right(px(-2.)).size(px(13.)).rounded_full().border_2().border_color(p.solid).bg(p.unread)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pressed += 1;
                    this.held = false;
                    let mine = this.pressed;
                    this.later(450, cx, move |this, _| {
                        if this.pressed == mine {
                            this.held = true;
                            (this.sheet, this.at) = (Some(Sheet::Accounts), None);
                        }
                    });
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    (this.sheet, this.at) = (Some(Sheet::Accounts), None);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.pressed += 1;
                if !std::mem::take(&mut this.held) {
                    this.tab = Tab::Settings;
                    this.search.update(cx, |s, cx| {
                        s.set_value("", window, cx);
                        s.set_placeholder("Search settings", window, cx);
                    });
                    this.found = None;
                    this.pages.clear();
                    cx.notify();
                }
            }));
        let key = (self.tab as usize) * 1000 + self.pages.len() * 100 + self.filter_number();
        if long {
            self.line_up(key, cx);
        }
        let list = if long {
            // Faces and names are drawn only for the lines in sight, however many chats there are.
            list(self.side_list.clone(), cx.processor(|this, i, _, cx| this.side_line(i, cx))).size_full().into_any_element()
        } else {
            div().id(("side", key)).size_full().overflow_y_scroll().px(px(12.)).pb(px(10.)).child(
                div().flex().flex_col().gap(px(6.)).children(
                    rows.into_iter().enumerate().map(|(i, r)| arrive(self.motion, ("in", key * 1000 + i), i as f32 * 0.02, div().relative().child(r))),
                ),
            ).into_any_element()
        };
        glass(&p)
            .shadow(lifted(&p))
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(px(28.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .px(px(16.))
                    .pt(px(14.))
                    .pb(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(catching || stored, |d| {
                        d.child(self.round("catch-back", "caret-left", "All chats", 38.).on_click(cx.listener(|this, _, _, cx| {
                            this.show_filter(Filter::All);
                            cx.notify();
                        })))
                    })
                    .when(sub.is_some(), |d| {
                        d.child(self.round("page-back", "caret-left", "Back", 38.).on_click(cx.listener(|this, _, _, cx| {
                            this.pages.pop();
                            cx.notify();
                        })))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(if sub.is_some() { 22. } else if catching || stored { 26. } else { 30. })).line_height(px(38.)).font_weight(FontWeight::BOLD).truncate().child(title))
                            .when_some(note, |d, (name, text)| {
                                d.child(div().flex().items_center().gap(px(6.)).text_size(self.t(13.)).text_color(p.muted).child(icon(name, p.muted, 15.)).child(div().min_w_0().truncate().child(text)))
                            }),
                    )
                    .child(picture),
            )
            .when(self.tab != Tab::Calls && sub.is_none(), |d| d.child(self.field(&self.search, Some("magnifying-glass"), cx).mx(px(12.)).mb(px(8.))))
            .when(self.tab == Tab::Calls, |d| d.child(self.call_buttons(cx)))
            .when(self.tab == Tab::Chats && !catching && !stored && self.found.is_none(), |d| d.child(self.filters(cx)))
            .child(
                // The scrolling box needs its own fixed-size parent, or the list pushes the tabs out.
                div().flex_1().min_h_0().child(list),
            )
            .child(self.tab_bar(cx))
            .into_any_element()
    }

    /// Only there when something is in the archive.
    fn archive_button(&self, cx: &mut Context<Self>) -> Tap {
        let (p, (all, new)) = (self.p, self.seen.archived);
        let name = SharedString::from(if all == 1 { "Archive, 1 chat".into() } else { format!("Archive, {all} chats") });
        self.tap("archive", name.clone())
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            .relative()
            .size(px(38.))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(alpha(p.accent, 0.15))
            .hover(|s| s.bg(alpha(p.accent, 0.3)))
            .child(icon(if new > 0 { "archive-fill" } else { "archive" }, p.accent, 20.))
            .when(new > 0, |d| d.child(div().absolute().top(px(-5.)).right(px(-5.)).child(self.count(new, false))))
            .on_click(cx.listener(|this, _, window, cx| {
                this.search.update(cx, |s, cx| s.set_value("", window, cx));
                this.found = None;
                this.show_filter(Filter::Archived);
                cx.notify();
            }))
    }

    /// Puts a chat away, or gets it back, and says where it went.
    pub fn archive(&mut self, id: i64, on: bool, cx: &mut Context<Self>) {
        if let Some(e) = &self.engine {
            e.archive_chat(id, on);
        }
        self.tell(if on { "Archived. The box next to your lists opens the archive" } else { "Back with your chats" }, cx);
        self.fresh();
        cx.notify();
    }

    fn filter_number(&self) -> usize {
        match self.filter {
            Filter::All => 0,
            Filter::Unread => 1,
            Filter::Groups => 2,
            Filter::Channels => 3,
            Filter::Archived => 4,
            Filter::CatchUp => 5,
            Filter::Folder { id } => 10 + id.unsigned_abs() as usize % 40,
            Filter::Tag { id } => 50 + id.unsigned_abs() as usize % 50,
        }
    }

    pub fn show_filter(&mut self, f: Filter) {
        self.filter = f;
        if let Some(e) = &self.engine {
            e.load_list(f);
        }
        self.fresh();
    }

    fn filters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        let mut all: Vec<(Filter, SharedString, Option<Rgba>)> = vec![(Filter::All, "All".into(), None), (Filter::Unread, "Unread".into(), None)];
        all.extend(self.tags.iter().map(|t| (Filter::Tag { id: t.id }, t.name.clone().into(), Some(tag_ink(&p, t.color)))));
        all.extend([(Filter::Groups, "Groups".into(), None), (Filter::Channels, "Channels".into(), None)]);
        all.extend(self.seen.folders.iter().map(|f| (Filter::Folder { id: f.id }, f.name.clone().into(), None)));
        div()
            .mx(px(12.))
            .mb(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div().id("filters").flex_1().min_w_0().overflow_x_scroll().rounded_full().bg(alpha(p.muted, 0.13)).p(px(3.)).flex().children(all.into_iter().map(|(f, name, dot)| {
                    let on = self.filter == f;
                    self.tap(SharedString::from(format!("filter-{f:?}")), name.clone())
                        .h(px(32.))
                        .px(px(13.))
                        .flex_none()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(self.t(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .map(|d| if on { d.bg(p.accent).text_color(p.on_accent) } else { d.hover(|s| s.bg(alpha(p.muted, 0.16))) })
                        .children(dot.filter(|_| !on).map(|c| div().size(px(8.)).rounded_full().bg(c)))
                        .child(name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.show_filter(f);
                            cx.notify();
                        }))
                })),
            )
            .when(self.seen.archived.0 > 0, |d| d.child(arrive(self.motion, "archive-in", 0., self.archive_button(cx))))
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        div().bg(p.card).shadow(lifted(&p)).m(px(10.)).p(px(4.)).rounded(px(26.)).flex().children(
            [
                (Tab::Chats, "Chats", "chat-circle"),
                (Tab::Calls, "Calls", "phone"),
                (Tab::People, "People", "users"),
                (Tab::Settings, "Settings", "gear-six"),
            ]
            .map(|(tab, name, picture)| {
                let on = self.tab == tab;
                let ink = if on { p.accent } else { p.text };
                let mark = icon(&if on { format!("{picture}-fill") } else { picture.into() }, ink, 21.);
                let mark = if on && self.motion {
                    mark.with_animation(("tab-on", tab as usize), Animation::new(Duration::from_millis(320)), |m, t| m.size(px(21. * (0.6 + 0.4 * over(t))))).into_any_element()
                } else {
                    mark.into_any_element()
                };
                self.tap(name, name)
                    .flex_1()
                    .h(px(50.))
                    .rounded(px(22.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(2.))
                    .text_size(self.snug(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink)
                    .map(|d| if on { d.bg(alpha(p.accent, 0.16)) } else { d.hover(|s| s.bg(alpha(p.muted, 0.12))) })
                    .child(div().size(px(22.)).flex().items_center().justify_center().child(mark))
                    .child(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.tab = tab;
                        let hint = match tab { Tab::People => "Search people", Tab::Settings => "Search settings", _ => "Search" };
                        this.search.update(cx, |s, cx| s.set_placeholder(hint, window, cx));
                        this.pages.clear();
                        this.search.update(cx, |s, cx| s.set_value("", window, cx));
                        this.found = None;
                        if matches!(this.filter, Filter::CatchUp | Filter::Archived) {
                            this.show_filter(Filter::All);
                        }
                        cx.notify();
                    }))
            }),
        )
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_lowercase()
    }

    /// `on` is the colour of the text where the tag's own colour could not be read.
    pub fn tag_marks(&self, tags: &[Tag], on: Option<Rgba>) -> Option<Div> {
        let first = tags.first()?;
        let ink = on.unwrap_or_else(|| tag_ink(&self.p, first.color));
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .child(div().max_w(px(80.)).truncate().px(px(8.)).py(px(1.)).rounded_full().bg(alpha(ink, 0.15)).text_color(ink).text_size(self.t(12.)).font_weight(FontWeight::SEMIBOLD).child(first.name.clone()))
                .children(tags.iter().skip(1).take(4).map(|t| div().size(px(8.)).rounded_full().bg(tag_ink(&self.p, t.color)))),
        )
    }

    pub fn count(&self, n: u32, quiet: bool) -> Div {
        Self::count_on(&self.p, n, quiet)
    }

    fn count_on(p: &Palette, n: u32, quiet: bool) -> Div {
        div()
            .flex_none()
            .min_w(px(20.))
            .h(px(20.))
            .px(px(6.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.))
            .font_weight(FontWeight::BOLD)
            .map(|d| match p.quiet {
                Some(c) if quiet => d.bg(c).text_color(rgb(0xFFFFFF)),
                None if quiet => d.bg(alpha(p.muted, 0.3)),
                _ => d.bg(p.unread).text_color(p.on_unread),
            })
            .child(n.to_string())
    }

    /// What stands on the left right now, from top to bottom.
    fn lines(&self, cx: &App) -> Vec<Line> {
        let mut out = Vec::new();
        if self.tab == Tab::People {
            let query = self.query(cx);
            if query.is_empty() {
                out.push(Line::New);
            }
            let before = out.len();
            out.extend(self.people.iter().enumerate().filter(|(_, c)| query.is_empty() || c.name.to_lowercase().contains(&query)).map(|(i, c)| Line::Person(c.user_id, i)));
            if out.len() == before {
                out.push(Line::Empty);
            }
            return out;
        }
        let plain = self.filter == Filter::All;
        if plain && self.engine.as_ref().is_some_and(|e| e.update_card().is_some()) {
            out.push(Line::Update);
        }
        if self.filter == Filter::CatchUp {
            out.push(Line::Choose);
        }
        if plain && self.seen.caught.messages > 0 && self.seen.caught.first_chat.is_some() && self.on("catch-up") {
            out.push(Line::Caught);
        }
        let every = self.chats.iter().enumerate().map(|(i, c)| Line::Chat(c.id, i));
        if plain && !self.tags.is_empty() && self.on("group-tags") {
            for (tag, chats) in by_tag(&self.chats, &self.tags) {
                out.push(Line::Title(tag));
                out.extend(chats.into_iter().map(|i| Line::Chat(self.chats[i].id, i)));
            }
        } else {
            out.extend(every);
        }
        if self.chats.is_empty() {
            out.push(Line::Empty);
        }
        out
    }

    /// Tells the list what changed, so it stays where the user scrolled to.
    fn line_up(&mut self, key: usize, cx: &App) {
        let new = self.lines(cx);
        if self.side_key != key {
            (self.side_key, self.side_since) = (key, Instant::now());
            self.side_list.reset(new.len());
        } else if self.side_list.item_count() != self.lines.len() {
            self.side_list.reset(new.len());
        } else {
            let old = &self.lines;
            let first = old.iter().zip(&new).take_while(|(a, b)| a.same(**b)).count();
            let last = old[first..].iter().rev().zip(new[first..].iter().rev()).take_while(|(a, b)| a.same(**b)).count();
            if first < old.len() || first < new.len() {
                self.side_list.splice(first..old.len() - last, new.len() - first - last);
            }
        }
        self.lines = new;
    }

    fn side_line(&mut self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(line) = self.lines.get(i).copied() else { return div().into_any_element() };
        let made = match line {
            Line::Chat(_, at) => self.chats.get(at).map(|c| self.chat_row(c, true, cx)),
            Line::Person(_, at) => self.people.get(at).map(|c| self.person_row(c, cx)),
            other => Some(self.other_line(other, cx)),
        };
        let row = div().relative().px(px(10.)).pb(px(2.)).children(made);
        // Only what is there at the beginning slides in. Lines that scroll into sight are simply there.
        let new = i < 12 && self.side_since.elapsed() < Duration::from_millis(500);
        arrive(self.motion && new, ("in", self.side_key * 1000 + i), i as f32 * 0.02, row)
    }

    fn other_line(&self, line: Line, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        match line {
            Line::Choose => self
                .row("choose-caught", "Choose which chats belong here", false)
                .p(px(13.))
                .child(icon("gear-six", p.accent, 19.))
                .child(div().text_color(p.accent).font_weight(FontWeight::SEMIBOLD).child("Choose which chats belong here"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tab = Tab::Settings;
                    this.go("catch-up".into());
                    cx.notify();
                }))
                .into_any_element(),
            Line::Update => self.update_card(cx),
            Line::Caught => match self.seen.caught.first_chat {
                Some(first) => self.catch_up(&self.seen.caught, first, cx),
                None => div().into_any_element(),
            },
            Line::Title(id) => {
                let tag = self.tags.iter().find(|t| t.id == id);
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(6.))
                    .pt(px(10.))
                    .text_size(self.t(13.))
                    .text_color(p.muted)
                    .font_weight(FontWeight::SEMIBOLD)
                    .children(tag.map(|t| div().size(px(10.)).rounded_full().bg(tag_ink(&p, t.color))))
                    .child(tag.map_or("Everything else".into(), |t| t.name.clone()))
                    .into_any_element()
            }
            Line::New => div()
                .rounded(px(20.))
                .bg(self.p.card)
                .shadow(resting(&self.p))
                .p(px(4.))
                .children(
                    [("user", "New contact", Sheet::NewContact), ("lock", "New secret chat", Sheet::NewSecret), ("users-three", "New group", Sheet::NewGroup), ("screencast", "New channel", Sheet::NewChannel)]
                        .map(|(picture, text, sheet)| {
                            self.line(text, picture, text, false).on_click(cx.listener(move |this, _, window, cx| this.open_sheet(sheet.clone(), window, cx)))
                        }),
                )
                .into_any_element(),
            _ if self.tab == Tab::People => self.nothing("art_empty", "Nobody found", "Your Telegram contacts are listed here."),
            _ => match self.filter {
                Filter::CatchUp => self.nothing("art_fast", "All caught up", "New messages from the chats you chose show up here."),
                Filter::Tag { .. } => self.nothing("art_empty", "Nothing with this tag", "Right-click a chat and choose Add tags."),
                Filter::Archived => self.nothing("art_empty", "The archive is empty", "Right-click a chat and choose Archive to put it away."),
                Filter::Unread => self.nothing("art_fast", "All read", "Chats with new messages show up here."),
                _ => self.nothing("art_empty", "No chats here yet", "They appear as soon as they arrive."),
            },
        }
    }

    fn catch_up(&self, c: &CatchUp, first: i64, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let (more, many) = (c.names.len().saturating_sub(2), c.names.len() > 1);
        let mut names = c.names.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
        if more > 0 {
            names += &format!(" and {more} more");
        }
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .p(px(12.))
            .pl(px(16.))
            .rounded(px(20.))
            .bg(p.own())
            .text_color(p.on_mine)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(self.t(16.)).font_weight(FontWeight::SEMIBOLD).child(if c.messages == 1 { "1 new message".into() } else { format!("{} new messages", c.messages) }))
                    .child(div().text_size(self.t(13.)).text_color(p.mine_muted).truncate().child(names)),
            )
            .child(
                self.tap("catch-up", "Catch up")
                    .flex_none()
                    .px(px(14.))
                    .py(px(8.))
                    .rounded_full()
                    .bg(p.on_mine)
                    .hover(|s| s.opacity(0.85))
                    .text_color(p.mine)
                    .text_size(self.t(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Catch up")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if many {
                            this.show_filter(Filter::CatchUp);
                            cx.notify();
                        } else {
                            this.open_chat(first, window, cx);
                        }
                    })),
            )
            .into_any_element()
    }

    pub fn chat_row(&self, c: &ChatRow, mine: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = c.id;
        let here = self.open == Some(id);
        let fill = self.p.chosen.filter(|_| here);
        let p = if here { self.p.on_chosen() } else { self.p };
        let now = c.activity.as_deref();
        let begun = self.drafts.get(&id).filter(|_| now.is_none() && !c.locked && self.open != Some(id));
        let ink = if now.is_some() { p.accent } else if begun.is_some() { p.danger } else if c.unread > 0 { p.text } else { p.muted };
        let words = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_color(ink)
            .child(match now {
                None if begun.is_some() => SharedString::from(format!("Draft: {}", begun.map(|b| b.replace('\n', " ")).unwrap_or_default())).into_any_element(),
                _ => self.hushed(&now.unwrap_or(&c.preview).replace('\n', " "), ink),
            });
        self.row_on(("chat", id as u64), c.title.clone(), here, fill)
            .child(face(&p, id, &c.title, c.avatar.as_deref(), 46., c.online))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .gap(px(5.))
                            .items_center()
                            .when(c.spam, |d| d.child(spam_mark()))
                            .when(c.secret.is_some() || c.locked, |d| d.child(icon("lock-fill", p.accent, 13.)))
                            .child(div().min_w_0().truncate().text_size(self.t(15.)).font_weight(FontWeight::SEMIBOLD).child(c.title.clone()))
                            .children(self.badges_on(&p, c.verified, c.premium, c.status, 15.))
                            .children(self.tag_marks(&c.tags, fill.map(|f| f.1)))
                            .when(c.muted, |d| d.child(icon("bell-slash", p.muted, 13.)))
                            .child(div().flex_1())
                            .children(self.sent_mark(&p, c.sent.filter(|_| begun.is_none())))
                            .child(
                                div()
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .gap(px(3.))
                                    .text_size(self.t(12.))
                                    .text_color(p.muted)
                                    // The pin and the time share a small plate.
                                    .when(c.pinned, |d| d.px(px(7.)).py(px(1.)).rounded_full().bg(alpha(p.muted, 0.17)).child(icon("push-pin-fill", p.muted, 11.)))
                                    .child(short_time(c.time)),
                            ),
                    )
                    .child(div().flex().gap(px(8.)).items_center().text_size(self.t(14.)).children(c.act.map(|a| self.acting(a, p.accent, 0.95))).child(words)
                        .when(c.mentions > 0, |d| d.child(icon("at", p.accent, 15.)))
                        .when(c.hearts > 0, |d| d.child(icon("heart-fill", p.accent, 14.)))
                        .when(c.unread > 0, |d| d.child(Self::count_on(&p, c.unread, c.muted)))),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.open_chat(id, window, cx)))
            .when(mine, |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                        (this.sheet, this.at) = (Some(Sheet::Chat(id)), Some(e.position));
                        cx.notify();
                    }),
                )
            })
            .into_any_element()
    }

    fn call_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        let big = |id: &'static str, text: &'static str, picture: &str, main: bool| {
            let ink = if main { p.on_accent } else { p.text };
            self.tap(id, text)
                .flex_1()
                .p(px(14.))
                .rounded(px(20.))
                .bg(if main { p.accent } else { p.card })
                .shadow(resting(&p))
                .hover(|s| s.opacity(0.88))
                .text_color(ink)
                .font_weight(FontWeight::SEMIBOLD)
                .flex()
                .items_center()
                .gap(px(10.))
                .child(icon(picture, ink, 22.))
                .child(text)
        };
        div()
            .mx(px(12.))
            .mb(px(8.))
            .flex()
            .gap(px(8.))
            .child(big("new-call", "New call", "phone-fill", true).on_click(cx.listener(|this, _, window, cx| this.open_sheet(Sheet::NewCall, window, cx))))
            .child(big("link", "Create link", "link", false).on_click(cx.listener(|this, _, window, cx| this.call_link(window, cx))))
    }

    /// Makes a group call that anyone with the link can join, without joining it.
    fn call_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.choices.demo {
            return self.tell("Call links need a real account.", cx);
        }
        self.ask(json!({"@type": "createGroupCall", "join_parameters": null}), window, cx, |this, made, window, cx| {
            let Some(id) = made["group_call_id"].as_i64().filter(|v| *v != 0) else {
                return this.tell(made["message"].as_str().unwrap_or("Telegram did not make a link.").to_owned(), cx);
            };
            this.ask(json!({"@type": "getGroupCall", "group_call_id": id}), window, cx, |this, call, _, cx| match call["invite_link"].as_str() {
                Some(url) if !url.is_empty() => (this.sheet, this.at) = (Some(Sheet::Link(url.into())), None),
                _ => this.tell("Telegram did not give a link.", cx),
            });
        });
    }

    pub fn person_row(&self, c: &Person, cx: &mut Context<Self>) -> AnyElement {
        let (user, name, online) = (c.user_id, c.name.as_str(), c.online);
        let called = name.to_owned();
        self.row(("person", user as u64), name.to_owned(), false)
            .child(face(&self.p, user, name, c.avatar.as_deref(), 42., online))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(div().min_w_0().truncate().text_size(self.t(15.)).font_weight(FontWeight::SEMIBOLD).child(name.to_owned()))
                            .children(self.badges(c.verified, c.premium, c.status, 15.)),
                    )
                    .when(online, |d| d.child(div().text_size(self.t(13.)).text_color(self.p.accent).child("online"))),
            )
            .child(self.soft(("call-person", user as u64), "phone-fill", format!("Call {name}")).on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                (this.sheet, this.at) = (Some(Sheet::Call(user, called.clone())), None);
                cx.notify();
            })))
            .on_click(cx.listener(move |this, _, _, _| {
                if let Some(e) = &this.engine {
                    e.open_person(user);
                }
            }))
            .into_any_element()
    }

    fn call_rows(&self, e: &Engine, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        let mut rows = Vec::new();
        rows.push(self.section("Recent"));
        let calls = e.calls();
        if calls.is_empty() {
            rows.push(self.nothing("art_calls", "No calls yet", "Calls you make and miss are kept here."));
        }
        for c in calls {
            let what = if c.missed { "Missed".into() } else { length(c.seconds) };
            let user = e.chat(c.chat_id).map_or(0, |r| r.user_id);
            let name = c.name.clone();
            rows.push(
                self.row(("call", c.id as u64), c.name.clone(), false)
                    .child(face(&p, c.chat_id, &c.name, c.avatar.as_deref(), 48., false))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(div().min_w_0().truncate().text_size(self.t(16.)).font_weight(FontWeight::SEMIBOLD).text_color(if c.missed { p.danger } else { p.text }).child(c.name))
                                    .children(self.badges_of(c.chat_id, 15.)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .text_size(self.t(13.))
                                    .text_color(p.muted)
                                    .child(icon(if c.outgoing { "arrow-up-right" } else { "arrow-down-left" }, p.muted, 14.))
                                    .child(format!("{what}, {}", short_time(c.time))),
                            ),
                    )
                    .when(user != 0, |d| {
                        d.child(self.soft(("again", c.id as u64), if c.video { "video-camera-fill" } else { "phone-fill" }, format!("Call {name}")).on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.start_call(user, name.clone(), c.video, window, cx);
                        })))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| this.open_chat(c.chat_id, window, cx)))
                    .into_any_element(),
            );
        }
        rows
    }
}

impl Render for TeleLink {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        let login = self.engine.as_ref().map(|e| e.login());
        let locked = self.locked();
        self.assist_locked(locked, cx);
        let ready = self.engine.clone().filter(|_| login == Some(Login::Ready) && self.choices.welcomed && self.choices.agreed && !locked);
        self.narrow = window.viewport_size().width < px(crate::part::BOTH);
        let hint = if self.lent() { "Add a caption" } else { "Message" };
        if self.x.hinted != hint {
            self.x.hinted = hint;
            self.draft.update(cx, |d, cx| d.set_placeholder(hint, window, cx));
        }
        // Dots instead of the typed password.
        let secret = matches!(login, Some(Login::Password { .. }));
        if ready.is_none() {
            self.answer.update(cx, |a, cx| a.set_masked(secret, window, cx));
        }
        // Whatever held the keyboard is gone, a sheet for example: go on writing.
        if ready.is_some() && self.open.is_some() && self.sheet.is_none() && self.viewing.is_none() && self.large.is_none() && window.focused(cx).is_none() {
            self.draft.update(cx, |d, cx| d.focus(window, cx));
        }
        let behind = if ready.is_some() || locked { self.behind("home", 0., cx) } else { self.scene() };
        let body = match &ready {
            _ if locked => self.lock_screen(cx),
            Some(e) if e.setup().running => self.setting_up(e.setup(), cx),
            Some(_) => {
                div().flex_1().min_h_0().flex().gap(px(12.)).px(px(12.)).pb(px(12.))
                    // The list and a chat need some room. In a small window there is one of them.
                    .when(!self.narrow || self.open.is_none(), |d| d.child(self.parts.side(self.narrow)))
                    .when(!self.narrow || self.open.is_some(), |d| d.child(self.parts.chat()))
                    .into_any_element()
            }
            None if !self.choices.welcomed || !self.choices.agreed => self.welcome(cx),
            None if self.needs_guide() => self.api_guide(cx),
            None => self.login(cx),
        };
        let launch = self.launching(window, cx);
        // On Linux its button would end the window without asking.
        let bar = TitleBar::new().bg(transparent_black()).border_color(transparent_black()).on_close_window(cx.listener(|this, _, window, cx| {
            if this.closing(window, cx) {
                window.remove_window();
            }
        }));
        div()
            .size_full()
            .relative()
            .font_family(self.font)
            .text_size(self.t(15.))
            .text_color(p.text)
            .child(behind)
            .child(div().size_full().relative().flex().flex_col().child(bar).child(body))
            // Nothing of the chats may be drawn behind the lock, open pictures and menus included.
            .child(self.no_part(cx))
            .when(!locked, |d| d.child(self.parts.over()))
            .child(self.no_part(cx))
            // Letting go ends a long press, wherever the pointer is by then.
            .capture_any_mouse_up(cx.listener(|this, _, _, _| {
                this.pressed += 1;
                if let Some(p) = &mut this.x.picked {
                    p.held = false;
                }
                // Only a click, nothing was marked.
                this.x.picked.take_if(|p| p.words.is_empty());
            }))
            // The next press marks something else, or nothing. Only the menu is asked for with the other button.
            .capture_any_mouse_down(cx.listener(|this, e: &MouseDownEvent, _, cx| {
                if e.button == MouseButton::Left && this.sheet.is_none() && this.x.picked.take().is_some() {
                    this.parts.again(crate::part::Place::Chat, cx);
                }
            }))
            .children(launch)
            .children(self.toast())
            .child(self.end(cx))
    }
}

/// The places of the chats under the first of their tags, in the order of the tags, and the untagged ones (0) last.
fn by_tag(chats: &[ChatRow], tags: &[Tag]) -> Vec<(i32, Vec<usize>)> {
    let first = |c: &ChatRow| c.tags.first().map_or(0, |t| t.id);
    tags.iter()
        .map(|t| t.id)
        .chain([0])
        .map(|t| (t, (0..chats.len()).filter(|i| first(&chats[*i]) == t).collect::<Vec<_>>()))
        .filter(|(_, c)| !c.is_empty())
        .collect()
}

/// A guess about a stranger. It leaves once they are saved or the user says it is wrong.
pub fn spam_mark() -> Div {
    div().flex_none().px(px(6.)).py(px(1.)).rounded(px(7.)).bg(rgb(0xD02A1E)).text_color(white()).text_size(px(11.)).font_weight(FontWeight::BOLD).child("SPAM")
}

pub fn first_name(name: &str) -> String {
    name.split(' ').next().unwrap_or(name).into()
}

pub fn local(seconds: i64) -> DateTime<Local> {
    DateTime::from_timestamp(seconds, 0).unwrap_or_default().with_timezone(&Local)
}

/// Whether times are written like 14:30.
static H24: AtomicBool = AtomicBool::new(false);

pub fn clock(seconds: i64) -> String {
    local(seconds).format(if H24.load(Ordering::Relaxed) { "%H:%M" } else { "%-I:%M %p" }).to_string()
}

/// "last seen 5 minutes ago", as far as Telegram tells.
pub fn last_seen(seen: i64, now: i64) -> Option<String> {
    let ago = now - seen;
    Some(match seen {
        0 => return None,
        -1 => "last seen recently".into(),
        -2 => "last seen within a week".into(),
        i64::MIN..-2 => "last seen within a month".into(),
        _ if ago < 60 => "last seen just now".into(),
        _ if ago < 120 => "last seen a minute ago".into(),
        _ if ago < 3600 => format!("last seen {} minutes ago", ago / 60),
        _ => match (local(now).date_naive() - local(seen).date_naive()).num_days() {
            0 => format!("last seen at {}", clock(seen)),
            1 => format!("last seen yesterday at {}", clock(seen)),
            _ => format!("last seen on {}", local(seen).format("%-d %B")),
        },
    })
}

/// 1204 as "1,204".
pub fn many(n: u32) -> String {
    let text = n.to_string();
    text.char_indices().fold(String::new(), |mut out, (i, c)| {
        if i > 0 && (text.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
        out
    })
}

/// The second line of a chat that is not being written in right now.
pub fn presence(c: &ChatRow) -> Option<String> {
    let of = |n: u32, one: &str| if n == 1 { format!("1 {one}") } else { format!("{} {one}s", many(n)) };
    match c.kind {
        ChatKind::Person if c.online => Some("online".into()),
        ChatKind::Person => last_seen(c.seen, Local::now().timestamp()),
        ChatKind::Group if c.members == 0 => Some("group".into()),
        ChatKind::Group if c.here > 1 => Some(format!("{}, {} online", of(c.members, "member"), many(c.here))),
        ChatKind::Group => Some(of(c.members, "member")),
        ChatKind::Channel if c.members == 0 => Some("channel".into()),
        ChatKind::Channel => Some(of(c.members, "subscriber")),
        ChatKind::Bot => Some("bot".into()),
        ChatKind::Saved => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn says_when_somebody_was_here() {
        let now = Local::now().timestamp();
        let of = |seen| last_seen(seen, now).unwrap_or_default();
        assert_eq!((of(0).as_str(), of(-1).as_str(), of(-3).as_str()), ("", "last seen recently", "last seen within a month"));
        assert_eq!((of(now - 5).as_str(), of(now - 61).as_str(), of(now - 600).as_str()), ("last seen just now", "last seen a minute ago", "last seen 10 minutes ago"));
        assert!(of(now - 40 * 86_400).starts_with("last seen on "));
        assert_eq!((many(7), many(1204), many(1_000_000)), ("7".into(), "1,204".into(), "1,000,000".into()));
    }
}

pub fn short_time(seconds: i64) -> String {
    if seconds == 0 {
        return String::new();
    }
    let t = local(seconds);
    match (Local::now().date_naive() - t.date_naive()).num_days() {
        ..=0 => clock(seconds),
        1 => "Yesterday".into(),
        2..=6 => t.format("%a").to_string(),
        _ => t.format("%-d %b").to_string(),
    }
}

pub fn day_name(seconds: i64) -> String {
    let t = local(seconds);
    match (Local::now().date_naive() - t.date_naive()).num_days() {
        ..=0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => t.format("%A, %-d %B %Y").to_string(),
    }
}

pub fn length(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
