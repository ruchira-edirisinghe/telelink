//! The first minute after a login: everything the first screens need is fetched once, while the app shows how
//! far it is. Later starts find it on this device.

use super::*;

/// How far the first loading is. `percent` never goes back.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Setup {
    pub running: bool,
    pub percent: u8,
    /// What is being fetched now, for people.
    pub step: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Chats,
    Messages,
    Pictures,
    Extras,
}

pub(super) struct Job {
    stage: Stage,
    since: Instant,
    /// What this stage waits for: how much there was and how much is still missing.
    all: usize,
    left: usize,
    pictures: Vec<i64>,
    shown: u8,
    told: Instant,
}

/// A slow connection must not lock anybody out, so every stage ends by itself.
const PATIENCE: [u64; 4] = [40, 15, 20, 6];
/// More are still loaded, but behind the open app.
const ENOUGH_CHATS: usize = 300;
const READY_CHATS: usize = 12;
const READY_PICTURES: usize = 60;

impl Job {
    fn new() -> Self {
        Self { stage: Stage::Chats, since: Instant::now(), all: 0, left: 0, pictures: vec![], shown: 2, told: Instant::now() }
    }

    fn enter(&mut self, stage: Stage, n: usize) {
        (self.stage, self.since, self.all, self.left) = (stage, Instant::now(), n, n);
    }

    fn percent(&self, chats: usize) -> u8 {
        let part = if self.all == 0 { 1. } else { 1. - self.left as f32 / self.all as f32 };
        (match self.stage {
            Stage::Chats => 2. + 33. * (chats as f32 / ENOUGH_CHATS as f32).min(1.),
            Stage::Messages => 35. + 25. * part,
            Stage::Pictures => 60. + 30. * part,
            Stage::Extras => 90. + 9. * part,
        }) as u8
    }
}

#[uniffi::export]
impl Engine {
    /// `Change::Setup` says when to read it again.
    pub fn setup(&self) -> Setup {
        let job = lock(&self.inner.job);
        let Some(j) = &*job else { return Setup::default() };
        let step = match j.stage {
            Stage::Chats => "Getting your chats",
            Stage::Messages => "Getting your newest messages",
            Stage::Pictures => "Getting pictures",
            Stage::Extras => "Almost there",
        };
        Setup { running: true, percent: j.shown, step: step.into() }
    }

    /// Opens the app now; what is missing arrives while it is used.
    pub fn skip_setup(&self) {
        self.inner.setup_done();
    }
}

impl Inner {
    fn setup_slot(&self) -> String {
        tag_slot(&self.config, "set-up")
    }

    /// Runs once for every account, right after its login.
    pub(super) fn setup_begin(&self) {
        if lock(&self.prefs).get(&self.setup_slot()).is_some_and(|v| v == "1") || lock(&self.job).is_some() {
            return;
        }
        *lock(&self.job) = Some(Job::new());
        self.emit(Change::Setup);
    }

    /// A new login on this account has everything to fetch again.
    pub(super) fn setup_forget(&self) {
        *lock(&self.job) = None;
        self.keep_pref(self.setup_slot(), String::new());
    }

    fn setup_done(&self) {
        if lock(&self.job).take().is_some() {
            self.keep_pref(self.setup_slot(), "1".into());
            self.emit(Change::Setup);
        }
    }

    pub(super) fn setup_chats_done(&self) {
        let here = lock(&self.job).as_ref().is_some_and(|j| j.stage == Stage::Chats);
        if here {
            self.setup_messages();
        }
    }

    fn newest(&self, n: usize) -> Vec<ChatRow> {
        let mut all = lock(&self.state).list(Filter::All);
        all.truncate(n);
        all
    }

    fn setup_messages(&self) {
        let chats: Vec<i64> = self.newest(READY_CHATS).into_iter().filter(|c| c.secret.is_none()).map(|c| c.id).collect();
        if let Some(j) = &mut *lock(&self.job) {
            j.enter(Stage::Messages, chats.len());
        }
        for chat in chats {
            // Reading ahead does not mark anything as read; only opening a chat does.
            self.call(json!({"@type": "getChatHistory", "chat_id": chat, "from_message_id": 0, "offset": 0, "limit": 40, "only_local": false}), move |me, v| {
                if kind(v) == "messages" {
                    me.take_history(v, chat);
                }
                if let Some(j) = lock(&me.job).as_mut().filter(|j| j.stage == Stage::Messages) {
                    j.left = j.left.saturating_sub(1);
                }
            });
        }
    }

    fn setup_pictures(&self) {
        let shown: Vec<i64> = self.newest(READY_PICTURES).into_iter().filter(|c| c.avatar.is_none()).map(|c| c.id).collect();
        let files: Vec<i64> = {
            let s = lock(&self.state);
            shown.iter().filter_map(|id| s.chats.get(id)).map(|c| c.photo_file).filter(|f| *f != 0).collect()
        };
        // They were asked for already, but the ones on the first screen go before the hundreds below.
        files.iter().for_each(|f| self.download(*f, 24));
        if let Some(j) = &mut *lock(&self.job) {
            j.enter(Stage::Pictures, files.len());
            j.pictures = files;
        }
    }

    fn setup_extras(&self) {
        if let Some(j) = &mut *lock(&self.job) {
            j.enter(Stage::Extras, 1);
        }
        self.load_stickers();
        self.load_wallpapers();
        self.call(json!({"@type": "getOption", "name": "version"}), |me, _| {
            if let Some(j) = &mut *lock(&me.job) {
                j.left = 0;
            }
        });
    }

    /// Looks after the stages. Called over and over by the engine's thread.
    pub(super) fn setup_step(&self) {
        let next = {
            let mut job = lock(&self.job);
            let Some(j) = &mut *job else { return };
            let s = lock(&self.state);
            if j.stage == Stage::Pictures {
                j.left = j.pictures.iter().filter(|f| s.files.get(f).is_none_or(|f| f.path.is_none())).count();
            }
            let chats = s.chats.len();
            let new = j.percent(chats).max(j.shown);
            if new != j.shown && j.told.elapsed() >= CALM {
                (j.shown, j.told) = (new, Instant::now());
                drop((s, job));
                self.emit(Change::Setup);
                return;
            }
            let late = j.since.elapsed().as_secs() >= PATIENCE[j.stage as usize];
            let ready = if j.stage == Stage::Chats { chats >= ENOUGH_CHATS } else { j.left == 0 };
            if !late && !ready {
                return;
            }
            j.stage
        };
        match next {
            Stage::Chats => self.setup_messages(),
            Stage::Messages => self.setup_pictures(),
            Stage::Pictures => self.setup_extras(),
            Stage::Extras => return self.setup_done(),
        }
        self.emit(Change::Setup);
    }
}
