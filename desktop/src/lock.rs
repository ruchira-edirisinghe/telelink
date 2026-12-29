//! The app lock: after a while away the chats are covered until Windows Hello or the Mac knows the user. It
//! keeps people at this computer out. The database itself is encrypted whether the lock is on or not.

use crate::window::TeleLink;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::time::{Duration, Instant};
use telelink_core::Login;

/// What the system says about the person in front of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen {
    User,
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    Nobody,
    /// Windows Hello or the Mac's password is not set up, or switched off.
    Missing,
}

#[derive(Default)]
pub struct Lock {
    pub on: bool,
    /// The system is asking right now. Its own window takes the keyboard, which is not the user leaving.
    asking: bool,
    left: Option<Instant>,
    /// Counts leaving and coming back, so an old timer does nothing.
    turn: usize,
    /// What the setting was last time it was looked at.
    rule: Option<Duration>,
    note: &'static str,
}

#[cfg(windows)]
mod hello {
    use super::Seen;
    use windows::Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
    use windows::core::{HSTRING, factory};
    use windows_future::IAsyncOperation;

    pub fn ready() -> bool {
        UserConsentVerifier::CheckAvailabilityAsync().and_then(|a| a.join()).is_ok_and(|a| a == UserConsentVerifierAvailability::Available)
    }

    /// Waits for the user, so it runs on a thread of its own.
    pub fn ask(window: isize) -> Seen {
        if !ready() {
            return Seen::Missing;
        }
        let asked = factory::<UserConsentVerifier, IUserConsentVerifierInterop>().and_then(|f| {
            // SAFETY: Windows checks the window itself and refuses one that is gone.
            let a: IAsyncOperation<UserConsentVerificationResult> = unsafe { f.RequestVerificationForWindowAsync(HWND(window as _), &HSTRING::from("Unlock TeleLink")) }?;
            a.join()
        });
        // An error is not the user, whatever its reason.
        if asked.is_ok_and(|r| r == UserConsentVerificationResult::Verified) { Seen::User } else { Seen::Nobody }
    }
}

/// Touch ID, an Apple Watch or the password of the user on this Mac.
#[cfg(target_os = "macos")]
mod hello {
    use super::Seen;
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_local_authentication::{LAContext, LAPolicy};

    const HOW: LAPolicy = LAPolicy::DeviceOwnerAuthentication;

    pub fn ready() -> bool {
        // SAFETY: a fresh context, used by this thread only.
        unsafe { LAContext::new().canEvaluatePolicy_error(HOW) }.is_ok()
    }

