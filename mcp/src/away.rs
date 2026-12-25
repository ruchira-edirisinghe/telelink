//! Away replies: a text of the user's own, sent for them while a schedule says they are away.
//!
//! The limits are there for the account's sake. A wave of messages from strangers must never turn into a
//! wave of equal answers, which is what Telegram's spam checks look for.

use crate::config::Ref;
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// Older messages get no reply, apart from the schedule's own wait.
pub const TOO_OLD: i64 = 600_000;
pub const PER_HOUR: usize = 20;
pub const PER_WINDOW: usize = 30;
/// Nobody gets two replies closer together than this, whatever the schedules say.
pub const GAP: i64 = 30 * 60_000;
const KEEP: i64 = 48 * 3_600_000;
pub const TEXT_MAX: usize = 1000;
pub const MOST: usize = 12;

const DAY: &str = "Hi! Thanks for your message. I can't answer right now and will write back as soon as I'm free.";
const NIGHT: &str = "Hi! Thanks for your message. I'm away for the rest of the day and will write back tomorrow 🌙";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub from: String,
    pub until: String,
    /// The days it starts on, 0 for Sunday. A night belongs to the day it starts.
    pub days: Vec<u8>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    /// How long the user has to show up before the reply goes out.
    pub delay_seconds: i64,
    /// 0 answers a chat once per window.
    pub repeat_minutes: i64,
    pub message: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Away".into(),
            enabled: true,
            from: "18:00".into(),
            until: "09:00".into(),
            days: (0..7).collect(),
            start_date: None,
            end_date: None,
            delay_seconds: 0,
            repeat_minutes: 0,
            message: NIGHT.into(),
            rest: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Away {
    pub enabled: bool,
    /// After anything the user sent in a chat, no reply goes there for this long.
    pub quiet_minutes: i64,
    pub schedules: Vec<Schedule>,
    pub skip: Vec<Ref>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Default for Away {
    fn default() -> Self {
        let day = Schedule { id: "day".into(), name: "Daytime".into(), from: "08:00".into(), until: "21:00".into(), delay_seconds: 30, repeat_minutes: 60, message: DAY.into(), ..Default::default() };
        let night = Schedule { id: "night".into(), name: "Night".into(), from: "21:00".into(), until: "08:00".into(), ..Default::default() };
        Self { enabled: false, quiet_minutes: 30, schedules: vec![day, night], skip: vec![], rest: Map::new() }
    }
}

/// Early versions had one window at the top. It becomes a schedule with the same hours.
pub fn upgrade(v: &mut Value) {
    let Some(a) = v.as_object_mut().filter(|a| !a.is_empty()) else { return };
    let old: Vec<Option<Value>> = ["from", "until", "message"].map(|k| a.remove(k)).into();
    if !a.contains_key("schedules") {
        let mut s = json!({"id": "away", "name": "Away"});
        for (k, v) in ["from", "until", "message"].iter().zip(old) {
            if let Some(v) = v {
                s[*k] = v;
            }
        }
        a.insert("schedules".into(), json!([s]));
    }
    for (i, s) in a["schedules"].as_array_mut().into_iter().flatten().enumerate() {
        if s.is_object() && !s["id"].is_string() {
            s["id"] = json!(format!("s{}", i + 1));
        }
    }
}

pub fn time(s: &str) -> Option<NaiveTime> {
    (s.len() == 5).then(|| NaiveTime::parse_from_str(s, "%H:%M").ok())?
}

pub fn date(s: &str) -> Option<NaiveDate> {
    (s.len() == 10).then(|| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())?
}

impl Schedule {
    pub fn check(&self) -> Result<(), String> {
        let n = &self.name;
        let wrong = |why: &str| Err(format!("{n}: {why}"));
        if n.trim().is_empty() || n.chars().count() > 40 {
            return Err("A schedule needs a name of 40 characters at most.".into());
        }
        let (Some(from), Some(until)) = (time(&self.from), time(&self.until)) else { return wrong("write times like 18:00.") };
        if from == until {
            return wrong("it cannot start and end at the same time.");
        }
        if self.days.is_empty() || self.days.iter().any(|d| *d > 6) {
            return wrong("choose at least one day.");
        }
        let dates: Vec<_> = [&self.start_date, &self.end_date].into_iter().flatten().map(|d| date(d)).collect();
        if dates.contains(&None) {
            return wrong("write dates like 2026-12-24.");
        }
        if dates.len() == 2 && dates[0] > dates[1] {
            return wrong("the first date must be before the last.");
        }
        if !(0..=600).contains(&self.delay_seconds) || !(0..=1440).contains(&self.repeat_minutes) {
            return wrong("wait 600 seconds at most, and repeat after 1440 minutes at most.");
        }
        if self.message.trim().is_empty() || self.message.chars().count() > TEXT_MAX {
            return wrong("the message needs 1 to 1000 characters.");
        }
        Ok(())
    }

    fn runs_on(&self, day: NaiveDate) -> bool {
        self.days.contains(&(day.weekday().num_days_from_sunday() as u8))
            && self.start_date.as_deref().and_then(date).is_none_or(|d| day >= d)
            && self.end_date.as_deref().and_then(date).is_none_or(|d| day <= d)
    }

    /// The window around this moment: when it began and when it ends.
    fn window(&self, now: NaiveDateTime) -> Option<(NaiveDateTime, NaiveDateTime)> {
        let (from, until) = (time(&self.from)?, time(&self.until)?);
        [0, 1].into_iter().find_map(|back| {
            let day = now.date().checked_sub_days(Days::new(back))?;
            let end = if from > until { day.succ_opt()? } else { day };
            let (a, b) = (day.and_time(from), end.and_time(until));
            (a <= now && now < b && self.runs_on(day)).then_some((a, b))
        })
    }

    pub fn summary(&self) -> String {
        let days = match self.days.as_slice() {
            d if d.len() == 7 => "every day".into(),
            [1, 2, 3, 4, 5] => "weekdays".into(),
            [0, 6] => "weekends".into(),
            d => d.iter().map(|d| DAYS[*d as usize % 7]).collect::<Vec<_>>().join(", "),
        };
        let dates = match (&self.start_date, &self.end_date) {
            (Some(a), Some(b)) => format!(", {a} to {b}"),
            (Some(a), None) => format!(", from {a}"),
            (None, Some(b)) => format!(", until {b}"),
            _ => String::new(),
        };
        format!("{} to {}, {days}{dates}", self.from, self.until)
    }
}

pub const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

pub struct Window<'a> {
    pub schedule: &'a Schedule,
    /// When it began, in milliseconds.
    pub start: i64,
    pub until: NaiveDateTime,
}

