//! Notifications, and what the system needs to know about single windows.

use gpui_kit::Window;

#[cfg(windows)]
const APP: &str = "app.telelink";

/// Shows a notification of the system. Sending one can take a moment, so it gets its own thread.
pub fn show(title: String, text: String, silent: bool) {
    std::thread::spawn(move || {
        let mut n = notify_rust::Notification::new();
        n.summary(&title).body(&text).appname("TeleLink");
        #[cfg(windows)]
        {
            register();
            n.app_id(APP);
        }
        // Notifications then carry TeleLink's name and icon. It fails if the app was never opened as an app.
        #[cfg(target_os = "macos")]
        {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| drop(notify_rust::set_application("app.telelink")));
        }
        if !silent {
            n.sound_name(if cfg!(windows) {
                "IM"
            } else if cfg!(target_os = "macos") {
                "Glass"
            } else {
                "message-new-instant"
            });
        }
        // The user may have switched notifications off for the whole PC.
        let _ = n.show();
    });
}

/// Whether TeleLink runs already. Its window then comes to the front.
#[cfg(windows)]
pub fn already_open() -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // SAFETY: every pointer is to a string that ends with zero and lives through its call.
    // The mutex is never closed on purpose: it marks this copy as running until it ends.
    unsafe {
        CreateMutexW(std::ptr::null(), 0, wide("app.telelink.running").as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let window = FindWindowW(wide("Zed::Window").as_ptr(), wide("TeleLink").as_ptr());
        if !window.is_null() {
            bring(window as isize);
        }
        true
    }
}

/// Puts a window in front of the others, also one that is hidden or small.
#[cfg(windows)]
pub fn bring(window: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow};
    let window = window as windows_sys::Win32::Foundation::HWND;
    // SAFETY: a number that is no window any more does nothing.
    unsafe {
        ShowWindow(window, if IsIconic(window) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(window);
    }
}

/// macOS brings an app that is open to the front by itself. This catches a second copy started another way.
#[cfg(not(windows))]
pub fn already_open() -> bool {
    let folder = crate::store::folder();
    let _ = std::fs::create_dir_all(&folder);
    let Ok(file) = std::fs::File::create(folder.join("running")) else { return false };
    let taken = matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock));
    // Never closed on purpose: the lock marks this copy as running until it ends.
    std::mem::forget(file);
    taken
}

/// Windows shows the name and icon written here above every notification.
#[cfg(windows)]
fn register() {
    use std::sync::Once;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let icon = crate::store::folder().join("icon.png");
        let _ = std::fs::create_dir_all(crate::store::folder());
        let _ = std::fs::write(&icon, include_bytes!("../../assets/brand/icon.png"));
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let key = wide(&format!("Software\\Classes\\AppUserModelId\\{APP}"));
        for (name, value) in [("DisplayName", "TeleLink".to_owned()), ("IconUri", icon.to_string_lossy().into_owned())] {
            let (name, value) = (wide(name), wide(&value));
            // SAFETY: every text ends with a zero and lives longer than the call.
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32) };
        }
    });
}

#[cfg(windows)]
fn handle(window: &Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as _),
        _ => None,
    }
}

/// The window's number, for parts of Windows that show something in front of it.
#[cfg(windows)]
pub fn number(window: &Window) -> isize {
    handle(window).map_or(0, |h| h as isize)
}

#[cfg(not(windows))]
pub fn number(_: &Window) -> isize {
    0
}

/// Keeps other programs from taking pictures of the window.
#[cfg(windows)]
pub fn hide_from_capture(window: &Window, on: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};
    if let Some(h) = handle(window) {
        // SAFETY: the window is alive, it was just borrowed.
        unsafe { SetWindowDisplayAffinity(h, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) };
    }
}

/// Keeps the window above all others, or puts it back among them. It does not take the keyboard.
#[cfg(windows)]
pub fn keep_on_top(window: &Window, on: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos};
    if let Some(h) = handle(window) {
        // SAFETY: as above.
        unsafe { SetWindowPos(h, if on { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }
}

#[cfg(target_os = "macos")]
pub fn handle(window: &Window) -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        // SAFETY: the view belongs to the window that was just borrowed, and this is the main thread.
        RawWindowHandle::AppKit(h) => unsafe { h.ns_view.cast::<objc2_app_kit::NSView>().as_ref() }.window(),
        _ => None,
    }
}

/// Keeps the window out of screenshots. Newer versions of macOS let some programs record it all the same.
#[cfg(target_os = "macos")]
pub fn hide_from_capture(window: &Window, on: bool) {
    use objc2_app_kit::NSWindowSharingType;
    if let Some(w) = handle(window) {
        w.setSharingType(if on { NSWindowSharingType::None } else { NSWindowSharingType::ReadOnly });
    }
}

#[cfg(target_os = "macos")]
pub fn keep_on_top(window: &Window, on: bool) {
    use objc2_app_kit::{NSFloatingWindowLevel, NSNormalWindowLevel};
    if let Some(w) = handle(window) {
        w.setLevel(if on { NSFloatingWindowLevel } else { NSNormalWindowLevel });
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn hide_from_capture(_: &Window, _: bool) {}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn keep_on_top(_: &Window, _: bool) {}