    /// Waits for the user, so it runs on a thread of its own.
    pub fn ask(_: isize) -> Seen {
        if !ready() {
            return Seen::Missing;
        }
        let (tell, said) = std::sync::mpsc::channel();
        let answer = RcBlock::new(move |yes: Bool, _: *mut NSError| {
            let _ = tell.send(yes.as_bool());
        });
        // SAFETY: macOS copies the block, and the context stays alive until the answer is there.
        let context = unsafe { LAContext::new() };
        unsafe { context.evaluatePolicy_localizedReason_reply(HOW, &NSString::from_str("unlock your chats"), &answer) };
        // An error is not the user, whatever its reason.
        if said.recv() == Ok(true) { Seen::User } else { Seen::Nobody }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod hello {
    pub fn ready() -> bool {
        false
    }

    pub fn ask(_: isize) -> super::Seen {
        super::Seen::Missing
    }
}

impl TeleLink {
    /// Nothing, unless the user turned the lock on in the settings.
    fn lock_rule(&self) -> Option<Duration> {
        self.on("app-lock").then(|| Duration::from_secs(self.pref("lock-after").parse().unwrap_or(60)))
    }

    /// A start is like coming back after a long time.
    pub fn lock_at_start(&mut self) {
        self.lock.rule = self.lock_rule();
        self.lock.on = self.lock.rule.is_some();
    }

    /// Covers the chats. What was marked in them could still be copied from behind the lock.
    fn cover(&mut self) {
        self.lock.on = true;
        self.x.picked = None;
    }

    pub fn lock_moved(&mut self, front: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.lock.asking {
            return;
        }
        self.lock.turn += 1;
        let Some(after) = self.lock_rule() else { return };
        if front {
            if self.lock.left.take().is_some_and(|t| t.elapsed() >= after) {
                self.cover();
            }
            if self.lock.on {
                self.unlock(window, cx);
            }
            return;
        }
        self.lock.left = Some(Instant::now());
        if after.is_zero() {
            self.cover();
            return;
        }
        // The window can stay in sight of others while nobody uses it.
        let turn = self.lock.turn;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            let _ = this.update(cx, |this, cx| {
                if this.lock.turn == turn {
                    this.cover();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Puts one chat behind the system's lock, or takes it out again. Both ask who is there.
    pub fn lock_one(&mut self, id: i64, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.who_is_there(window, cx, move |this, cx| {
            if let Some(e) = &this.engine {
                e.lock_chat(id, on);
            }
            this.tell(if on { "Locked. TeleLink asks who you are before it opens this chat" } else { "This chat opens like the others again" }, cx);
        });
    }

    /// Opens a locked chat once the system knows the user.
    pub fn pass(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.who_is_there(window, cx, move |this, cx| {
            this.x.passed = Some(id);
            if let Some(e) = &this.engine {
                e.follow(format!("chat:{id}"));
            }
            cx.notify();
        });
    }

    fn who_is_there(&mut self, window: &mut Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static) {
        if self.lock.asking {
            return;
        }
        // The samples hold nothing worth a lock.
        if self.choices.demo {
            return then(self, cx);
        }
        self.lock.asking = true;
        let handle = crate::alert::number(window);
        let seen = cx.background_executor().spawn(async move { hello::ask(handle) });
        cx.spawn(async move |this, cx| {
            let seen = seen.await;
            let _ = this.update(cx, |this, cx| {
                this.lock.asking = false;
                match seen {
                    Seen::User => then(this, cx),
                    Seen::Missing => this.tell("TeleLink can't check who you are: this computer has no fingerprint, face or PIN set up.", cx),
                    Seen::Nobody => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn lock_chosen(&mut self) {
        self.lock.rule = self.lock_rule();
    }

    /// Turns the lock on once the system knows the user. Otherwise nobody could unlock it again.
    pub fn lock_wanted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lock.asking {
            return;
        }
        self.lock.asking = true;
        let handle = crate::alert::number(window);
        let seen = cx.background_executor().spawn(async move { hello::ask(handle) });
        cx.spawn_in(window, async move |this, cx| {
            let seen = seen.await;
            let _ = this.update(cx, |this, cx| {
                this.lock.asking = false;
                match (seen, &this.engine) {
                    (Seen::User, Some(e)) => e.set_pref("app-lock".into(), "1".into()),
                    (Seen::Missing, _) => {
                        let how = if cfg!(windows) { "Set up a PIN, fingerprint or face in Windows first: Settings, Accounts, Sign-in options." } else if cfg!(target_os = "macos") {
                            "Set a password for this Mac first: System Settings, Users & Groups."
                        } else {
                            "The app lock only works on Windows and macOS so far."
                        };
                        this.tell(how, cx);
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn unlock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lock.asking {
            return;
        }
        self.lock.asking = true;
        let handle = crate::alert::number(window);
        let seen = cx.background_executor().spawn(async move { hello::ask(handle) });
        cx.spawn_in(window, async move |this, cx| {
            let seen = seen.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.lock.asking = false;
                this.lock.left = None;
                this.lock.on = seen != Seen::User;
                this.lock.note = match seen {
                    Seen::Missing => if cfg!(target_os = "macos") {
                        "This Mac has no password, so TeleLink cannot check who you are. Set one in System Settings, or log out here."
                    } else {
                        "Windows Hello is off on this PC, so TeleLink cannot check who you are. Turn it on in Windows' sign-in options, or log out here."
                    },
                    _ => "",
                };
                this.read(window);
                cx.notify();
            });
        })
        .detach();
    }

    /// Whether the chats are covered. Logging in shows nothing private, so that stays open.
    pub fn locked(&self) -> bool {
        self.lock.on && self.engine.as_ref().is_some_and(|e| e.login() == Login::Ready)
    }

    pub fn lock_screen(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(img("brand/icon.png").size(px(96.)))
            .child(div().text_size(self.t(28.)).line_height(self.t(36.)).font_weight(FontWeight::BOLD).child("TeleLink is locked"))
            .when(!self.lock.note.is_empty(), |d| d.child(div().max_w(px(440.)).text_center().text_color(p.muted).child(self.lock.note)))
            .child(self.pill("unlock", "Unlock").w(px(220.)).on_click(cx.listener(|this, _, window, cx| this.unlock(window, cx))))
            .when(!self.lock.note.is_empty(), |d| {
                d.child(self.pill("lock-log-out", "Log out").w(px(220.)).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(e) = &this.engine {
                        e.set_pref("app-lock".into(), "0".into());
                    }
                    this.every_engine().for_each(|e| e.log_out());
                    cx.notify();
                })))
            })
            .into_any_element()
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use core::prelude::v1::test;

    /// Asks the system without showing anything. Both answers are fine, it only must not hang or crash.
    #[test]
    fn the_system_answers() {
        super::hello::ready();
    }
}