pub fn local(ms: i64) -> NaiveDateTime {
    DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&Local).naive_local()
}

fn millis(t: NaiveDateTime) -> i64 {
    // In the hour that a clock change skips, the end of the skipped time is close enough.
    Local.from_local_datetime(&t).earliest().or_else(|| Local.from_local_datetime(&(t + chrono::Duration::hours(1))).earliest()).map_or(0, |t| t.timestamp_millis())
}

impl Away {
    pub fn check(&self) -> Result<(), String> {
        if !(0..=1440).contains(&self.quiet_minutes) {
            return Err("The quiet time after your own messages is 1440 minutes at most.".into());
        }
        if self.schedules.len() > MOST {
            return Err("There can be 12 schedules at most.".into());
        }
        for (i, s) in self.schedules.iter().enumerate() {
            s.check()?;
            if s.id.is_empty() || s.id.contains('/') || self.schedules[..i].iter().any(|o| o.id == s.id) {
                return Err(format!("{}: its id is missing or used twice.", s.name));
            }
        }
        Ok(())
    }

    /// The schedule that replies now. One with dates goes before a weekly one, then the shorter one wins.
    pub fn now(&self, ms: i64) -> Option<Window<'_>> {
        if !self.enabled {
            return None;
        }
        let now = local(ms);
        let on = self.schedules.iter().filter(|s| s.enabled).filter_map(|s| s.window(now).map(|w| (s, w)));
        let (schedule, (a, b)) = on.min_by_key(|(s, (a, b))| (s.start_date.is_none() && s.end_date.is_none(), *b - *a))?;
        Some(Window { schedule, start: millis(a), until: b })
    }

    pub fn summary(&self, ms: i64) -> String {
        match self.now(ms) {
            _ if !self.enabled => "Off".into(),
            Some(w) => format!("Replying now: {}, until {}", w.schedule.name, w.until.format("%H:%M")),
            None if self.schedules.iter().any(|s| s.enabled) => "On, not replying at this hour".into(),
            None => "On, but no schedule is switched on".into(),
        }
    }
}

/// Who got a reply and when. Kept on disk, so starting again does not begin anew.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    pub replied: BTreeMap<i64, i64>,
    pub sent: Vec<i64>,
}

