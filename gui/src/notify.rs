// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Messages to the user's own phone, through a Telegram bot or a Discord webhook that the
//! user made. There is no bot or server of Nember in between. Off until the user connects one.
//!
//! What is sent: the alerts, and one message that is changed as often as the user chose. Nothing is
//! ever obeyed: Telegram is asked for new messages only while connecting, to learn which
//! chat is the user's, and a Discord webhook cannot be read at all.
//!
//! The bot's key and the webhook's address let anyone write in the user's name, so they are
//! kept like the key of Home Assistant (`platform::protect`), never in the settings file,
//! never printed, and sent only to api.telegram.org or discord.com, without redirects.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const TEST: bool = cfg!(feature = "test-hooks");
const TELEGRAM: &str = if TEST { "http://127.0.0.1:18798" } else { "https://api.telegram.org" };
const DISCORD: &str = if TEST { "http://127.0.0.1:18798/api" } else { "https://discord.com/api" };

/// How often the status message is changed, in minutes: what the user can choose from.
pub const MINUTES: [u32; 4] = [1, 5, 15, 60];
/// Another state (stopped, too hot) is written sooner, but not more often than this.
const SOON: Duration = Duration::from_secs(if TEST { 2 } else { 15 });
/// A status older than this is not sent as if it were new.
const STALE: Duration = Duration::from_secs(3 * 60);
/// When the message was deleted, a new one is not made more often than this.
const ANEW: Duration = Duration::from_secs(if TEST { 6 } else { 60 * 60 });
/// An alert that could not be sent for this long is dropped.
const OLD: Duration = Duration::from_secs(6 * 60 * 60);
/// So long the bot waits for the user's Start.
const PAIR: Duration = Duration::from_secs(if TEST { 20 } else { 10 * 60 });
const WAITING: usize = 20;

fn every(minutes: u32) -> Duration {
    Duration::from_secs(if TEST { (minutes * 8).div_ceil(5) } else { minutes * 60 }.into())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Service {
    Telegram,
    Discord,
}

impl Service {
    pub const ALL: [Service; 2] = [Service::Telegram, Service::Discord];

    pub fn name(self) -> &'static str {
        match self {
            Service::Telegram => "Telegram",
            Service::Discord => "Discord",
        }
    }

    fn file(self) -> &'static str {
        match self {
            Service::Telegram => "telegram.key",
            Service::Discord => "discord.key",
        }
    }
}

// ------------------------------------------------------------------ the secrets

/// The bot's key, or the webhook's number and key. It has no Debug on purpose.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Secret {
    Telegram(String),
    Discord(String, String),
}

