//! The settings pages for assistants, in the same shape as all other settings, so the window draws them the
//! same way. Their ids begin with "ai".

use crate::away::{DAYS, MOST, Schedule, local};
use crate::config::{Config, Entry, FOOTER, List, Policy, Ref, bad_desk, bad_footer, bad_name, bare_name};
use crate::service::{Service, desk_session};
use crate::text::{cut, field, minutes, one_line};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use telelink_core::{Field, Page, Pick, Row, RowKind, Section};

/// What the window has to do after a change.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Nothing,
    /// The feature was switched on or off, or works with another account now.
    Switched,
    Copy(String),
    Import,
    Export(String),
    /// Ask the user about what waits under this number.
    Decide(String),
    /// The page is about something that is gone.
    Back,
}

/// What only the window knows.
pub struct Around<'a> {
    /// The accounts and their names.
    pub accounts: &'a [(u8, String)],
    /// The names of chats in the chat list.
    pub names: &'a dyn Fn(i64) -> Option<String>,
    /// The command that starts the go-between.
    pub program: &'a str,
}

const LISTS: [(List, &str, &str, &str, &str); 4] = [
    (List::Blocked, "blocked", "Never write here", "They can still read these chats", "prohibit"),
    (List::RequireApproval, "ask", "Always ask me first", "Even if another list says otherwise", "question"),
    (List::AutoSend, "send", "Send without asking", "Messages go out at once", "paper-plane-tilt"),
    (List::AutoReply, "reply", "Answer while watching", "Without asking, as long as an assistant watches the chat", "chat-circle"),
];

/// The models for the assistant in the app, the first unless the user chooses another.
const MODELS: [(&str, &str); 3] = [("claude-opus-5-6", "Claude Opus 5.6, writes best"), ("claude-sonnet-5-6", "Claude Sonnet 5.6, costs less"), ("claude-haiku-5-5", "Claude Haiku 5.5, costs least")];

pub(crate) fn model(chosen: &str) -> &'static str {
    MODELS.iter().find(|m| m.0 == chosen).unwrap_or(&MODELS[0]).0
}

fn row(id: impl Into<String>, title: impl Into<String>, detail: impl Into<String>, icon: &str, kind: RowKind) -> Row {
    Row { id: id.into(), title: title.into(), detail: detail.into(), icon: icon.into(), tint: 0, kind }
}

fn link(page: impl Into<String>, title: impl Into<String>, detail: impl Into<String>, icon: &str) -> Row {
    let page = page.into();
    row(page.clone(), title, detail, icon, RowKind::Link { page })
}

fn toggle(id: impl Into<String>, title: &str, detail: impl Into<String>, icon: &str, on: bool) -> Row {
    row(id, title, detail, icon, RowKind::Toggle { on })
}

fn action(id: impl Into<String>, title: impl Into<String>, detail: impl Into<String>, icon: &str, confirm: &str, danger: bool) -> Row {
    row(id, title, detail, icon, RowKind::Action { confirm: confirm.into(), danger })
}

fn form(id: impl Into<String>, title: impl Into<String>, detail: impl Into<String>, icon: &str, fields: &[(&str, String)]) -> Row {
    let fields = fields.iter().map(|(l, v)| Field { label: (*l).into(), value: v.clone(), secret: false }).collect();
    row(id, title, detail, icon, RowKind::Form { fields, submit: "Save".into() })
}

fn section(title: &str, note: impl Into<String>, rows: Vec<Row>) -> Section {
    Section { title: title.into(), note: note.into(), chart: vec![], rows }
}

fn count(n: usize, one: &str, many: &str) -> String {
    match n {
        0 => "None".into(),
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

/// A field has one line, so line breaks are shown as \n.
fn flat(s: &str) -> String {
    s.replace('\n', "\\n")
}

fn unflat(s: &str) -> String {
    s.trim().replace("\\n", "\n")
}

fn words(s: &str) -> Vec<String> {
    let mut all: Vec<String> = s.split(',').map(one_line).map(|w| w.trim().to_owned()).filter(|w| !w.is_empty()).collect();
    all.dedup();
    all
}

fn number<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.trim().replace(',', ".").parse().map_err(|_| format!("\"{}\" is not a number that fits here.", field(s)))
}

/// Every list of chats in the settings, by the name its rows use.
fn chats_mut<'a>(c: &'a mut Config, name: &str) -> Option<&'a mut Vec<Ref>> {
    if let Some(l) = LISTS.iter().find(|l| l.1 == name) {
        return Some(c.rules.get_mut(l.0));
    }
    match name {
        "skip" => Some(&mut c.away.skip),
        "vip" => Some(&mut c.paging.vip),
        _ => c.desks.get_mut(name.strip_prefix("desk:")?).map(|d| &mut d.chats),
    }
}

fn every_list(c: &Config) -> Vec<(String, String, &Vec<Ref>)> {
    let mut all: Vec<_> = LISTS.iter().map(|l| (l.1.to_owned(), l.2.to_owned(), c.rules.get(l.0))).collect();
    all.push(("skip".into(), "No away replies".into(), &c.away.skip));
    all.push(("vip".into(), "Chats with urgent words".into(), &c.paging.vip));
    all.extend(c.desks.iter().map(|(n, d)| (format!("desk:{n}"), format!("Desk {n}"), &d.chats)));
    all
}

