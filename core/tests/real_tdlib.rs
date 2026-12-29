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

#[test]
#[ignore = "needs a built TDLib"]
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
