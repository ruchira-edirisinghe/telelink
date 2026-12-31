//! Loads the real TDLib. Run it with the library's path:
//! `TDJSON=path/to/tdjson.dll cargo test -p telelink-core --test real_tdlib -- --ignored`

use telelink_core::supervisor::Network;
use telelink_core::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Quiet;

impl Listener for Quiet {
    fn changed(&self, change: Change) {
        println!("{change:?}");
    }
}

/// One test for all of it: they share the TDLib of this process, and the last one closes every account in it.
/// It has to stay the only test in this file, because it ends the process, and any other would be left out silently.
#[test]
#[ignore = "needs a built TDLib"]
fn tdlib_starts_and_ends() {
    a_choice_of_addresses_ends_with_the_program();
    two_accounts_start_side_by_side();
    println!("TDLib started and ended, everything passed");
    // As the app ends: the usual way out would take TDLib apart while its threads still work, and that can crash.
    #[cfg(unix)]
    _exit(0)
}

#[cfg(unix)]
unsafe extern "C" {
    safe fn _exit(code: std::ffi::c_int) -> !;
}

fn two_accounts_start_side_by_side() {
    let folder = std::env::temp_dir().join(format!("telelink-test-{}", std::process::id()));
    let open = |account| Engine::new(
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
    let engines = [open(0), open(1)];
    // Stay offline: this only checks that the library loads and answers.
    engines.iter().for_each(|e| e.set_network(Network::None));
    let start = Instant::now();
    while engines.iter().any(|e| e.login() != Login::Phone) && start.elapsed() < Duration::from_secs(15) {
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("login step after {:?}", start.elapsed());
    engines.iter().for_each(|e| assert_eq!(e.login(), Login::Phone));
    engines[0].shut_down();
    std::thread::sleep(Duration::from_millis(300));
    engines[1].use_qr();
    assert_eq!(engines[1].login(), Login::Phone, "closing one leaves the other alone");
    engines[1].shut_down();
    std::thread::sleep(Duration::from_millis(500));
    // As the app does when it quits, with an account that is still open.
    let last = open(2);
    last.set_network(Network::None);
    std::thread::sleep(Duration::from_millis(500));
    let start = Instant::now();
    assert!(close_all(Duration::from_secs(5)));
    println!("closed after {:?}", start.elapsed());
    std::fs::remove_dir_all(format!("{}-3", folder.display())).ok();
    std::fs::remove_dir_all(format!("{}-2", folder.display())).ok();
    std::fs::remove_dir_all(folder).ok();
}

/// TDLib remembers this choice. A program that ended in the middle of an outage left it on for ever.
fn a_choice_of_addresses_ends_with_the_program() {
    struct Told(std::sync::mpsc::Sender<String>);
    impl Answer for Told {
        fn done(&self, json: String) {
            let _ = self.0.send(json);
        }
    }
    let folder = std::env::temp_dir().join(format!("telelink-addresses-{}", std::process::id()));
    let config = || Config {
        demo: false,
        api_id: 1,
        api_hash: "not-a-real-hash".into(),
        data_dir: folder.to_string_lossy().into_owned(),
        account: 0,
        key: "bm90LWEtcmVhbC1rZXk=".into(),
        tdlib_path: std::env::var("TDJSON").expect("set TDJSON"),
        device: "Test".into(),
        system: "Test".into(),
        version: "0".into(),
    };
    let ask = |e: &Engine, what: &str| {
        let (to, from) = std::sync::mpsc::channel();
        e.ask(what.into(), Arc::new(Told(to)));
        from.recv_timeout(Duration::from_secs(10)).unwrap()
    };
    let seen: Vec<bool> = (0..2)
        .map(|_| {
            let e = Engine::new(config(), Arc::new(Quiet));
            e.set_network(Network::None);
            let start = Instant::now();
            while e.login() != Login::Phone && start.elapsed() < Duration::from_secs(15) {
                std::thread::sleep(Duration::from_millis(20));
            }
            let left = ask(&e, r#"{"@type":"getOption","name":"prefer_ipv6"}"#).contains("true");
            assert!(ask(&e, r#"{"@type":"setOption","name":"prefer_ipv6","value":{"@type":"optionValueBoolean","value":true}}"#).contains("\"ok\""));
            assert!(ask(&e, r#"{"@type":"getOption","name":"prefer_ipv6"}"#).contains("true"));
            e.shut_down();
            std::thread::sleep(Duration::from_millis(800));
            left
        })
        .collect();
    std::fs::remove_dir_all(folder).ok();
    assert_eq!(seen, [false, false]);
}
