//! Closes doors in this process before anything else runs.

/// Libraries come from the program's own folder and from Windows, never from the folder TeleLink was started
/// in, the search path or another computer. Otherwise a file with the right name lying next to a document
/// would run with the user's chats open.
#[cfg(windows)]
pub fn harden() {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, SetDefaultDllDirectories};
    use windows_sys::Win32::System::Threading::{ProcessImageLoadPolicy, SetProcessMitigationPolicy};
    // The bits of PROCESS_MITIGATION_IMAGE_LOAD_POLICY: nothing from other computers, nothing written by a
    // program with fewer rights, and Windows' own folder first.
    let rules: u32 = 0b111;
    // SAFETY: both only change settings of this process, and `rules` lives through the call.
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
        SetProcessMitigationPolicy(ProcessImageLoadPolicy, (&raw const rules).cast(), size_of_val(&rules));
    }
}

/// On macOS the signature does this: it switches on the hardened runtime, which ignores the variables that
/// would load a strange library. See `installer/macos/entitlements.plist`.
#[cfg(not(windows))]
pub fn harden() {}

/// The last thing the program does. TDLib writes its databases down first. Then the process ends at once: the
/// usual way out would take TDLib apart while its threads still work, and macOS reports that as a crash.
pub fn leave() {
    telelink_core::close_all(std::time::Duration::from_millis(1500));
    crate::update::go_on();
    // SAFETY: nothing runs after it.
    #[cfg(unix)]
    unsafe {
        libc::_exit(0)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessMitigationPolicy, ProcessImageLoadPolicy};

    #[test]
    fn windows_accepts_the_rules() {
        super::harden();
        let mut now = 0u32;
        // SAFETY: `now` is as large as the size given.
        let ok = unsafe { GetProcessMitigationPolicy(GetCurrentProcess(), ProcessImageLoadPolicy, (&raw mut now).cast(), size_of_val(&now)) };
        assert!(ok != 0 && now & 0b111 == 0b111, "{now:b}");
    }
}
