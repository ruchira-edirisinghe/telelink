//! Decides when to stop waiting for a connection and try something else.
//!
//! Pure logic with the clock passed in, so every rule here is tested without a network.

use crate::model::Link;

/// TDLib tries several addresses by itself. Every step here throws those tries away, and with them whatever is
/// being sent, so a slow network needs time before one is taken.
const REOPEN_AT: u64 = 20_000;
const SWITCH_AT: u64 = 40_000;
const RESTART_AT: u64 = 120_000;
const MAX_WAIT: u64 = 600_000;
/// Longer than this without a connection is worth telling.
const SLOW_AFTER: u64 = 3_000;
/// The clock went on for so long while the program stood still: the computer slept.
const SLEPT: u64 = 15_000;
const LOG_SIZE: usize = 200;

/// Whether the connections are dead after the program stood still for `gap`. A phone does that all day long with
/// its screen off, for minutes at a time, but it stays in the network, and the next message wakes it. There,
/// reopening would drop a good connection each time. A dead one is found by TDLib two seconds after coming back.
pub fn slept(gap: u64, phone: bool) -> bool {
    !phone && gap >= SLEPT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Network {
    None,
    Wifi,
    Mobile,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Drop every connection and open new ones.
    Reopen,
    /// Prefer the other IP version, then reopen.
    SwitchIp,
    /// Close the connection engine and start a new one. The login is kept.
    Restart,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Reconnect {
    pub took_ms: u64,
    pub network: Network,
    /// 0: first try, 1: reopened, 2: switched IP version, 3 or more: engine restarted.
    pub step: u32,
}

#[derive(Debug)]
pub struct Supervisor {
    network: Network,
    link: Link,
    foreground: bool,
    /// When the current outage began, for the log and the notice.
    began: Option<u64>,
    /// When the current round of steps began.
    round: u64,
    done_in_round: u32,
    rounds: u32,
    step: u32,
    /// Tests let the time run faster.
    pub(crate) pace: u64,
    log: Vec<Reconnect>,
}

impl Default for Supervisor {
    fn default() -> Self {
        Self {
            network: Network::Other,
            link: Link::Connecting,
            foreground: false,
            began: None,
            round: 0,
            done_in_round: 0,
            rounds: 0,
            step: 0,
            pace: 1,
            log: vec![],
        }
    }
}

impl Supervisor {
    fn begin(&mut self, now: u64) {
        self.began = Some(now);
        self.round = now;
        self.done_in_round = 0;
        self.rounds = 0;
        self.step = 0;
    }

    /// Coming back never touches a connection. TDLib checks by itself whether it still lives.
    pub fn foreground(&mut self, now: u64) {
        if !self.foreground {
            self.foreground = true;
            self.wait(now);
        }
    }

    pub fn background(&mut self) {
        self.foreground = false;
        self.began = None;
    }

    /// After a sleep the connections look alive and are dead. Do not wait to find out.
    pub fn woke(&mut self, now: u64) -> Option<Action> {
        self.wait(now);
        (self.network != Network::None).then_some(Action::Reopen)
    }

    /// `link` stays what TDLib said last: it keeps quiet about a connection that is back in a moment, so
    /// waiting for its word after every change would end in tearing down a good one.
    pub fn network(&mut self, now: u64, network: Network) -> Option<Action> {
        self.network = network;
        self.wait(now);
        (network != Network::None).then_some(Action::Reopen)
    }

    /// Starts counting anew if there is something to wait for.
    fn wait(&mut self, now: u64) {
        self.began = None;
        if self.foreground && self.network != Network::None && !self.link.is_up() {
            self.begin(now);
        }
    }

    pub fn link(&mut self, now: u64, link: Link) {
        self.link = link;
        if link.is_up() {
            if let Some(began) = self.began.take() {
                self.log.push(Reconnect {
                    took_ms: now.saturating_sub(began),
                    network: self.network,
                    step: self.step,
                });
                if self.log.len() > LOG_SIZE {
                    self.log.remove(0);
                }
            }
        } else if self.began.is_none() && self.foreground && self.network != Network::None {
            self.begin(now);
        }
    }

    /// Call a few times a second. Returns the next thing to try, if it is time for one.
    pub fn tick(&mut self, now: u64) -> Option<Action> {
        self.began?;
        let waited = now.saturating_sub(self.round);
        // Each full round waits twice as long as the one before, so a dead network does not drain the battery.
        let scale = 1u64 << self.rounds.min(3);
        let at = |t: u64| (t * scale).min(MAX_WAIT) / self.pace;
        let action = match self.done_in_round {
            0 if waited >= at(REOPEN_AT) => Action::Reopen,
            1 if waited >= at(SWITCH_AT) => Action::SwitchIp,
            2 if waited >= at(RESTART_AT) => Action::Restart,
            _ => return None,
        };
        self.step += 1;
        if action == Action::Restart {
            self.rounds += 1;
            self.round = now;
            self.done_in_round = 0;
        } else {
            self.done_in_round += 1;
        }
        Some(action)
    }

    /// The app stays quiet about connecting until it has taken longer than usual.
    pub fn slow(&self, now: u64) -> bool {
        self.network == Network::None || self.began.is_some_and(|b| now.saturating_sub(b) >= SLOW_AFTER)
    }

    pub fn log(&self) -> &[Reconnect] {
        &self.log
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Supervisor {
        let mut s = Supervisor::default();
        s.foreground(0);
        s
    }

    #[test]
    fn gives_a_slow_network_time() {
        let mut s = open();
        let seen: Vec<_> = (0..=120_000).step_by(250).filter_map(|t| s.tick(t).map(|a| (t, a))).collect();
        assert_eq!(seen, [(20_000, Action::Reopen), (40_000, Action::SwitchIp), (120_000, Action::Restart)]);
    }

    #[test]
    fn stops_when_connected_and_logs_the_time() {
        let mut s = open();
        s.tick(20_000);
        s.link(21_400, Link::Ready);
        assert_eq!(s.tick(200_000), None);
        assert_eq!(s.log(), [Reconnect { took_ms: 21_400, network: Network::Other, step: 1 }]);
    }

    #[test]
    fn a_new_network_reopens_once_and_a_quiet_return_is_no_outage() {
        let mut s = open();
        s.link(100, Link::Ready);
        assert_eq!(s.network(5_000, Network::Mobile), Some(Action::Reopen));
        // TDLib was back so fast that it said nothing.
        assert_eq!(s.tick(500_000), None);
        assert!(!s.slow(500_000));
        assert_eq!(s.network(600_000, Network::None), None);
        assert_eq!(s.network(601_000, Network::Wifi), Some(Action::Reopen));
        assert_eq!(s.tick(900_000), None);
    }

    #[test]
    fn being_away_leaves_the_connection_alone() {
        let mut s = open();
        s.link(100, Link::Ready);
        s.background();
        s.foreground(3_600_000);
        assert_eq!(s.tick(3_900_000), None);
    }

    #[test]
    fn only_a_computer_loses_its_connections_in_its_sleep() {
        assert!(slept(SLEPT, false));
        assert!(!slept(SLEPT - 1, false));
        assert!(!slept(3_600_000, true));
    }

    #[test]
    fn a_sleep_reopens() {
        let mut s = open();
        s.link(100, Link::Ready);
        assert_eq!(s.woke(5_000), Some(Action::Reopen));
        s.network(6_000, Network::None);
        assert_eq!(s.woke(7_000), None);
    }

    #[test]
    fn does_nothing_without_a_network_or_in_the_background() {
        let mut s = open();
        assert_eq!(s.network(1_000, Network::None), None);
        assert_eq!(s.tick(900_000), None);
        assert!(s.slow(900_000));
        let mut s = open();
        s.background();
        assert_eq!(s.tick(900_000), None);
    }

    #[test]
    fn later_rounds_wait_longer() {
        let mut s = open();
        let restarts: Vec<_> = (0..=2_000_000).step_by(500).filter(|t| s.tick(*t) == Some(Action::Restart)).collect();
        assert_eq!(restarts[..3], [120_000, 360_000, 840_000]);
    }

    #[test]
    fn notice_appears_only_after_three_seconds() {
        let s = open();
        assert!(!s.slow(2_900));
        assert!(s.slow(3_000));
    }
}
