//! Decides when to stop waiting for a connection and try something else.
//!
//! Pure logic with the clock passed in, so every rule here is tested without a network.

use crate::model::Link;

const REOPEN_AT: u64 = 3_000;
const SWITCH_AT: u64 = 6_000;
const RESTART_AT: u64 = 12_000;
/// A short switch to another app leaves the connection alive, so it is kept.
const STALE_AFTER: u64 = 30_000;
const MAX_WAIT: u64 = 60_000;
const LOG_SIZE: usize = 200;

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
    left_at: Option<u64>,
    /// When the current outage began, for the log and the notice.
    began: Option<u64>,
    /// When the current round of steps began.
    round: u64,
    done_in_round: u32,
    rounds: u32,
    step: u32,
    log: Vec<Reconnect>,
}

impl Default for Supervisor {
    fn default() -> Self {
        Self {
            network: Network::Other,
            link: Link::Connecting,
            foreground: false,
            left_at: None,
            began: None,
            round: 0,
            done_in_round: 0,
            rounds: 0,
            step: 0,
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

    pub fn foreground(&mut self, now: u64) -> Option<Action> {
        if self.foreground {
            return None;
        }
        self.foreground = true;
        let away = self.left_at.take().map_or(0, |t| now.saturating_sub(t));
        if away >= STALE_AFTER {
            // The old connection may look alive and be dead. Do not wait to find out.
            self.link = Link::Connecting;
            self.begin(now);
            return (self.network != Network::None).then_some(Action::Reopen);
        }
        if !self.link.is_up() {
            self.begin(now);
        }
        None
    }

    pub fn background(&mut self, now: u64) {
        self.foreground = false;
        self.left_at = Some(now);
        self.began = None;
    }

    pub fn network(&mut self, now: u64, network: Network) -> Option<Action> {
        self.network = network;
        self.link = if network == Network::None { Link::Offline } else { Link::Connecting };
        if network == Network::None {
            self.began = None;
            return None;
        }
        if self.foreground {
            self.begin(now);
        }
        Some(Action::Reopen)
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
        let at = |t: u64| (t * scale).min(MAX_WAIT);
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
        self.network == Network::None || self.began.is_some_and(|b| now.saturating_sub(b) >= REOPEN_AT)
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
    fn escalates_at_3_6_and_12_seconds() {
        let mut s = open();
        let seen: Vec<_> = (0..=12_000).step_by(250).filter_map(|t| s.tick(t).map(|a| (t, a))).collect();
        assert_eq!(seen, [(3_000, Action::Reopen), (6_000, Action::SwitchIp), (12_000, Action::Restart)]);
    }

    #[test]
    fn stops_when_connected_and_logs_the_time() {
        let mut s = open();
        s.tick(3_000);
        s.link(3_400, Link::Ready);
        assert_eq!(s.tick(20_000), None);
        assert_eq!(s.log(), [Reconnect { took_ms: 3_400, network: Network::Other, step: 1 }]);
    }

    #[test]
    fn network_change_reopens_even_when_the_link_looked_fine() {
        let mut s = open();
        s.link(100, Link::Ready);
        assert_eq!(s.network(5_000, Network::Mobile), Some(Action::Reopen));
        assert_eq!(s.tick(8_000), Some(Action::Reopen));
    }

    #[test]
    fn long_absence_reopens_but_a_quick_switch_does_not() {
        let mut s = open();
        s.link(100, Link::Ready);
        s.background(1_000);
        assert_eq!(s.foreground(11_000), None);
        s.background(12_000);
        assert_eq!(s.foreground(112_000), Some(Action::Reopen));
    }

    #[test]
    fn does_nothing_without_a_network_or_in_the_background() {
        let mut s = open();
        assert_eq!(s.network(1_000, Network::None), None);
        assert_eq!(s.tick(60_000), None);
        assert!(s.slow(60_000));
        let mut s = open();
        s.background(1_000);
        assert_eq!(s.tick(60_000), None);
    }

    #[test]
    fn later_rounds_wait_longer() {
        let mut s = open();
        let restarts: Vec<_> =
            (0..=200_000).step_by(500).filter(|t| s.tick(*t) == Some(Action::Restart)).collect();
        assert_eq!(restarts[..3], [12_000, 36_000, 84_000]);
    }

    #[test]
    fn notice_appears_only_after_three_seconds() {
        let s = open();
        assert!(!s.slow(2_900));
        assert!(s.slow(3_000));
    }
}
