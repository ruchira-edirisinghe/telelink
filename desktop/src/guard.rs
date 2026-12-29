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

#[cfg(all(test, unix))]
mod ending {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use telelink_core::supervisor::Network;
    use telelink_core::{Change, Config, Engine, Listener, Login};

    struct Quiet;

    impl Listener for Quiet {
        fn changed(&self, _: Change) {}
    }

    fn open(folder: &Path, account: u8) -> Arc<Engine> {
        let engine = Engine::new(
            Config {
                demo: false,
                // Not a real ID. TDLib checks it with Telegram only after a phone number is sent.
                api_id: 1,
                api_hash: "not-a-real-hash".into(),
                data_dir: folder.to_string_lossy().into_owned(),
                account,
                key: "bm90LWEtcmVhbC1rZXk=".into(),
                tdlib_path: std::env::var("TDJSON").expect("set TDJSON"),
                device: "Test".into(),
                system: "Test".into(),
                version: "0".into(),
            },
            Arc::new(Quiet),
        );
        engine.set_network(Network::None);
        engine
    }

    /// Longer than TDLib is ever asked to wait for an update, so a thread that is left inside it wakes up.
    extern "C" fn linger() {
        std::thread::sleep(Duration::from_secs(6));
    }

    /// Sample chats never load TDLib, so only this sees how the program ends with a real one. The test runs
    /// itself again, because only a process of its own can end.
    /// `TDJSON=path/to/libtdjson.so cargo test -p telelink-desktop ending -- --ignored`
    #[test]
    #[ignore = "needs a built TDLib"]
    fn the_program_ends_without_a_crash() {
        const AGAIN: &str = "TELELINK_TEST_ENDING";
        if let Some(folder) = std::env::var_os(AGAIN) {
            // Runs only if the program ends the usual way, and then after TDLib was taken apart: what is asked for first comes last.
            // SAFETY: the function takes nothing and lives as long as the program.
            unsafe { libc::atexit(linger) };
            let engines = [open(Path::new(&folder), 0), open(Path::new(&folder), 1)];
            let start = Instant::now();
            while engines.iter().any(|e| e.login() != Login::Phone) {
                assert!(start.elapsed() < Duration::from_secs(15), "TDLib did not start");
                std::thread::sleep(Duration::from_millis(20));
            }
            super::leave();
            unreachable!("the program goes on");
        }
        let folder = std::env::temp_dir().join(format!("telelink-ending-{}", std::process::id()));
        let ended = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "guard::ending::the_program_ends_without_a_crash"])
            .env(AGAIN, &folder)
            .status()
            .unwrap();
        let folders = [folder.clone(), PathBuf::from(format!("{}-2", folder.display()))];
        // SQLite removes the second file when its database is closed properly.
        let found = folders.each_ref().map(|f| (f.join("db.sqlite").exists(), f.join("db.sqlite-wal").exists()));
        for f in &folders {
            let _ = std::fs::remove_dir_all(f);
        }
        assert!(ended.success(), "{ended}");
        assert_eq!(found, [(true, false); 2], "a database was not closed");
    }
}