fn wordy(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn digits(s: &str, from: usize, to: usize) -> bool {
    (from..=to).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

fn bot_key(word: &str) -> Option<Secret> {
    let (id, key) = word.split_once(':')?;
    (digits(id, 5, 20) && (30..=64).contains(&key.len()) && wordy(key)).then(|| Secret::Telegram(word.into()))
}

/// "https://discord.com/api/webhooks/<number>/<key>", also as the older addresses.
fn webhook(word: &str) -> Option<Secret> {
    let rest = word.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    if !["discord.com", "discordapp.com", "ptb.discord.com", "canary.discord.com"].contains(&host) {
        return None;
    }
    let mut parts = path.split(['?', '#']).next()?.trim_end_matches('/').split('/');
    if parts.next()? != "api" {
        return None;
    }
    let mut next = parts.next()?;
    if next.strip_prefix('v').is_some_and(|v| digits(v, 1, 2)) {
        next = parts.next()?;
    }
    let (id, key) = (parts.next()?, parts.next()?);
    (next == "webhooks" && parts.next().is_none() && digits(id, 15, 25) && (40..=120).contains(&key.len()) && wordy(key)).then(|| Secret::Discord(id.into(), key.into()))
}

impl Secret {
    /// Finds the key in what was pasted: people copy the whole message of @BotFather.
    pub fn find(service: Service, typed: &str) -> Option<Secret> {
        typed.split_whitespace().find_map(|w| match service {
            Service::Telegram => bot_key(w),
            Service::Discord => webhook(w),
        })
    }

    fn service(&self) -> Service {
        match self {
            Secret::Telegram(_) => Service::Telegram,
            Secret::Discord(..) => Service::Discord,
        }
    }
}

/// A connection that works.
#[derive(Clone, Serialize, Deserialize)]
struct Door {
    secret: Secret,
    /// The user's chat with the bot; not used for Discord.
    chat: i64,
    /// "@my_bot", or the name of the webhook.
    name: String,
    /// The message that is changed again and again.
    message: Option<String>,
}

impl Door {
    fn load(dir: &Path, service: Service) -> Option<Door> {
        let open = crate::platform::unprotect(&std::fs::read(dir.join(service.file())).ok()?)?;
        let door: Door = serde_json::from_slice(&open).ok()?;
        (door.secret.service() == service).then_some(door)
    }

    fn save(&self, dir: &Path) -> bool {
        let Ok(plain) = serde_json::to_vec(self) else { return false };
        let Some(sealed) = crate::platform::protect(&plain) else { return false };
        std::fs::create_dir_all(dir).is_ok() && crate::platform::write_private(&dir.join(self.secret.service().file()), &sealed).is_ok()
    }
}

/// Eight letters and digits that nobody can guess in ten minutes. Without 0/O and 1/I, as
/// they may be typed on a phone. (`RandomState` takes its keys from the system's random numbers.)
fn new_code() -> String {
    use std::hash::{BuildHasher, RandomState};
    const LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let n = RandomState::new().hash_one("code");
    (0..8).map(|i| LETTERS[(n >> (5 * i)) as usize & 31] as char).collect()
}

// ------------------------------------------------------------------ the two services

/// Why a message did not go through. Nothing in it can hold a key.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fail {
    NoAnswer,
    /// Asked too often: not before this.
    Wait(Duration),
    /// The key is not known (any more).
    Wrong,
    /// The bot may not write to the user.
    Blocked,
    /// Another program reads this bot.
    Busy,
    /// The user did not press Start.
    Late,
    /// The message to change is gone.
    NoMessage,
    /// Discord lets a message older than an hour be changed only so many times.
    TooOld,
    NotSaved,
    Other,
}

impl Fail {
    /// Asking again would not help until the user does something.
    fn lasting(self) -> bool {
        matches!(self, Fail::Wrong | Fail::Blocked)
    }
}

fn pause(seconds: Option<f64>) -> Fail {
    Fail::Wait(Duration::from_secs_f64(seconds.filter(|s| s.is_finite()).unwrap_or(30.0).clamp(1.0, 3600.0)))
}

fn telegram_answer(status: u16, v: &Value) -> Result<Value, Fail> {
    let why = v["description"].as_str().unwrap_or("").to_ascii_lowercase();
    match status {
        200 if v["ok"] == true => Ok(v["result"].clone()),
        400 if why.contains("not modified") => Ok(Value::Null),
        400 if why.contains("message to edit not found") || why.contains("can't be edited") || why.contains("message_id_invalid") => Err(Fail::NoMessage),
        400 if why.contains("chat not found") => Err(Fail::Blocked),
        401 | 404 => Err(Fail::Wrong),
        403 => Err(Fail::Blocked),
        409 => Err(Fail::Busy),
        429 => Err(pause(v["parameters"]["retry_after"].as_f64())),
        500..=599 => Err(Fail::NoAnswer),
        _ => Err(Fail::Other),
    }
}

fn discord_answer(status: u16, v: &Value) -> Result<Value, Fail> {
    match status {
        200 | 204 => Ok(v.clone()),
        // 10008: unknown message
        404 if v["code"] == 10008 => Err(Fail::NoMessage),
        401 | 403 | 404 => Err(Fail::Wrong),
        _ if v["code"] == 30046 => Err(Fail::TooOld),
        429 => Err(pause(v["retry_after"].as_f64())),
        500..=599 => Err(Fail::NoAnswer),
        _ => Err(Fail::Other),
    }
}

/// Discord would turn some signs of a computer's name into italics or worse. Only our own
/// time in the last line stays as it is.
fn plain(text: &str) -> String {
    if let Some((above, last)) = text.rsplit_once('\n') {
        if last.strip_prefix("<t:").and_then(|t| t.strip_suffix(":R>")).is_some_and(|t| digits(t, 1, 12)) {
            return format!("{}\n{last}", plain(above));
        }
    }
    text.chars().flat_map(|c| if "\\*_~`|>#[]<@".contains(c) { vec!['\\', c] } else { vec![c] }).collect()
}

struct Net {
    agent: ureq::Agent,
    telegram: String,
    discord: String,
}

impl Net {
    fn new(version: &str, telegram: &str, discord: &str) -> Net {
        let agent = ureq::Agent::config_builder()
            .https_only(telegram.starts_with("https://") && discord.starts_with("https://"))
            .timeout_global(Some(Duration::from_secs(20)))
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(format!("nember-miner-gui/{version}"))
            .build()
            .into();
        Net { agent, telegram: telegram.into(), discord: discord.into() }
    }

    /// The errors of `ureq` are not passed on: the address in them holds the key.
    fn ask(&self, how: &str, url: &str, body: &Value) -> Result<(u16, Value), Fail> {
        let r = match how {
            "GET" => self.agent.get(url).call(),
            "DELETE" => self.agent.delete(url).call(),
            "PATCH" => self.agent.patch(url).content_type("application/json").send(body.to_string()),
            _ => self.agent.post(url).content_type("application/json").send(body.to_string()),
        };
        let mut r = r.map_err(|_| Fail::NoAnswer)?;
        let text = r.body_mut().with_config().limit(1024 * 1024).read_to_string().map_err(|_| Fail::NoAnswer)?;
        Ok((r.status().as_u16(), serde_json::from_str(&text).unwrap_or(Value::Null)))
    }

    fn telegram(&self, key: &str, what: &str, body: Value) -> Result<Value, Fail> {
        let (status, v) = self.ask("POST", &format!("{}/bot{key}/{what}", self.telegram), &body)?;
        telegram_answer(status, &v)
    }

    fn discord(&self, how: &str, path: &str, body: Value) -> Result<Value, Fail> {
        let (status, v) = self.ask(how, &format!("{}/webhooks/{path}", self.discord), &body)?;
        discord_answer(status, &v)
    }

    /// A new message; its number.
    fn send(&self, door: &Door, text: &str, quiet: bool) -> Result<String, Fail> {
        match &door.secret {
            Secret::Telegram(key) => {
                let v = self.telegram(key, "sendMessage", json!({ "chat_id": door.chat, "text": text, "disable_notification": quiet }))?;
                v["message_id"].as_i64().map(|n| n.to_string()).ok_or(Fail::Other)
            }
            Secret::Discord(id, key) => {
                // 4096: without a sound. Nobody is ever called by name.
                let body = json!({ "content": plain(text), "flags": if quiet { 4096 } else { 0 }, "allowed_mentions": { "parse": [] } });
                let v = self.discord("POST", &format!("{id}/{key}?wait=true"), body)?;
                v["id"].as_str().filter(|n| digits(n, 1, 25)).map(String::from).ok_or(Fail::Other)
            }
        }
    }

    fn change(&self, door: &Door, message: &str, text: &str) -> Result<(), Fail> {
        match &door.secret {
            Secret::Telegram(key) => {
                let number: i64 = message.parse().map_err(|_| Fail::NoMessage)?;
                self.telegram(key, "editMessageText", json!({ "chat_id": door.chat, "message_id": number, "text": text }))
            }
            Secret::Discord(id, key) => self.discord("PATCH", &format!("{id}/{key}/messages/{message}"), json!({ "content": plain(text), "allowed_mentions": { "parse": [] } })),
        }
        .map(|_| ())
    }

    /// Takes back a Discord message that cannot be changed any more. An answer that asks to
    /// wait or no answer: it is still there.
    fn take_back(&self, door: &Door, message: &str) -> Result<(), Fail> {
        let Secret::Discord(id, key) = &door.secret else { return Ok(()) };
        match self.discord("DELETE", &format!("{id}/{key}/messages/{message}"), Value::Null) {
            Err(f @ (Fail::NoAnswer | Fail::Wait(_))) => Err(f),
            _ => Ok(()),
        }
    }

    /// The status stays at the top of the chat. Nothing is lost if this fails.
    fn pin(&self, door: &Door, message: &str) {
        if let (Secret::Telegram(key), Ok(number)) = (&door.secret, message.parse::<i64>()) {
            let _ = self.telegram(key, "pinChatMessage", json!({ "chat_id": door.chat, "message_id": number, "disable_notification": true }));
        }
    }
}

/// The chat in which the code was written: `/start CODE` from the link, or the code by hand.
/// Only a chat between two, so that alerts never go to a group by mistake.
fn chat_with(update: &Value, code: &str) -> Option<i64> {
    let m = &update["message"];
    let text = m["text"].as_str()?.trim();
    let said = text.strip_prefix("/start").map_or(text, str::trim);
    (m["chat"]["type"] == "private" && said.eq_ignore_ascii_case(code)).then(|| m["chat"]["id"].as_i64()).flatten()
}

// ------------------------------------------------------------------ in the background

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Link {
    #[default]
    Off,
    Waiting,
    /// The user must press Start in the chat with this bot, or send it the code.
    Pair { bot: String, code: String },
    Ok,
    Bad(Fail),
}

#[derive(Clone, PartialEq)]
struct Status {
    /// What is written sooner when it changes.
    state: String,
    text: String,
    every: Duration,
    told: Instant,
}

#[derive(Default)]
struct State {
    link: Link,
    door: Option<Door>,
    /// Goes up when the user connects or forgets: an answer to an older question is thrown away.
    turn: u64,
    connect: Option<(Secret, String)>,
    alerts: VecDeque<(String, Instant)>,
    status: Option<Status>,
    /// The last words in a message that is not changed any more.
    last: Option<(Door, String)>,
    not_before: Option<Instant>,
    /// The same for the status alone: alerts do not wait for it.
    status_not_before: Option<Instant>,
    failures: u32,
    /// The state that was written last, and when.
    written: Option<(String, Instant)>,
    /// When the present message was made.
    made: Option<Instant>,
    busy: bool,
    closing: bool,
}

struct Shared {
    service: Service,
    dir: PathBuf,
    state: Mutex<State>,
    news: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

/// One of the two connections.
pub struct Post {
    shared: Arc<Shared>,
}

enum Job {
    Last(Door, String),
    Connect(Secret, String, u64),
    Alert(Door, String, u64),
    Status(Door, String, String, u64),
}

fn next_job(s: &mut State) -> Option<Job> {
    if let Some((door, text)) = s.last.take() {
        return Some(Job::Last(door, text));
    }
    if let Some((secret, hello)) = s.connect.take() {
        return Some(Job::Connect(secret, hello, s.turn));
    }
    let door = s.door.clone()?;
    if s.closing || matches!(s.link, Link::Bad(f) if f.lasting()) || s.not_before.is_some_and(|t| Instant::now() < t) {
        return None;
    }
    s.alerts.retain(|a| a.1.elapsed() < OLD);
    if let Some((text, _)) = s.alerts.front() {
        return Some(Job::Alert(door, text.clone(), s.turn));
    }
    if s.status_not_before.is_some_and(|t| Instant::now() < t) {
        return None;
    }
    let now = s.status.as_ref().filter(|n| n.told.elapsed() < STALE)?;
    let due = s.written.as_ref().is_none_or(|(state, at)| at.elapsed() >= if *state == now.state { now.every } else { SOON });
    let may = door.message.is_some() || s.made.is_none_or(|t| t.elapsed() >= ANEW);
    (due && may).then(|| Job::Status(door, now.state.clone(), now.text.clone(), s.turn))
}

/// What the answer to an alert or a status means for the next one.
fn settle(s: &mut State, r: Result<(), Fail>) {
    s.not_before = None;
    match r {
        Ok(()) => (s.link, s.failures) = (Link::Ok, 0),
        Err(Fail::Wait(d)) => s.not_before = Some(Instant::now() + d),
        Err(f) => {
            s.link = Link::Bad(f);
            if f == Fail::NoAnswer {
                s.failures += 1;
                let wait = if TEST { 2 } else { (15 << s.failures.min(6)).min(600) };
                s.not_before = Some(Instant::now() + Duration::from_secs(wait));
            }
        }
    }
}

fn connect(net: &Net, shared: &Shared, wake: &dyn Fn(), secret: &Secret, turn: u64) -> Result<Door, Fail> {
    let key = match secret {
        Secret::Discord(id, key) => {
            let v = net.discord("GET", &format!("{id}/{key}"), Value::Null)?;
            return Ok(Door { secret: secret.clone(), chat: 0, name: v["name"].as_str().unwrap_or("").chars().take(40).collect(), message: None });
        }
        Secret::Telegram(key) => key,
    };
    let me = net.telegram(key, "getMe", json!({}))?;
    let bot = me["username"].as_str().filter(|b| !b.is_empty() && b.len() <= 64 && wordy(b)).ok_or(Fail::Other)?.to_string();
    let code = new_code();
    shared.lock().link = Link::Pair { bot: bot.clone(), code: code.clone() };
    wake();
    let (began, mut offset) = (Instant::now(), 0);
    while began.elapsed() < PAIR {
        let ask = |offset: i64, timeout: u32| net.telegram(key, "getUpdates", json!({ "offset": offset, "timeout": timeout, "allowed_updates": ["message"] }));
        let news = match ask(offset, 5) {
            Err(Fail::NoAnswer) => {
                std::thread::sleep(Duration::from_secs(3));
                Value::Null
            }
            Err(Fail::Wait(d)) => {
                std::thread::sleep(d.min(Duration::from_secs(30)));
                Value::Null
            }
            other => other?,
        };
        if shared.lock().turn != turn {
            return Err(Fail::Late);
        }
        for u in news.as_array().into_iter().flatten() {
            offset = offset.max(u["update_id"].as_i64().unwrap_or(0) + 1);
            if let Some(chat) = chat_with(u, &code) {
                // the bot need not keep it
                let _ = ask(offset, 0);
                return Ok(Door { secret: secret.clone(), chat, name: format!("@{bot}"), message: None });
            }
        }
        if TEST {
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    Err(Fail::Late)
}

fn work(net: &Net, shared: &Shared, wake: &dyn Fn(), job: Job) {
    match job {
        Job::Last(door, text) => {
            if let Some(m) = &door.message {
                if net.change(&door, m, &text) == Err(Fail::TooOld) && net.take_back(&door, m).is_ok() {
                    let _ = net.send(&door, &text, true);
                }
            }
        }
        Job::Connect(secret, hello, turn) => {
            let r = connect(net, shared, wake, &secret, turn).and_then(|door| net.send(&door, &hello, false).map(|_| door));
            let mut s = shared.lock();
            if s.turn != turn {
                return;
            }
            match r {
                Ok(door) if door.save(&shared.dir) => (s.door, s.link) = (Some(door), Link::Ok),
                Ok(_) => s.link = Link::Bad(Fail::NotSaved),
                Err(f) => s.link = Link::Bad(if let Fail::Wait(_) = f { Fail::NoAnswer } else { f }),
            }
        }
        Job::Alert(door, text, turn) => {
            let r = net.send(&door, &text, false).map(|_| ());
            let mut s = shared.lock();
            if s.turn != turn {
                return;
            }
            // what the service does not take is not sent again and again
            if !matches!(r, Err(Fail::NoAnswer | Fail::Wait(_))) {
                s.alerts.pop_front();
            }
            settle(&mut s, r);
        }
        Job::Status(door, state, text, turn) => {
            let text = format!("{text}\n{}", time_text(shared.service));
            let (r, new) = match &door.message {
                Some(m) => match net.change(&door, m, &text) {
                    // a new one takes its place
                    Err(Fail::TooOld) => (net.take_back(&door, m).and(Err(Fail::NoMessage)), None),
                    r => (r, None),
                },
                None => match net.send(&door, &text, true) {
                    Ok(m) => {
                        net.pin(&door, &m);
                        (Ok(()), Some(m))
                    }
                    Err(f) => (Err(f), None),
                },
            };
            let mut s = shared.lock();
            if s.turn != turn {
                return;
            }
            if s.status.is_none() {
                // switched off meanwhile: a message just made gets its last words too
                if let Some(m) = new {
                    s.last = Some((Door { message: Some(m), ..door }, text));
                }
                return;
            }
            let gone = r == Err(Fail::NoMessage);
            if new.is_some() || gone {
                if new.is_some() {
                    s.made = Some(Instant::now());
                }
                if let Some(d) = &mut s.door {
                    d.message = new;
                    d.save(&shared.dir);
                }
            }
            if gone {
                s.written = None;
                settle(&mut s, Ok(()));
            } else if let Err(Fail::Wait(d)) = r {
                s.status_not_before = Some(Instant::now() + d);
            } else {
                if r != Err(Fail::NoAnswer) {
                    s.written = Some((state, Instant::now()));
                }
                settle(&mut s, r);
            }
        }
    }
}

/// When the status was written. Discord shows it as "5 minutes ago", in the reader's language.
fn time_text(service: Service) -> String {
    match service {
        Service::Discord => format!("<t:{}:R>", crate::prices::epoch()),
        Service::Telegram => {
            let t = crate::now();
            let (m, d) = crate::history::month_day(t.date);
            let year = (1970..).take_while(|y| crate::history::date(*y, 1, 1) <= t.date).last().unwrap_or(1970);
            format!("{year}-{m:02}-{d:02} {:02}:{:02}", t.minute / 60, t.minute % 60)
        }
    }
}

impl Post {
    pub fn new(service: Service, dir: &Path, version: &str, wake: impl Fn() + Send + 'static) -> Post {
        Post::at(service, dir, Net::new(version, TELEGRAM, DISCORD), wake)
    }

    fn at(service: Service, dir: &Path, net: Net, wake: impl Fn() + Send + 'static) -> Post {
        let door = Door::load(dir, service);
        let link = if door.is_some() { Link::Ok } else { Link::Off };
        let shared = Arc::new(Shared { service, dir: dir.into(), state: Mutex::new(State { link, door, ..State::default() }), news: Condvar::new() });
        let weak = Arc::downgrade(&shared);
        std::thread::spawn(move || {
            while let Some(shared) = weak.upgrade() {
                let job = {
                    let mut s = shared.lock();
                    match next_job(&mut s) {
                        Some(j) => {
                            s.busy = true;
                            Some(j)
                        }
                        None => {
                            // a Discord or Telegram that is not connected costs one look in a minute
                            let nap = if s.door.is_none() { 60 } else if TEST { 1 } else { 5 };
                            drop(shared.news.wait_timeout(s, Duration::from_secs(nap)).unwrap());
                            None
                        }
                    }
                };
                if let Some(j) = job {
                    work(&net, &shared, &wake, j);
                    shared.lock().busy = false;
                    shared.news.notify_all();
                    wake();
                }
            }
        });
        Post { shared }
    }

    pub fn link(&self) -> Link {
        self.shared.lock().link.clone()
    }

    /// Is there a connection, even if it does not work just now? Its name.
    pub fn name(&self) -> Option<String> {
        self.shared.lock().door.as_ref().map(|d| d.name.clone())
    }

    pub fn sending(&self) -> bool {
        let s = self.shared.lock();
        !s.alerts.is_empty() && !matches!(s.link, Link::Bad(_))
    }

    pub fn connect(&self, secret: Secret, hello: String) {
        let mut s = self.shared.lock();
        *s = State { turn: s.turn + 1, link: Link::Waiting, connect: Some((secret, hello)), status: s.status.take(), ..State::default() };
        drop(s);
        self.shared.news.notify_all();
    }

    /// Ends the connection, or the attempt at one. False: the file with the key is still there.
    pub fn forget(&self, last: String) -> bool {
        let mut s = self.shared.lock();
        let door = s.door.take();
        *s = State { turn: s.turn + 1, last: door.filter(|d| d.message.is_some()).map(|d| (d, last)), ..State::default() };
        let gone = match std::fs::remove_file(self.shared.dir.join(self.shared.service.file())) {
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            Ok(()) => true,
        };
        drop(s);
        self.shared.news.notify_all();
        gone
    }

    pub fn alert(&self, text: String) {
        let mut s = self.shared.lock();
        if s.door.is_none() {
            return;
        }
        if s.alerts.len() >= WAITING {
            s.alerts.pop_front();
        }
        s.alerts.push_back((text, Instant::now()));
        drop(s);
        self.shared.news.notify_all();
    }

    /// Like an alert, but also tries a connection that was given up.
    pub fn test(&self, text: String) {
        {
            let mut s = self.shared.lock();
            if s.door.is_some() {
                (s.link, s.not_before, s.failures) = (Link::Ok, None, 0);
            }
        }
        self.alert(text);
    }

    /// The present state; it is written when its time comes. Another number of minutes counts
    /// as another state: the text names it.
    pub fn status(&self, state: &str, text: String, minutes: u32) {
        let state = format!("{minutes} {state}");
        let mut s = self.shared.lock();
        let other = s.status.as_ref().is_none_or(|o| o.state != state);
        s.status = Some(Status { state, text, every: every(minutes), told: Instant::now() });
        drop(s);
        if other {
            self.shared.news.notify_all();
        }
    }

    /// The status is not wanted any more: its message says so.
    pub fn no_status(&self, last: &str) {
        let mut s = self.shared.lock();
        if s.status.take().is_none() {
            return;
        }
        (s.written, s.made) = (None, None);
        let old = s.door.clone().filter(|d| d.message.is_some());
        if let Some(d) = &mut s.door {
            if d.message.take().is_some() {
                d.save(&self.shared.dir);
            }
        }
        s.last = old.map(|d| (d, last.to_string()));
        drop(s);
        self.shared.news.notify_all();
    }

    /// The program closes: the message must not go on saying "Mining".
    pub fn close(&self, last: &str) {
        let mut s = self.shared.lock();
        s.closing = true;
        if s.status.take().is_some() && s.link == Link::Ok {
            let text = format!("{last}\n{}", time_text(self.shared.service));
            s.last = s.door.clone().filter(|d| d.message.is_some()).map(|d| (d, text));
        }
        drop(s);
        self.shared.news.notify_all();
    }

    /// Waits for the last words, but not for long: the user wants the window gone.
    pub fn wait_closed(&self, until: Instant) {
        let mut s = self.shared.lock();
        while s.last.is_some() || (s.busy && s.door.is_some()) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            s = self.shared.news.wait_timeout(s, left).unwrap().0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    const BOT: &str = "123456789:AAtest_test-test_test-test_test-test";
    const HOOK: &str = "https://discord.com/api/webhooks/123456789012345678/abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_-0123456789";

    type Seen = Arc<Mutex<Vec<(String, String, Value)>>>;

    /// A small service of our own: `answer` says what comes back.
    fn serve(answer: impl Fn(&str, &str, &Value) -> (u16, Value) + Send + 'static) -> (String, Seen) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let seen: Seen = Arc::default();
        let log = seen.clone();
        std::thread::spawn(move || {
            for c in l.incoming() {
                let mut c = c.unwrap();
                let mut r = BufReader::new(c.try_clone().unwrap());
                let (mut line, mut len) = (String::new(), 0);
                r.read_line(&mut line).unwrap();
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap() == 0 || h == "\r\n" {
                        break;
                    }
                    if let Some(n) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = n.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let mut w = line.split(' ');
                let (how, path) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
                let (status, v) = answer(how, path, &body);
                log.lock().unwrap().push((how.into(), path.into(), body));
                let v = v.to_string();
                let _ = write!(c, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{v}", v.len());
            }
        });
        (url, seen)
    }

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nember-notify-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn until(what: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(20), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn count(seen: &Seen, part: &str) -> usize {
        seen.lock().unwrap().iter().filter(|s| s.1.contains(part)).count()
    }

    #[test]
    fn only_real_keys_are_taken() {
        let find = |s, t: &str| Secret::find(s, t).is_some();
        assert!(find(Service::Telegram, BOT));
        assert!(find(Service::Telegram, &format!("Use this token to access the HTTP API:\n{BOT}\nKeep it secure.")));
        for bad in ["", "123456789", "123456789:short", "12a456789:AAtest_test-test_test-test_test-test", "123456789:AAtest_test-test/test-test_test-test"] {
            assert!(!find(Service::Telegram, bad), "{bad}");
        }
        assert!(find(Service::Discord, HOOK));
        for good in ["https://discordapp.com/api/", "https://ptb.discord.com/api/", "https://discord.com/api/v10/"] {
            assert!(find(Service::Discord, &HOOK.replace("https://discord.com/api/", good)), "{good}");
        }
        assert!(find(Service::Discord, &format!(" {HOOK}/?thread_id=5 ")));
        for bad in ["http://discord.com/api/", "https://discord.com.evil.example/api/", "https://evil.example/api/", "https://discord.com@evil.example/api/", "https://discord.com/api/x/", "https://discord.com/api/../"] {
            assert!(!find(Service::Discord, &HOOK.replace("https://discord.com/api/", bad)), "{bad}");
        }
        assert!(!find(Service::Discord, &format!("{HOOK}/messages/1")));
        assert!(!find(Service::Discord, BOT) && !find(Service::Telegram, HOOK));
    }

    #[test]
    fn the_program_as_released_asks_only_the_two_services() {
        if !TEST {
            assert_eq!([TELEGRAM, DISCORD], ["https://api.telegram.org", "https://discord.com/api"]);
        }
    }

    #[test]
    fn only_the_code_in_a_chat_of_two_connects() {
        let u = |text: &str, kind: &str| json!({ "update_id": 1, "message": { "text": text, "chat": { "id": 77, "type": kind } } });
        assert_eq!(chat_with(&u("/start ABCD2345", "private"), "ABCD2345"), Some(77));
        assert_eq!(chat_with(&u(" abcd2345 ", "private"), "ABCD2345"), Some(77));
        for (text, kind) in [("/start", "private"), ("/start ABCD2346", "private"), ("ABCD2345", "group"), ("ABCD2345 x", "private")] {
            assert_eq!(chat_with(&u(text, kind), "ABCD2345"), None, "{text} {kind}");
        }
        assert_eq!(chat_with(&json!({ "update_id": 1 }), "ABCD2345"), None);
        let (a, b) = (new_code(), new_code());
        assert!(a != b && a.len() == 8 && wordy(&a));
    }

    #[test]
    fn answers_are_understood() {
        let t = |s, d: &str| telegram_answer(s, &json!({ "ok": false, "description": d })).err();
        assert_eq!(t(400, "Bad Request: message is not modified: specified new message content"), None);
        assert_eq!(t(400, "Bad Request: message to edit not found"), Some(Fail::NoMessage));
        assert_eq!(t(400, "Bad Request: chat not found"), Some(Fail::Blocked));
        assert_eq!([t(401, "Unauthorized"), t(403, "Forbidden: bot was blocked by the user"), t(409, "Conflict"), t(502, "")], [Some(Fail::Wrong), Some(Fail::Blocked), Some(Fail::Busy), Some(Fail::NoAnswer)]);
        assert_eq!(telegram_answer(429, &json!({ "parameters": { "retry_after": 7 } })), Err(Fail::Wait(Duration::from_secs(7))));
        assert_eq!(telegram_answer(200, &Value::Null), Err(Fail::Other));
        assert_eq!(discord_answer(404, &json!({ "code": 10008 })), Err(Fail::NoMessage));
        assert_eq!(discord_answer(404, &json!({ "code": 10015 })), Err(Fail::Wrong));
        assert_eq!([400, 429].map(|s| discord_answer(s, &json!({ "code": 30046, "retry_after": 9 }))), [Err(Fail::TooOld), Err(Fail::TooOld)]);
        assert_eq!(discord_answer(429, &json!({ "retry_after": 1e99 })), Err(Fail::Wait(Duration::from_secs(3600))));
        assert_eq!(plain("my_pc @everyone"), "my\\_pc \\@everyone");
        assert_eq!(plain("my_pc\n<t:1798650345:R>"), "my\\_pc\n<t:1798650345:R>");
        assert_eq!(plain("a\n<t:1:R> <@5>"), "a\n\\<t:1:R\\> \\<\\@5\\>");
    }

    #[test]
    fn telegram_from_the_key_to_the_end() {
        let code: Arc<Mutex<String>> = Arc::default();
        let said = code.clone();
        let (url, seen) = serve(move |_, path, body| {
            let ok = |v| (200, json!({ "ok": true, "result": v }));
            match path.rsplit('/').next().unwrap() {
                "getMe" => ok(json!({ "username": "my_test_bot" })),
                "getUpdates" => {
                    let c = said.lock().unwrap().clone();
                    // a stranger writes first
                    let mut all = vec![json!({ "update_id": 5, "message": { "text": "/start", "chat": { "id": 1, "type": "private" } } })];
                    if !c.is_empty() {
                        all.push(json!({ "update_id": 6, "message": { "text": format!("/start {c}"), "chat": { "id": 42, "type": "private" } } }));
                    }
                    all.retain(|u| u["update_id"].as_i64() >= body["offset"].as_i64());
                    ok(json!(all))
                }
                _ => ok(json!({ "message_id": 900 })),
            }
        });
        let dir = folder("tg");
        let post = Post::at(Service::Telegram, &dir, Net::new("0", &url, &url), || {});
        post.alert("nobody is there".into());
        post.status("mining", "Mining".into(), 5);
        post.connect(Secret::find(Service::Telegram, BOT).unwrap(), "Hello".into());
        until("pair", || matches!(post.link(), Link::Pair { .. }));
        let Link::Pair { bot, code: c } = post.link() else { panic!() };
        assert_eq!(bot, "my_test_bot");
        *code.lock().unwrap() = c;
        until("connected", || post.link() == Link::Ok);
        assert_eq!(post.name().unwrap(), "@my_test_bot");
        until("the status", || count(&seen, "sendMessage") == 2 && count(&seen, "pinChatMessage") == 1);
        post.alert("Too hot".into());
        until("the alert", || count(&seen, "sendMessage") == 3);
        // the key is not readable in the file, and is found again after a restart
        let file = dir.join("telegram.key");
        until("the message is remembered", || Door::load(&dir, Service::Telegram).is_some_and(|d| d.message.as_deref() == Some("900") && d.chat == 42));
        if cfg!(windows) {
            assert!(!String::from_utf8_lossy(&std::fs::read(&file).unwrap()).contains(BOT));
        }
        post.close("Closed");
        post.wait_closed(Instant::now() + Duration::from_secs(5));
        assert_eq!(count(&seen, "editMessageText"), 1);
        assert!(file.exists());
        let texts: Vec<_> = seen.lock().unwrap().iter().filter(|s| s.1.contains("sendMessage")).map(|s| (s.2["chat_id"].as_i64(), s.2["text"].as_str().unwrap().to_string(), s.2["disable_notification"] == true)).collect();
        assert_eq!((texts[0].clone(), texts[2].clone()), ((Some(42), "Hello".into(), false), (Some(42), "Too hot".into(), false)));
        assert!(texts[1].1.starts_with("Mining\n20") && texts[1].2, "{:?}", texts[1]);
        assert!(post.forget("bye".into()) && !file.exists() && post.name().is_none());
    }

    #[test]
    fn discord_says_wait_and_loses_its_webhook() {
        let n = Arc::new(Mutex::new(0));
        let (url, seen) = serve(move |how, _, _| {
            if how == "GET" {
                return (200, json!({ "name": "Miner" }));
            }
            let mut n = n.lock().unwrap();
            *n += 1;
            match *n {
                1 => (200, json!({ "id": "111" })),
                2 => (429, json!({ "retry_after": 1.0 })),
                3 => (200, json!({ "id": "112" })),
                _ => (404, json!({ "code": 10015 })),
            }
        });
        let dir = folder("dc");
        let post = Post::at(Service::Discord, &dir, Net::new("0", &url, &url), || {});
        post.connect(Secret::find(Service::Discord, HOOK).unwrap(), "Hello".into());
        until("connected", || post.link() == Link::Ok);
        post.alert("A".into());
        until("asked to wait", || count(&seen, "wait=true") == 2);
        assert!(post.sending());
        until("sent after the wait", || count(&seen, "wait=true") == 3 && !post.sending());
        post.alert("B".into());
        until("the webhook is gone", || post.link() == Link::Bad(Fail::Wrong));
        // it is not asked again until the user does something
        post.alert("C".into());
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(count(&seen, "wait=true"), 4);
        assert!(seen.lock().unwrap().iter().filter(|s| s.0 != "GET").all(|s| s.2["allowed_mentions"] == json!({ "parse": [] })));
        assert!(post.forget("".into()));
    }

    /// Discord refuses to change a message that is over an hour old: another one takes its place.
    #[test]
    fn an_old_discord_message_is_replaced() {
        let (url, seen) = serve(|how, path, _| match how {
            "GET" => (200, json!({ "name": "Miner" })),
            "PATCH" if path.ends_with("/111") => (429, json!({ "code": 30046, "retry_after": 1800 })),
            "DELETE" => (204, Value::Null),
            _ => (200, json!({ "id": "112" })),
        });
        let dir = folder("old");
        let secret = Secret::find(Service::Discord, HOOK).unwrap();
        assert!(Door { secret, chat: 0, name: "Miner".into(), message: Some("111".into()) }.save(&dir));
        let post = Post::at(Service::Discord, &dir, Net::new("0", &url, &url), || {});
        post.status("mining", "Mining".into(), 5);
        until("the new message", || Door::load(&dir, Service::Discord).is_some_and(|d| d.message.as_deref() == Some("112")));
        post.alert("Too hot".into());
        until("the alert", || count(&seen, "wait=true") == 2 && !post.sending());
        assert_eq!(post.link(), Link::Ok);
        let how: Vec<_> = seen.lock().unwrap().iter().map(|s| s.0.clone()).collect();
        assert_eq!(how, ["PATCH", "DELETE", "POST", "POST"]);
        assert!(post.forget("".into()));
    }

    #[test]
    fn a_status_is_changed_when_its_time_comes() {
        let door = Door { secret: Secret::find(Service::Telegram, BOT).unwrap(), chat: 1, name: String::new(), message: Some("5".into()) };
        let ago = |s: u64| Instant::now().checked_sub(Duration::from_secs(s));
        let mut s = State { door: Some(door), ..State::default() };
        assert!(next_job(&mut s).is_none());
        s.status = Some(Status { state: "a".into(), text: "a".into(), every: every(5), told: Instant::now() });
        assert!(matches!(next_job(&mut s), Some(Job::Status(..))));
        s.written = Some(("a".into(), Instant::now()));
        assert!(next_job(&mut s).is_none());
        s.written = ago(every(5).as_secs()).map(|t| ("a".into(), t));
        assert!(matches!(next_job(&mut s), Some(Job::Status(..))));
        s.status.as_mut().unwrap().every = every(15);
        assert!(next_job(&mut s).is_none());
        s.written = ago(SOON.as_secs()).map(|t| ("b".into(), t));
        assert!(matches!(next_job(&mut s), Some(Job::Status(..))));
        // the message was deleted a moment after it was made: not another one at once
        (s.door.as_mut().unwrap().message, s.made) = (None, Some(Instant::now()));
        assert!(next_job(&mut s).is_none());
        // the window stands still: old numbers are not sent as new ones
        if let Some(t) = ago(STALE.as_secs()) {
            (s.made, s.status.as_mut().unwrap().told) = (None, t);
            assert!(next_job(&mut s).is_none());
        }
        // the service lets the status wait: an alert goes all the same
        (s.made, s.status.as_mut().unwrap().told, s.status_not_before) = (None, Instant::now(), Some(Instant::now() + STALE));
        assert!(next_job(&mut s).is_none());
        s.alerts.push_back(("x".into(), Instant::now()));
        assert!(matches!(next_job(&mut s), Some(Job::Alert(..))));
        s.link = Link::Bad(Fail::Blocked);
        assert!(next_job(&mut s).is_none());
        s.link = Link::Bad(Fail::NoAnswer);
        assert!(matches!(next_job(&mut s), Some(Job::Alert(..))));
    }
}
