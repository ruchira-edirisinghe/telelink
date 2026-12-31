//! Goes on without its window: closing only takes it off the screen, and messages and calls keep coming.

use gpui_kit::{AnyWindowHandle, App, Window};
use std::cell::Cell;

thread_local! {
    static WINDOW: Cell<Option<AnyWindowHandle>> = const { Cell::new(None) };
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// Remembers the main window, once it is there.
pub fn begin(window: AnyWindowHandle, _: &mut App) {
    WINDOW.set(Some(window));
}

/// Whether TeleLink stays when its window is closed. Its icon is only there while it does.
pub fn keep(on: bool, cx: &mut App) {
    if ON.replace(on) != on {
        system::icon(on, cx);
    }
}

/// Takes the window off the screen.
pub fn hide(window: &mut Window, cx: &mut App) {
    system::hide(window, cx);
}

/// Brings the window back, in front of the others.
pub fn show(cx: &mut App) {
    if let Some(w) = WINDOW.get() {
        let _ = w.update(cx, |_, window, cx| system::show(window, cx));
    }
}

/// How somebody ends TeleLink when closing its window does not.
pub const HOW: &str = if cfg!(windows) {
    "To quit, right-click its icon next to the clock"
} else if cfg!(target_os = "macos") {
    "To quit, press Cmd+Q"
} else {
    "To quit, press Ctrl+Q"
};

#[cfg(windows)]
pub use system::leave;

/// An icon next to the clock. The window is hidden, so it is not in the taskbar either.
#[cfg(windows)]
mod system {
    use futures::StreamExt;
    use futures::channel::mpsc::{UnboundedSender, unbounded};
    use gpui_kit::{App, Window};
    use std::cell::{Cell, RefCell};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    enum Wish {
        Open,
        Quit,
    }

    /// What Windows sends when somebody uses the icon.
    const USED: u32 = WM_APP + 1;
    /// The icon was chosen with the keyboard.
    const KEY: u32 = NIN_SELECT + 1;

    thread_local! {
        static WISHES: RefCell<Option<UnboundedSender<Wish>>> = const { RefCell::new(None) };
        static HELPER: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
        /// The number of the message that says that the taskbar is new, for example after a crash of it.
        static AGAIN: Cell<u32> = const { Cell::new(0) };
        static SHOWN: Cell<bool> = const { Cell::new(false) };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn icon(on: bool, cx: &mut App) {
        SHOWN.set(on);
        if HELPER.get().is_null() {
            if !on {
                return;
            }
            let (tell, mut wishes) = unbounded();
            WISHES.set(Some(tell));
            cx.spawn(async move |cx| {
                while let Some(wish) = wishes.next().await {
                    cx.update(|cx| match wish {
                        Wish::Open => super::show(cx),
                        Wish::Quit => cx.quit(),
                    });
                }
            })
            .detach();
            HELPER.set(helper());
        }
        put(on);
    }

    /// Takes the icon away at the end. Windows would leave it there until the mouse passes over it.
    pub fn leave() {
        if SHOWN.replace(false) {
            put(false);
        }
    }

    /// A window nobody sees. It belongs to the icon and hears what is done with it.
    fn helper() -> HWND {
        let name = wide("TeleLink.Icon");
        // SAFETY: the texts end with a zero and live through the calls, and `heard` has the form Windows asks for.
        unsafe {
            let me = GetModuleHandleW(std::ptr::null());
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(heard);
            class.hInstance = me;
            class.lpszClassName = name.as_ptr();
            RegisterClassW(&class);
            AGAIN.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
            CreateWindowExW(WS_EX_TOOLWINDOW, name.as_ptr(), name.as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), me, std::ptr::null())
        }
    }

    fn put(on: bool) {
        // SAFETY: the structure says its own size, and its text fits with the zero at its end.
        unsafe {
            let mut n: NOTIFYICONDATAW = std::mem::zeroed();
            n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            n.hWnd = HELPER.get();
            n.uID = 1;
            if !on {
                Shell_NotifyIconW(NIM_DELETE, &n);
                return;
            }
            n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            n.uCallbackMessage = USED;
            // The first icon in the program, which build.rs puts there. It is shared, so it is never thrown away.
            let size = GetSystemMetrics(SM_CXSMICON);
            n.hIcon = LoadImageW(GetModuleHandleW(std::ptr::null()), 1 as _, IMAGE_ICON, size, size, LR_SHARED) as _;
            for (to, from) in n.szTip.iter_mut().zip(wide("TeleLink")) {
                *to = from;
            }
            Shell_NotifyIconW(NIM_ADD, &n);
            n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &n);
        }
    }

    fn wish(w: Wish) {
        WISHES.with_borrow(|to| {
            if let Some(to) = to {
                let _ = to.unbounded_send(w);
            }
        });
    }

    unsafe extern "system" fn heard(window: HWND, what: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match what {
            USED => match l as u32 & 0xffff {
                NIN_SELECT | KEY => wish(Wish::Open),
                // Where the mouse is, as two numbers with a sign: screens can be left of the first one.
                WM_CONTEXTMENU => menu(window, i32::from(w as u16 as i16), i32::from((w >> 16) as u16 as i16)),
                _ => {}
            },
            _ if what == AGAIN.get() && what != 0 => {
                if SHOWN.get() {
                    put(true);
                }
            }
            // SAFETY: these are the values Windows gave.
            _ => return unsafe { DefWindowProcW(window, what, w, l) },
        }
        0
    }

    fn menu(window: HWND, x: i32, y: i32) {
        // SAFETY: the menu lives until it is destroyed here, and the texts are copied into it.
        let chosen = unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, 1, wide("Open TeleLink").as_ptr());
            AppendMenuW(menu, MF_STRING, 2, wide("Quit TeleLink").as_ptr());
            SetMenuDefaultItem(menu, 1, 0);
            // Without this the menu stays when somebody clicks next to it.
            SetForegroundWindow(window);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, x, y, 0, window, std::ptr::null());
            DestroyMenu(menu);
            chosen
        };
        match chosen {
            1 => wish(Wish::Open),
            2 => wish(Wish::Quit),
            _ => {}
        }
    }

    // Both a moment later: Windows tells the window about it at once, and the window is borrowed right now.
    pub fn hide(window: &mut Window, cx: &mut App) {
        let h = crate::alert::number(window);
        // SAFETY: a number that is no window any more does nothing.
        cx.spawn(async move |_| unsafe { ShowWindow(h as HWND, SW_HIDE) }).detach();
    }

    pub fn show(window: &mut Window, cx: &mut App) {
        let h = crate::alert::number(window);
        cx.spawn(async move |_| crate::alert::bring(h)).detach();
    }
}

/// To be filled in: the menu bar and the Dock.
#[cfg(target_os = "macos")]
mod system {
    use gpui_kit::{App, Window};

    pub fn icon(_: bool, _: &mut App) {}

    pub fn hide(window: &mut Window, _: &mut App) {
        window.minimize_window();
    }

    pub fn show(window: &mut Window, cx: &mut App) {
        window.activate_window();
        cx.activate(true);
    }
}

/// Not every Linux desktop has a place for icons of programs, but nearly all show the windows that are open.
/// So the window is made small, and is found where the others are.
#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use gpui_kit::{App, Window};
    use std::time::Duration;

    pub fn icon(_: bool, _: &mut App) {}

    pub fn hide(window: &mut Window, cx: &mut App) {
        if !window.is_window_active() {
            return window.minimize_window();
        }
        window.minimize_window();
        // Desktops that lay out windows side by side can't make one small. The button would do nothing there.
        let w = window.window_handle();
        cx.spawn(async move |cx| {
            for _ in 0..15 {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                if !w.update(cx, |_, window, _| window.is_window_active()).unwrap_or(false) {
                    return;
                }
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    }

    pub fn show(window: &mut Window, cx: &mut App) {
        window.activate_window();
        cx.activate(true);
    }
}