impl Log {
    /// Whether this chat may get a reply in this window now.
    pub fn may(&self, chat: i64, w: &Window, now: i64) -> bool {
        if let Some(last) = self.replied.get(&chat) {
            let again = w.schedule.repeat_minutes * 60_000;
            if now - last < GAP.max(again) || again == 0 && *last >= w.start {
                return false;
            }
        }
        let since = |t: i64| self.sent.iter().filter(|s| **s >= t).count();
        since(now - 3_600_000) < PER_HOUR && since(w.start) < PER_WINDOW
    }

    pub fn note(&mut self, chat: i64, now: i64) {
        self.replied.retain(|_, t| *t > now - KEEP);
        self.sent.retain(|t| *t > now - KEEP);
        self.replied.insert(chat, now);
        self.sent.push(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> i64 {
        millis(NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap())
    }

    fn on() -> Away {
        Away { enabled: true, ..Default::default() }
    }

    #[test]
    fn day_and_night_hand_over() {
        let a = on();
        let name = |t: &str| a.now(at(t)).map(|w| w.schedule.id.clone()).unwrap_or_default();
        assert_eq!((name("2026-12-25 08:00"), name("2026-12-25 20:59"), name("2026-12-25 21:00"), name("2026-12-26 07:59")), ("day".into(), "day".into(), "night".into(), "night".into()));
        assert_eq!(a.now(at("2026-12-26 03:00")).unwrap().start, at("2026-12-25 21:00"));
        assert!(Away::default().now(at("2026-12-25 12:00")).is_none(), "off until the user wants it");
    }

    #[test]
    fn a_night_belongs_to_the_day_it_starts() {
        // 25 December 2026 is a Friday.
        let mut a = on();
        a.schedules = vec![Schedule { id: "x".into(), days: vec![5], ..Default::default() }];
        assert!(a.now(at("2026-12-25 18:00")).is_some() && a.now(at("2026-12-26 08:59")).is_some());
        assert!(a.now(at("2026-12-25 08:00")).is_none() && a.now(at("2026-12-26 19:00")).is_none());
        a.schedules[0].end_date = Some("2026-12-24".into());
        assert!(a.now(at("2026-12-25 20:00")).is_none());
    }

    #[test]
    fn a_dated_schedule_goes_first() {
        let mut a = on();
        a.schedules.push(Schedule { id: "trip".into(), from: "00:00".into(), until: "23:59".into(), start_date: Some("2026-12-24".into()), end_date: Some("2026-12-26".into()), ..Default::default() });
        assert_eq!(a.now(at("2026-12-25 12:00")).unwrap().schedule.id, "trip");
        assert_eq!(a.now(at("2026-12-27 12:00")).unwrap().schedule.id, "day");
    }

    #[test]
    fn nobody_is_flooded() {
        let a = on();
        let night = at("2026-12-25 23:00");
        let w = a.now(night).unwrap();
        let mut log = Log::default();
        assert!(log.may(1, &w, night));
        log.note(1, night);
        assert!(!log.may(1, &w, night + 5 * 3_600_000), "once per night");
        // Answered just before the night began: not again a minute later.
        log.replied.insert(2, w.start - 60_000);
        assert!(!log.may(2, &w, w.start + 60_000) && log.may(2, &w, w.start + GAP));
        for i in 0..19 {
            log.note(100 + i, night);
        }
        assert!(!log.may(500, &w, night + 60_000), "20 an hour");
        for i in 0..10 {
            log.note(200 + i, night + 3_700_000);
        }
        assert!(!log.may(500, &w, night + 3 * 3_600_000), "30 a night");
        let day = at("2026-12-26 12:00");
        let w = a.now(day).unwrap();
        log.note(3, day);
        assert!(!log.may(3, &w, day + 59 * 60_000) && log.may(3, &w, day + 60 * 60_000), "the daytime one repeats");
    }

    #[test]
    fn old_settings_keep_their_hours() {
        let mut v = json!({"enabled": true, "from": "19:00"});
        upgrade(&mut v);
        let a: Away = serde_json::from_value(v).unwrap();
        assert_eq!((a.schedules.len(), a.schedules[0].from.as_str(), a.schedules[0].until.as_str()), (1, "19:00", "09:00"));
        a.check().unwrap();
    }

    #[test]
    fn mistakes_name_the_schedule() {
        for (from, days, message) in [("6 pm", vec![1], "x"), ("09:00", vec![1], "x"), ("18:00", vec![], "x"), ("18:00", vec![1], " ")] {
            let s = Schedule { name: "Trip".into(), from: from.into(), days, message: message.into(), ..Default::default() };
            assert!(s.check().unwrap_err().starts_with("Trip: "));
        }
        let mut a = on();
        a.schedules[1].id = "day".into();
        assert!(a.check().is_err());
    }
}