fn ids(c: &Config, all: &[Ref]) -> Vec<i64> {
    let mut out: Vec<i64> = all.iter().filter_map(|r| c.id_of(r)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Takes over the picked chats. What has no number yet, such as a username, stays as it is.
fn pick(c: &Config, before: &[Ref], picked: &[i64]) -> Vec<Ref> {
    let mut out: Vec<Ref> = before.iter().filter(|r| c.id_of(r).is_none_or(|id| picked.contains(&id))).cloned().collect();
    let have = ids(c, before);
    out.extend(picked.iter().filter(|id| !have.contains(id)).map(|id| Ref::Id(*id)));
    out
}

/// Lets every list that uses a saved name use something else instead.
fn replace(c: &mut Config, name: &str, with: &Ref) {
    let n = bare_name(name);
    let keys: Vec<String> = every_list(c).into_iter().map(|l| l.0).collect();
    for k in keys {
        for r in chats_mut(c, &k).into_iter().flatten() {
            if matches!(r, Ref::Name(x) if bare_name(x) == n) {
                *r = with.clone();
            }
        }
    }
}

/// Whether another chat already goes by this name.
fn taken(c: &Config, name: &str, but: &str) -> bool {
    let n = bare_name(name);
    c.chats.iter().any(|(k, e)| k != but && (bare_name(k) == n || e.aliases.iter().any(|a| bare_name(a) == n)))
}

fn free_name(c: &Config, title: &str, id: i64) -> String {
    let base = Some(cut(&bare_name(&field(title)), 50)).filter(|t| bad_name(t).is_none()).unwrap_or(format!("chat {}", id.unsigned_abs()));
    (1..).map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") }).find(|n| !taken(c, n, "")).unwrap_or(base.clone())
}

fn day_time(ms: i64) -> String {
    local(ms).format("%H:%M").to_string()
}

impl Service {
    pub fn page(&self, id: &str, a: &Around) -> Page {
        let c = self.live().saved.config.clone();
        let c = &c;
        let list = |id: &str, title: &str, detail: &str, icon: &str, all: &[Ref]| {
            let n = all.len();
            let shown = if n == 0 { detail.to_owned() } else { format!("{}. {detail}", count(n, "chat", "chats")) };
            row(format!("ai-list/{id}"), title, shown, icon, RowKind::Chats { selected: ids(c, all) })
        };
        let known = |id: i64| c.name_of(id).map(field).or_else(|| (a.names)(id)).unwrap_or_else(|| format!("chat {id}"));
        let (title, sections) = match id.split_once('/').unwrap_or((id, "")) {
            ("ai-connect", _) => ("Connect an assistant".to_owned(), self.connect(a, None)),
            ("ai-key-help", _) => ("How to get a key".into(), key_help()),
            ("ai-waiting", _) => {
                let rows: Vec<Row> = self.waiting().into_iter().map(|w| action(format!("ai-decide/{}", w.id), format!("{} to {}", w.title, w.to), cut(&one_line(&w.text), 90), "hourglass", "", false)).collect();
                let note = if rows.is_empty() { "Nothing waits for you. When an assistant wants to write somewhere it may not write freely, it shows up here and in a window." } else { "Whatever you don't answer is dropped after 20 minutes." };
                ("Waiting for your yes".into(), vec![section("", note, rows)])
            }
            ("ai-sent", _) => {
                let rows: Vec<Row> = self.sent_lately().into_iter().map(|(at, to, text, by)| row("", format!("{to}, {}", day_time(at)), format!("{}\n{by}", cut(&one_line(&text), 120)), "paper-plane-tilt", RowKind::Info)).collect();
                ("Sent for you".into(), vec![section("", if rows.is_empty() { "Nothing was sent by an assistant since TeleLink was opened." } else { "What assistants sent since TeleLink was opened. The messages are in their chats." }, rows)])
            }
            ("ai-now", _) => {
                let l = self.live();
                let rows: Vec<Row> = l.sessions.values().map(|s| {
                    let watching = s.watches.iter().map(|w| field(&w.label)).collect::<Vec<_>>().join(", ");
                    let state = if s.link.is_some() { "Connected" } else { "Not connected" };
                    row("", field(&s.label), if watching.is_empty() { state.into() } else { format!("{state}. Watching {watching}") }, "sparkle", RowKind::Info)
                }).collect();
                ("Connected now".into(), vec![section("", if rows.is_empty() { "No assistant is connected." } else { "" }, rows)])
            }
            ("ai-names", _) => {
                let rows = c.chats.iter().map(|(n, e)| link(format!("ai-name/{n}"), field(n), e.name.as_deref().map(field).or_else(|| (a.names)(e.id)).unwrap_or_else(|| e.id.to_string()), "tag")).collect();
                ("Saved names".into(), vec![
                    section("", "Tell an assistant \"write to mum\" and it knows which chat you mean.", vec![
                        row("ai-names", "Choose chats", count(c.chats.len(), "chat has a name", "chats have names"), "plus", RowKind::Chats { selected: c.chats.values().map(|e| e.id).collect() }),
                    ]),
                    section("", "", rows),
                ])
            }
            ("ai-name", n) if c.chats.contains_key(n) => {
                let e = &c.chats[n];
                let used = c.used_in(n);
                (field(n), vec![
                    section("", if used.is_empty() { String::new() } else { format!("Used in: {}.", used.join(", ")) }, vec![
                        row("", "Chat", (a.names)(e.id).unwrap_or_else(|| e.name.as_deref().map_or(e.id.to_string(), field)), "chat-circle", RowKind::Info),
                        form(format!("ai-name/{n}"), "Name", "Other names, a note, a topic", "pencil-simple-bold", &[
                            ("Name", n.into()), ("Other names, with commas between", e.aliases.join(", ")), ("A note for the assistant", e.notes.clone().unwrap_or_default()),
                            ("Topic number, in groups with topics", e.topic_id.map(|t| t.to_string()).unwrap_or_default()),
                        ]),
                    ]),
                    section("", "The chat itself stays, and so do its rules.", vec![action(format!("ai-unname/{n}"), "Remove this name", "", "trash", "Remove this name?", true)]),
                ])
            }
            ("ai-guides", _) => {
                let mut rows: Vec<Row> = c.guides.iter().enumerate().map(|(i, g)| form(format!("ai-guide/{i}"), cut(&one_line(g), 60), "", "article", &[("Leave it empty to remove it", flat(g))])).collect();
                rows.push(form("ai-guide/new", "Add a guide", "", "plus", &[("For example: be polite and short", String::new())]));
                ("Guides".into(), vec![section("", "Every assistant reads these before it starts. They are advice; the rules about who may be written to hold no matter what.", rows)])
            }
            ("ai-away", "") => {
                let mut rows: Vec<Row> = c.away.schedules.iter().map(|s| link(format!("ai-away/{}", s.id), field(&s.name), format!("{}{}", if s.enabled { "" } else { "Off. " }, s.summary()), "moon")).collect();
                if rows.len() < MOST {
                    rows.push(action("ai-away-new", "Add a schedule", "", "plus", "", false));
                }
                ("Away replies".into(), vec![
                    section("", "TeleLink answers people who write to you while you are busy, with a fixed text and only while it is open. It never answers groups, channels, bots or people you wrote with a moment ago, and it sends at most 20 of them an hour.", vec![
                        toggle("ai-away-on", "Away replies", c.away.summary(self.now()), "chat-circle", c.away.enabled),
                        list("skip", "Never answer these", "They get no away reply", "prohibit", &c.away.skip),
                        form("ai-quiet", "Quiet after my own messages", format!("{} minutes", c.away.quiet_minutes), "timer", &[("Minutes", c.away.quiet_minutes.to_string())]),
                    ]),
                    section("Schedules", "", rows),
                ])
            }
            ("ai-away", s) if c.away.schedules.iter().any(|x| x.id == s) => {
                let s = c.away.schedules.iter().find(|x| x.id == s).cloned().unwrap_or_default();
                let at = |what: &str| format!("ai-when/{}/{what}", s.id);
                let long = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
                (field(&s.name), vec![
                    section("", "", vec![
                        toggle(at("on"), "Use this schedule", s.summary(), "moon", s.enabled),
                        form(at("text"), "Message", cut(&one_line(&s.message), 90), "article", &[("Name of the schedule", s.name.clone()), ("Message", flat(&s.message))]),
                        form(at("time"), "Time", format!("{} to {}", s.from, s.until), "clock-bold", &[("From", s.from.clone()), ("Until", s.until.clone())]),
                        form(at("dates"), "Only between two dates", if s.start_date.is_none() && s.end_date.is_none() { "Off" } else { "On" }, "calendar-blank", &[("First day, like 2026-12-24, or empty", s.start_date.clone().unwrap_or_default()), ("Last day, or empty", s.end_date.clone().unwrap_or_default())]),
                        form(at("pace"), "Waiting", format!("{} seconds, then {}", s.delay_seconds, if s.repeat_minutes == 0 { "once per person".into() } else { format!("again after {} minutes", s.repeat_minutes) }), "hourglass", &[("Seconds you have to answer yourself", s.delay_seconds.to_string()), ("Minutes until the same person gets it again, 0 for once", s.repeat_minutes.to_string())]),
                    ]),
                    section("Days it starts on", "", [1, 2, 3, 4, 5, 6, 0].map(|d: u8| toggle(at(DAYS[d as usize]), long[d as usize], "", "", s.days.contains(&d))).into()),
                    section("", "", vec![action(at("gone"), "Remove this schedule", "", "trash", "Remove this schedule?", true)]),
                ])
            }
            ("ai-alarms", _) => {
                let p = &c.paging;
                ("Urgent alarms".into(), vec![
                    section("", "An alarm rings until you say you saw it. Assistants can ring for you too, when they are stuck.", vec![
                        row("ai-page-from", "Who can ring me", format!("{}. They write /page and a reason", count(p.page_from.len(), "person", "people")), "user", RowKind::Chats { selected: p.page_from.clone() }),
                        list("vip", "Chats with urgent words", "They ring when one of the words comes up", "chat-circle", &p.vip),
                        form("ai-keywords", "Urgent words", p.keywords.join(", "), "text-aa", &[("Words, with commas between", p.keywords.join(", "))]),
                    ]),
                    section("", "", vec![form("ai-ringing", "Ringing", format!("{} times, {} minutes apart", p.tries, p.retry_minutes), "bell", &[
                        ("How many times", p.tries.to_string()), ("Minutes between", p.retry_minutes.to_string()), ("Minutes until the same person can ring again", p.per_sender_minutes.to_string()),
                    ])]),
                ])
            }
            ("ai-mods", _) => {
                let m = &c.moderation;
                ("Who can pause them".into(), vec![section("", "In groups, the people you choose can write /bots pause, and your assistants stop writing there until the time is over or somebody writes /bots resume.", vec![
                    toggle("ai-mods-on", "Let others pause my assistants", "", "pause", m.enabled),
                    row("ai-mods-who", "Who", count(m.moderators.len(), "person", "people"), "users", RowKind::Chats { selected: m.moderators.clone() }),
                    form("ai-mods-time", "How long", format!("{} minutes, {} at most", m.default_minutes, m.max_minutes), "timer", &[("Minutes, if they name no time", m.default_minutes.to_string()), ("Minutes at most", m.max_minutes.to_string())]),
                ])])
            }
            ("ai-desks", _) => {
                let mut rows: Vec<Row> = c.desks.iter().map(|(n, d)| link(format!("ai-desk/{n}"), n, count(d.chats.len(), "chat", "chats"), "user-focus")).collect();
                rows.push(form("ai-desk-new", "Add a desk", "", "plus", &[("Name, like support", String::new())]));
                ("Desks".into(), vec![section("", "A desk is a group of chats that belongs to one assistant. No other assistant can write there, and it keeps watching the same chats after a restart.", rows)])
            }
            ("ai-desk", n) if c.desks.contains_key(n) => {
                let mut all = vec![section("", "", vec![list(&format!("desk:{n}"), "Chats of this desk", "Only this desk writes there", "chat-circle", &c.desks[n].chats)])];
                all.extend(self.connect(a, Some(n)));
                all.push(section("", "", vec![action(format!("ai-desk-gone/{n}"), "Remove this desk", "", "trash", "Remove this desk? Its chats follow the other rules again.", true)]));
                (format!("Desk {n}"), all)
            }
            ("ai-folders", _) => {
                let mut rows: Vec<Row> = c.files.protected_dirs.iter().enumerate().map(|(i, d)| form(format!("ai-folder/{i}"), field(d), "", "folder", &[("Leave it empty to remove it", d.clone())])).collect();
                rows.push(form("ai-folder/new", "Add a folder", "", "plus", &[("The full path of the folder", String::new())]));
                ("Protected folders".into(), vec![section("", "Assistants can never send files from these folders. Passwords, keys, browser data and hidden folders are always protected, and every other file needs your yes.", rows)])
            }
            ("ai-loose", _) => {
                let mut rows = vec![];
                for (key, title, all) in every_list(c) {
                    for (i, r) in all.iter().enumerate() {
                        let id = c.id_of(r);
                        if id.is_none_or(|id| (a.names)(id).is_none()) {
                            let name = match r {
                                Ref::Id(id) => known(*id),
                                Ref::Name(n) => field(n),
                            };
                            rows.push(action(format!("ai-loose/{i}/{key}"), name, title.clone(), "x", "Remove this from the list?", true));
                        }
                    }
                }
                ("Entries without a chat".into(), vec![section("", "These entries are in your lists, but no chat in your chat list fits them. They may come from imported settings. The rules still hold for them.", rows)])
            }
            _ => ("AI assistants".into(), self.first_page(c, a, &list)),
        };
        Page { id: id.into(), title, loading: false, intro: String::new(), picture: String::new(), sections }
    }

    fn first_page(&self, c: &Config, a: &Around, list: &dyn Fn(&str, &str, &str, &str, &[Ref]) -> Row) -> Vec<Section> {
        let (on, account, while_locked, hidden, pauses, connected) = {
            let l = self.live();
            (l.saved.on, l.saved.account, l.saved.while_locked, l.saved.hidden.clone(), l.saved.pauses.clone(), l.sessions.values().filter(|s| s.link.is_some()).count())
        };
        let phone = self.setup.phone;
        let mut first = vec![if phone {
            toggle("ai-on", "Assistant on this phone", if on { "On. Your computer can stay off" } else { "Off" }, "sparkle", on)
        } else {
            toggle("ai-on", "Let AI assistants use my Telegram", if on { "On while TeleLink is open" } else { "Off" }, "sparkle", on)
        }];
        if a.accounts.len() > 1 {
            let options = a.accounts.iter().map(|(n, name)| Pick { value: n.to_string(), label: name.clone() }).collect();
            let name = a.accounts.iter().find(|x| x.0 == account).map_or("Choose one".into(), |x| x.1.clone());
            first.push(row("ai-account", "Account", name, "user-circle", RowKind::Choice { options, selected: account.to_string() }));
        }
        let mut out = vec![section("", if phone { "Claude can then answer for you in TeleLink itself, within the rules below. The chats it answers in are sent to Anthropic, the company behind it, and only when you ask for an answer or let it keep answering. Secret chats and login codes are never shown to it." } else { concat!("An assistant on this ", pc!(), " that speaks MCP can then read your chats, look for messages and write for you, within the rules below. What it reads goes to the company that runs it. Secret chats and login codes are never shown to it.") }, first)];
        if on && phone {
            let (key, chosen, server, server_key, rests) = {
                let l = self.live();
                (l.saved.key.clone(), model(&l.saved.model), l.saved.server.clone(), l.saved.server_key.clone(), l.saved.server_rests)
            };
            let field = Field { label: "sk-ant-… or empty to remove it".into(), value: String::new(), secret: true };
            out.push(section("Your key", "The assistant here is Claude, so it takes an API key for Claude, made at platform.claude.com. It begins with sk-ant-. Every answer costs a little there, and a Claude subscription does not cover it. The key stays on this phone, encrypted.", vec![
                row("ai-key", "Claude API key", match (key.is_empty(), server.is_empty()) {
                    (true, true) => "Not set. The assistant needs it, or a server of your own".into(),
                    (true, false) => "Not set, and not needed: your own server answers".into(),
                    (false, _) => format!("Saved, ends in {}", end(&key)),
                }, "key", RowKind::Form { fields: vec![field], submit: "Save".into() }),
                link("ai-key-help", "How to get a key", "Step by step, with links", "question"),
            ]));
            out.push(section("Your own server", own_server("it can answer instead of the key."), vec![server_row(&server, &server_key)]));
            let mut who = vec![];
            if !key.is_empty() && !server.is_empty() {
                who.push(who_answers(rests, "Claude, with your API key"));
            }
            who.push(model_row(chosen));
            out.push(section("", "", who));
        }
        if on {
            let mut now = vec![];
            if !phone {
                now.push(link("ai-connect", "Connect an assistant", "The command to add TeleLink to it", "link"));
                now.push(link("ai-now", "Connected now", count(connected, "assistant", "assistants"), "devices"));
            }
            now.extend([
                link("ai-waiting", "Waiting for your yes", count(self.waiting().len(), "message", "messages"), "hourglass"),
                link("ai-sent", "Sent for you", count(self.sent_lately().len(), "message", "messages"), "paper-plane-tilt"),
            ]);
            let left = |until: i64| minutes(until - self.now());
            now.extend(pauses.iter().map(|p| {
                let to = p.chat.map_or("all".into(), |c| c.to_string());
                action(format!("ai-lift/{to}"), format!("Paused: {}", field(&p.label)), format!("By {}, {} left. Click to end it", field(&p.by), left(p.until)), "pause", "Let your assistants write there again?", false)
            }));
            out.push(section("", "", now));
        }
        if on && !phone {
            let helper = self.has_helper();
            let (server, server_key, rests, other, chosen) = {
                let l = self.live();
                (l.saved.server.clone(), l.saved.server_key.clone(), l.saved.server_rests, self.has_other(&l.saved), model(&l.saved.model))
            };
            let served = !server.is_empty() && !(rests && other);
            let (note, start) = (concat!("Write /tgmcp in any chat and what you want, for example \"/tgmcp say I'll be ten minutes late\". It is not sent to the chat: an assistant reads the chat and sends one answer for you. From your phone it reaches this ", pc!(), " through your Saved Messages, while TeleLink is open here."), !self.live().saved.no_helper);
            out.push(section("The /tgmcp button", note, vec![if helper {
                toggle("ai-helper", "Start Claude Code for it", if served { "Not needed while your own server answers" } else { "When no connected assistant listens" }, "robot", start)
            } else {
                link("ai-connect", "Connect an assistant for it", if served { "Not needed while your own server answers" } else { "It has to be connected and take chats you hand over" }, "robot")
            }]));
            let mut own = vec![server_row(&server, &server_key)];
            if !server.is_empty() {
                if other {
                    own.push(who_answers(rests, concat!("Claude Code on this ", pc!())));
                }
                own.push(model_row(chosen));
            }
            out.push(section("Your own server", own_server("it can answer /tgmcp and /reply here without another program, unless a connected assistant takes the chat."), own));
        }
        let mut who: Vec<Row> = LISTS.iter().rev().map(|l| list(l.1, l.2, l.3, l.4, c.rules.get(l.0))).collect();
        let block = c.default_policy == Policy::Block;
        who.push(row("ai-policy", "All other chats", if block { "Never write there" } else { "Ask me first" }, "chat-circle", RowKind::Choice {
            options: vec![Pick { value: "approve".into(), label: "Ask me first".into() }, Pick { value: "block".into(), label: "Never write there".into() }],
            selected: if block { "block" } else { "approve" }.into(),
        }));
        let more = if phone { "To let it keep answering in a chat for a while, use the robot button there." } else { "Files always need your yes. You can also type /reply in a chat to hand it over for a while." };
        out.push(section("Who they may write to", format!("If a chat is on several lists, the most careful one counts. {more}"), who));
        let mut see = vec![
            row("ai-hidden", "Hide chats from them", format!("{}. They can't read or find these", count(hidden.len(), "chat", "chats")), "lock", RowKind::Chats { selected: hidden }),
            toggle("ai-locked", "Work while TeleLink is locked", "Without this, they wait until you unlock it", "lock-open", while_locked),
        ];
        let loose = every_list(c).iter().flat_map(|l| l.2.iter()).filter(|r| c.id_of(r).is_none_or(|id| (a.names)(id).is_none())).count();
        if loose > 0 {
            see.push(link("ai-loose", "Entries without a chat", count(loose, "entry", "entries"), "question"));
        }
        out.push(section("What they can see", "", see));
        let footer = if c.footer.trim().is_empty() { "Off".into() } else { cut(&one_line(&c.footer), 60) };
        let mut how = vec![
            link("ai-names", "Saved names", count(c.chats.len(), "chat", "chats"), "tag"),
            link("ai-guides", "Guides", count(c.guides.len(), "guide", "guides"), "article"),
            toggle("ai-footer-on", "A line under every message", "So people know an assistant wrote it", "note-pencil", !c.footer.trim().is_empty()),
            form("ai-footer", "Text of that line", footer, "text-aa", &[("Text", flat(if c.footer.trim().is_empty() { c.saved_footer.as_deref().unwrap_or(FOOTER) } else { &c.footer }.trim()))]),
        ];
        if !phone {
            how.extend([
            toggle("ai-create", "Create groups and channels", "Each one still needs your yes", "users-three", c.chat_creation.enabled),
            link("ai-folders", "Protected folders", count(c.files.protected_dirs.len(), "folder", "folders"), "folder"),
            link("ai-desks", "Desks", "Chats that belong to one assistant", "user-focus"),
            ]);
        }
        out.push(section("How they work", "", how));
        let away = link("ai-away", "Away replies", c.away.summary(self.now()), "moon");
        let over = action("ai-reset", "Start over", "", "arrow-counter-clockwise", "Forget all rules, names and guides for assistants?", true);
        if phone {
            out.push(section("While you are busy", "Switch away replies on here or on your computer, not on both, or people get two.", vec![away]));
            out.push(section("", "These settings belong to this phone. Your computer has its own.", vec![over]));
            return out;
        }
        out.push(section("While you are busy", "", vec![
            away,
            link("ai-alarms", "Urgent alarms", "Who can ring you, and when", "bell"),
            link("ai-mods", "Who can pause them", if c.moderation.enabled { "On" } else { "Off" }, "pause"),
        ]));
        out.push(section("", "These settings have the same form as those of the free program telegram-mcp, so you can take them from one to the other.", vec![
            action("ai-import", "Bring over settings", "From telegram-mcp, or from a file", "download-simple", "Replace these settings with the ones from telegram-mcp? Away replies stay off until you switch them on here, so nobody gets two.", false),
            action("ai-export", "Save settings to a file", "It holds the names of your chats, but no messages", "file", "", false),
            over,
        ]));
        out
    }

    fn connect(&self, a: &Around, desk: Option<&str>) -> Vec<Section> {
        let tail = desk.map(|d| format!("/{d}")).unwrap_or_default();
        vec![section(if desk.is_some() { "Connect" } else { "" }, concat!("Add TeleLink to your assistant as an MCP server that runs on this ", pc!(), " (the kind is called stdio). TeleLink has to be open. Nothing listens on the internet, and other people on your network can't reach it. TeleLink needs no key for this: Claude, ChatGPT, Gemini or any other assistant with MCP uses the account you have in its own app."), vec![
            action(format!("ai-copy-command{tail}"), "Copy the command", format!("\"{}\" {}", a.program, args(desk).join(" ")), "copy", "", false),
            action(format!("ai-copy-json{tail}"), "Copy the settings", "For assistants with a settings file (JSON)", "code", "", false),
        ])]
    }

    /// The user changed a row. An error says in plain words what is wrong with it.
    pub fn change(&self, id: &str, values: &[String], a: &Around) -> Result<Act, String> {
        let v = |i: usize| values.get(i).map(|s| s.trim()).unwrap_or_default();
        let on = v(0) == "1";
        let picked = || values.iter().filter_map(|v| v.parse::<i64>().ok()).collect::<Vec<_>>();
        let people = || picked().into_iter().filter(|id| *id > 0).collect::<Vec<_>>();
        let (what, rest) = id.split_once('/').unwrap_or((id, ""));
        let mut act = Act::Nothing;
        match what {
            "ai-copy-command" => return Ok(Act::Copy(format!("\"{}\" {}", a.program, args(some(rest)).join(" ")))),
            "ai-copy-json" => {
                let name = some(rest).map_or("telelink".into(), |d| format!("telelink-{d}"));
                let one = json!({"command": a.program, "args": args(some(rest))});
                return Ok(Act::Copy(serde_json::to_string_pretty(&json!({"mcpServers": {name: one}})).unwrap_or_default()));
            }
            "ai-decide" => return Ok(Act::Decide(rest.into())),
            "ai-import" => return Ok(Act::Import),
            "ai-export" => return Ok(Act::Export(self.live().saved.config.write())),
            "ai-lift" => {
                self.lift(rest.parse().ok(), "you");
                return Ok(Act::Nothing);
            }
            _ => {}
        }
        let mut l = self.live();
        let mut s = l.saved.clone();
        let c = &mut s.config;
        match what {
            "ai-on" => (s.on, act) = (on, Act::Switched),
            "ai-account" => (s.account, act) = (number(v(0))?, Act::Switched),
            "ai-hidden" => s.hidden = picked(),
            "ai-locked" => s.while_locked = on,
            "ai-key" => {
                let key = v(0);
                good_key(key)?;
                s.key = key.into();
            }
            "ai-server" => {
                if v(0).is_empty() {
                    (s.server, s.server_key, s.server_rests) = Default::default();
                } else {
                    let (to, key) = (crate::own::address(v(0))?, v(1));
                    if key.is_empty() && to != s.server {
                        return Err("Enter the key for this server too.".into());
                    }
                    good_server_key(key)?;
                    if !key.is_empty() {
                        s.server_key = key.into();
                    }
                    // Whoever enters a new one wants to use it.
                    s.server_rests &= to == s.server;
                    s.server = to;
                }
            }
            "ai-answers" => s.server_rests = v(0) == "other",
            "ai-model" => s.model = model(v(0)).into(),
            "ai-helper" => s.no_helper = !on,
            "ai-policy" => c.default_policy = if v(0) == "block" { Policy::Block } else { Policy::Approve },
            "ai-list" => {
                let before = chats_mut(c, rest).ok_or("This list is gone.")?.clone();
                let now = pick(c, &before, &picked());
                *chats_mut(c, rest).ok_or("This list is gone.")? = now;
            }
            "ai-loose" => {
                let (i, key) = rest.split_once('/').unwrap_or_default();
                let i: usize = number(i)?;
                let all = chats_mut(c, key).ok_or("This list is gone.")?;
                if i < all.len() {
                    all.remove(i);
                }
            }
            "ai-names" => {
                let picked = picked();
                for (name, id) in c.chats.iter().map(|(n, e)| (n.clone(), e.id)).collect::<Vec<_>>() {
                    if !picked.contains(&id) {
                        c.chats.remove(&name);
                        replace(c, &name, &Ref::Id(id));
                    }
                }
                for id in picked {
                    if c.name_of(id).is_none() {
                        let title = (a.names)(id).unwrap_or_default();
                        c.chats.insert(free_name(c, &title, id), Entry { id, name: Some(title).filter(|t| !t.is_empty()), ..Default::default() });
                    }
                }
            }
            "ai-name" => {
                let name = one_line(v(0));
                let name = name.trim();
                let aliases = words(v(1));
                for n in std::iter::once(name).chain(aliases.iter().map(String::as_str)) {
                    if let Some(why) = bad_name(n) {
                        return Err(why.into());
                    }
                    if taken(c, n, rest) {
                        return Err(format!("Another chat is already called \"{}\".", field(n)));
                    }
                }
                let topic = if v(3).is_empty() { None } else { Some(number(v(3))?) };
                let mut e = c.chats.remove(rest).ok_or("This name is gone.")?;
                (e.aliases, e.notes, e.topic_id) = (aliases, Some(one_line(v(2))).filter(|n| !n.is_empty()), topic);
                c.chats.insert(name.into(), e);
                if name != rest {
                    replace(c, rest, &Ref::Name(name.into()));
                    act = Act::Back;
                }
            }
            "ai-unname" => {
                if let Some(e) = c.chats.remove(rest) {
                    replace(c, rest, &Ref::Id(e.id));
                }
                act = Act::Back;
            }
            "ai-guide" => edit(&mut c.guides, rest, cut(&unflat(v(0)), 1000)),
            "ai-folder" => edit(&mut c.files.protected_dirs, rest, v(0).trim_matches('"').into()),
            "ai-footer-on" => {
                if on {
                    c.footer = c.saved_footer.clone().filter(|f| !f.trim().is_empty()).unwrap_or(FOOTER.into());
                } else {
                    c.saved_footer = Some(std::mem::take(&mut c.footer));
                }
            }
            "ai-footer" => {
                let was_on = !c.footer.trim().is_empty();
                let old = if was_on { c.footer.clone() } else { c.saved_footer.clone().unwrap_or(FOOTER.into()) };
                let text = unflat(v(0));
                if text.is_empty() {
                    (c.saved_footer, c.footer) = (Some(old), String::new());
                } else {
                    // The empty lines before it stay as they were.
                    let new = format!("{}{text}", &old[..old.len() - old.trim_start().len()]);
                    if let Some(why) = bad_footer(&new) {
                        return Err(why.into());
                    }
                    if was_on { c.footer = new } else { c.saved_footer = Some(new) }
                }
            }
            "ai-create" => c.chat_creation.enabled = on,
            "ai-away-on" => c.away.enabled = on,
            "ai-quiet" => c.away.quiet_minutes = number(v(0))?,
            "ai-away-new" => {
                let id = (1..).map(|n| format!("s{n}")).find(|i| c.away.schedules.iter().all(|s| s.id != *i)).unwrap_or_default();
                c.away.schedules.push(Schedule { id, name: "New schedule".into(), enabled: false, ..Default::default() });
            }
            "ai-when" => {
                let (id, field) = rest.rsplit_once('/').unwrap_or_default();
                let at = c.away.schedules.iter().position(|s| s.id == id).ok_or("This schedule is gone.")?;
                let w = &mut c.away.schedules[at];
                let day = |s: &str| Some(s.to_owned()).filter(|s| !s.is_empty());
                match field {
                    "on" => w.enabled = on,
                    "text" => (w.name, w.message) = (cut(&one_line(v(0)), 60), unflat(v(1))),
                    "time" => (w.from, w.until) = (v(0).into(), v(1).into()),
                    "dates" => (w.start_date, w.end_date) = (day(v(0)), day(v(1))),
                    "pace" => (w.delay_seconds, w.repeat_minutes) = (number(v(0))?, number(v(1))?),
                    "gone" => {
                        c.away.schedules.remove(at);
                        act = Act::Back;
                    }
                    d => {
                        let d = DAYS.iter().position(|x| *x == d).ok_or("There is no such day.")? as u8;
                        w.days.retain(|x| *x != d);
                        if on {
                            w.days.push(d);
                            w.days.sort_unstable();
                        }
                    }
                }
            }
            "ai-page-from" => c.paging.page_from = people(),
            "ai-keywords" => c.paging.keywords = words(v(0)),
            "ai-ringing" => (c.paging.tries, c.paging.retry_minutes, c.paging.per_sender_minutes) = (number(v(0))?, number(v(1))?, number(v(2))?),
            "ai-mods-on" => c.moderation.enabled = on,
            "ai-mods-who" => c.moderation.moderators = people(),
            "ai-mods-time" => (c.moderation.default_minutes, c.moderation.max_minutes) = (number(v(0))?, number(v(1))?),
            "ai-desk-new" => {
                let n = v(0).to_lowercase();
                if bad_desk(&n) {
                    return Err("Use a short name of letters, digits, - and _.".into());
                }
                c.desks.entry(n).or_default();
            }
            "ai-desk-gone" => {
                c.desks.remove(rest);
                l.sessions.remove(&desk_session(rest));
                act = Act::Back;
            }
            "ai-reset" => (s.config, s.hidden) = (Config::default(), vec![]),
            _ => return Ok(Act::Nothing),
        }
        s.config.check()?;
        l.saved = s;
        self.keep(&mut l);
        drop(l);
        Ok(act)
    }

    /// Takes over telegram-mcp's settings and says what became of them.
    pub fn import(&self, text: &str) -> Result<String, String> {
        let mut c = Config::read(text)?;
        let away = std::mem::replace(&mut c.away.enabled, false);
        let rules: usize = LISTS.iter().map(|l| c.rules.get(l.0).len()).sum();
        let mut out = format!("Brought over {} and {}.", count(c.chats.len(), "saved name", "saved names").to_lowercase(), count(rules, "rule", "rules").to_lowercase());
        if away {
            out += " Away replies are off here. Switch them off in telegram-mcp before you switch them on here, or people get two.";
        }
        let mut l = self.live();
        l.saved.config = c;
        self.keep(&mut l);
        Ok(out)
    }
}

/// What the assistants know, for another device: how they are connected, and their rules. No chats and no history.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Carry {
    key: String,
    model: String,
    server: String,
    server_key: String,
    server_rests: bool,
    no_helper: bool,
    hidden: Vec<i64>,
    config: Value,
}

impl Service {
    /// It holds keys, so it only leaves this device locked.
    pub fn pack(&self) -> String {
        let s = self.live().saved.clone();
        let config = serde_json::to_value(&s.config).unwrap_or_default();
        serde_json::to_string(&Carry { key: s.key, model: s.model, server: s.server, server_key: s.server_key, server_rests: s.server_rests, no_helper: s.no_helper, hidden: s.hidden, config }).unwrap_or_default()
    }

    /// Takes that over, and says what became of it. The assistants are off then: whoever turns them on should have
    /// seen where the chats go. Nothing that protects this device or its chats gets looser by it.
    pub fn unpack(&self, text: &str) -> Result<String, String> {
        let mut from: Carry = serde_json::from_str(text).map_err(|_| "The AI assistants in the file could not be read.")?;
        // A folder of Windows is none on a Mac or on Linux, and the other way round.
        let mut foreign = 0;
        if let Some(dirs) = from.config.pointer_mut("/files/protectedDirs").and_then(Value::as_array_mut) {
            let all = dirs.len();
            dirs.retain(|d| d.as_str().is_none_or(crate::files::is_folder_name));
            foreign = all - dirs.len();
        }
        let mut config = Config::read(&from.config.to_string())?;
        good_key(&from.key)?;
        good_server_key(&from.server_key)?;
        let server = if from.server.is_empty() { String::new() } else { crate::own::address(&from.server)? };
        let away = std::mem::replace(&mut config.away.enabled, false);
        let mut l = self.live();
        let s = &mut l.saved;
        // What is guarded here stays guarded.
        for d in &s.config.files.protected_dirs {
            if !config.files.protected_dirs.contains(d) {
                config.files.protected_dirs.push(d.clone());
            }
        }
        for list in [List::Blocked, List::RequireApproval] {
            for r in s.config.rules.get(list) {
                // A name may lead to somebody else in the file, the number does not.
                let r = s.config.id_of(r).map_or_else(|| r.clone(), Ref::Id);
                if !config.rules.get(list).iter().any(|n| *n == r || config.id_of(n).is_some_and(|id| Ref::Id(id) == r)) {
                    config.rules.get_mut(list).push(r);
                }
            }
        }
        if s.config.default_policy == Policy::Block {
            config.default_policy = Policy::Block;
        }
        for id in from.hidden {
            if !s.hidden.contains(&id) {
                s.hidden.push(id);
            }
        }
        // Only the assistant in the phone app has a use for the key.
        let left = !from.key.is_empty() && !self.setup.phone;
        let new_key = self.setup.phone && !from.key.is_empty() && s.key != from.key;
        if new_key {
            s.key = from.key;
        }
        if !server.is_empty() && !from.server_key.is_empty() {
            (s.server, s.server_key, s.server_rests) = (server, from.server_key, from.server_rests);
        }
        (s.model, s.no_helper, s.config, s.on) = (model(&from.model).into(), from.no_helper, config, false);
        let to = s.server.clone();
        self.keep(&mut l);
        let mut said = "The AI assistants are taken over, with the names and rules from the file instead of those here. They are off until you turn them on in Settings, AI assistants.".to_owned();
        if !to.is_empty() {
            said += &format!(" What they read then goes to {to}, so turn them on only if you know that server.");
        }
        if new_key {
            said += " The Claude key is the one from the file now.";
        }
        if away {
            said += " Away replies are off too, or people would get two.";
        }
        if left {
            said += concat!(" The Claude key is only for the phone, so it is not on this ", pc!(), ".");
        }
        if foreign > 0 {
            said += concat!(" Protected folders that can't be on this ", pc!(), " are left out.");
        }
        Ok(said)
    }
}

/// An API key for Claude, or none.
fn good_key(key: &str) -> Result<(), String> {
    if !key.is_empty() && (key.len() < 20 || !key.starts_with("sk-ant-") || key.starts_with("sk-ant-admin") || !key.chars().all(|c| c.is_ascii_graphic())) {
        return Err(match key {
            k if k.starts_with("sk-ant-admin") => "This is an admin key, which can't write answers. Make one under API keys instead.",
            k if k.starts_with("sk-ant-") => "This key is not complete. Copy it again.",
            k if k.starts_with("sk-") || k.starts_with("AIza") => "This is a key for another AI. The assistant here is Claude, whose keys begin with sk-ant-.",
            _ => "This does not look like a key for Claude. It begins with sk-ant-.",
        }.into());
    }
    Ok(())
}

/// A key for the user's own server, or none.
fn good_server_key(key: &str) -> Result<(), String> {
    if key.starts_with("sk-ant-") {
        return Err("This is a key from Anthropic. Only put it in at \"Claude API key\", and never give it to another server.".into());
    }
    if !key.is_empty() && (key.len() < 8 || !key.chars().all(|c| c.is_ascii_graphic())) {
        return Err("This key is not complete. Copy it again.".into());
    }
    Ok(())
}

/// What the user has to know about it. Anthropic's side: code.claude.com/docs/en/legal-and-compliance.
fn own_server(what: &str) -> String {
    format!(concat!("If you run a TeamClaude server, {} The chat then goes to that server. This is only for a server of your own and for your own requests. Anthropic asks apps that are built on Claude to use API keys, so a Claude subscription behind the server is at your own risk. Give this ", pc!(), " a key that can only ask, never an admin key. It stays here, encrypted."), what)
}

fn who_answers(rests: bool, other: &str) -> Row {
    let own = "Your own server";
    row("ai-answers", "Who answers", if rests { other } else { own }, "user-focus", RowKind::Choice {
        options: vec![Pick { value: "server".into(), label: own.into() }, Pick { value: "other".into(), label: other.into() }],
        selected: if rests { "other" } else { "server" }.into(),
    })
}

fn model_row(chosen: &str) -> Row {
    row("ai-model", "Model", MODELS.iter().find(|m| m.0 == chosen).map_or("", |m| m.1), "robot", RowKind::Choice { options: MODELS.iter().map(|m| Pick { value: m.0.into(), label: m.1.into() }).collect(), selected: chosen.into() })
}

fn server_row(server: &str, key: &str) -> Row {
    let detail = if server.is_empty() { "Your own server, if you have one".into() } else { format!("{}, key ends in {}", server.trim_start_matches("https://"), end(key)) };
    row("ai-server", "TeamClaude server", detail, "globe", RowKind::Form {
        fields: vec![
            Field { label: "https://… or empty to remove it".into(), value: server.into(), secret: false },
            Field { label: if server.is_empty() { "Key for this server" } else { "Key, or empty to keep it" }.into(), value: String::new(), secret: true },
        ],
        submit: "Save".into(),
    })
}

/// The end of a key, enough to tell it from another one.
fn end(key: &str) -> String {
    key.chars().skip(key.chars().count().saturating_sub(4)).collect()
}

fn some(s: &str) -> Option<&str> {
    Some(s).filter(|s| !s.is_empty())
}

fn args(desk: Option<&str>) -> Vec<&str> {
    let mut all = vec!["mcp"];
    if let Some(d) = desk {
        all.extend(["--desk", d]);
    }
    all
}

/// Changes, adds or, when nothing is left of it, removes one entry.
fn edit(all: &mut Vec<String>, at: &str, new: String) {
    match (at.parse::<usize>().ok().filter(|i| *i < all.len()), new.is_empty()) {
        (Some(i), true) => drop(all.remove(i)),
        (Some(i), false) => all[i] = new,
        (None, false) if at == "new" => all.push(new),
        _ => {}
    }
}

/// Where the key for the assistant on the phone comes from. The names are those on the pages of the Claude Console.
fn key_help() -> Vec<Section> {
    let step = |title: &str, detail: &str, icon: &str| row("", title, detail, icon, RowKind::Info);
    let site = |to: &str, title: &str, detail: &str| link(format!("open:https://platform.claude.com{to}"), title, detail, "arrow-square-out");
    vec![
        section("1. An account", "This is not the same account as in the Claude app, and has a bill of its own.", vec![
            step("Sign in to the Claude Console", "Or sign up there. It is the page for people who use Claude in other apps", "user-circle"),
            site("/", "Open the Claude Console", "platform.claude.com"),
        ]),
        section("2. Some credit", "Answers are paid from it. When it is used up they stop, unless you switch on auto-reload there. It is good for one year.", vec![
            step("Press \"Buy credits\"", "A small amount lasts for many answers", "wallet"),
            site("/spending/billing", "Open Billing", "platform.claude.com/spending/billing"),
        ]),
        section("3. The key", "The key is shown only once. If you lose it, make a new one.", vec![
            step("Press \"Create key\"", "If it first offers other ways to connect, choose \"Somewhere else\"", "key"),
            step("Give it a name, like TeleLink", "At \"Scope\" choose a workspace, not \"Organization\", or it won't work here", "tag"),
            step("Copy it and come back", "It begins with sk-ant-. Put it in at \"Claude API key\", one page back", "copy"),
            site("/keys/api-keys", "Open API keys", "platform.claude.com/keys/api-keys"),
        ]),
        section("Keep it to yourself", "Whoever has this key can spend your credit. Never send it to anybody. If it got out, delete it on the page API keys.", vec![]),
        section("Other AIs", "On the phone only Claude works so far, so keys for ChatGPT or Gemini do nothing here. On a computer, TeleLink works with every assistant that speaks MCP, and needs no key at all.", vec![]),
    ]
}
