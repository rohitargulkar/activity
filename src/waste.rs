//! What uses this PC for nothing: found here, asked about in `message.rs`, closed in `win.rs`.
//!
//! A question must be worth the interruption. So nothing is said about what Windows needs, about
//! the work of a chat that is working, or about small things while there is plenty of memory.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::keep::Choices;
use crate::kinds::Safe;
use crate::look;
use crate::model::{Group, World};
use crate::sample::{self, Key};
use crate::words;

const SECOND: i64 = 10_000_000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

/// Not wanted from the start. What you quit and Windows starts again is added to these.
const UNWANTED: &[&str] = &["widgets"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// It keeps the processor busy in the background.
    Busy,
    /// Its memory only ever grows.
    Grows,
    /// Several Rust builds at once.
    Builds,
    /// Chats that have waited for hours.
    Chats,
    /// What a chat that has ended left behind.
    Left,
    /// It was quit, and Windows started it again.
    Back,
}

/// Something that could be closed, with the words to ask about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Waste {
    pub why: Why,
    /// What a choice about it is remembered by.
    pub key: String,
    /// How that choice is called in the window.
    pub name: String,
    pub group: String,
    pub title: String,
    pub text: String,
    /// The word on the button.
    pub yes: &'static str,
    /// Whether it may be closed without asking from now on: only where nothing can be lost.
    pub always: bool,
    /// Whether a choice still makes sense tomorrow, or names a process that will be gone.
    pub lasting: bool,
    pub keys: Vec<Key>,
}

/// Everything that is wasteful now, what matters most first. `haste` makes time pass faster, for tests.
pub fn find(world: &World, choices: &Choices, haste: i64) -> Vec<Waste> {
    let mut found: Vec<Waste> = builds(world, haste).into_iter().collect();
    found.extend(world.groups.iter().filter_map(|g| busy(world, g, haste)));
    found.extend(world.groups.iter().filter_map(|g| grows(world, g, haste)));
    found.extend(left(world, haste));
    found.extend(world.groups.iter().filter_map(|g| back(world, g, choices, haste)));
    found.extend(chats(world, haste));
    found
}

fn now(world: &World) -> i64 {
    world.points.back().map_or(0, |p| p.at)
}

/// The last part of a line, if it was watched for all of that time. A gap, as when the PC slept,
/// says nothing.
fn lately(world: &World, line: &VecDeque<f32>, time: i64) -> Option<Vec<f32>> {
    let from = now(world) - time;
    if world.points.front()?.at > from {
        return None;
    }
    let start = world.index_at(from);
    let mut before = from;
    let gap = world.points.iter().skip(start).any(|p| std::mem::replace(&mut before, p.at) + 10 * SECOND < p.at);
    (!gap && line.len() == world.points.len()).then(|| line.iter().skip(start).copied().collect())
}

/// Whether it was there all of that time.
fn there(world: &World, id: &str, time: i64) -> bool {
    world.tracks.get(id).and_then(|t| lately(world, &t.memory, time)).is_some_and(|line| line.iter().all(|m| *m > 0.0))
}

/// Things that are never waste: Windows, its guards, and the Claude app, whose chats have a rule of their own.
fn spared(g: &Group) -> bool {
    g.safe == Safe::Never || ["windows", "claude", "activity"].contains(&g.id.as_str())
}

fn is_work(g: &Group) -> bool {
    g.id.starts_with("work:")
}

fn processor(cores: f32) -> f32 {
    // Most of one core. A program that is stuck in a circle uses exactly one.
    (70.0 / cores).max(3.0)
}

fn busy(world: &World, g: &Group, haste: i64) -> Option<Waste> {
    if spared(g) || !g.windows.is_empty() {
        return None;
    }
    // A chat can leave a long test running while it waits. That needs more patience, and while
    // the chat works, or nobody knows, it is none of our business.
    let chat = if is_work(g) && g.id != "work:0" { Some(world.chat_of_work(&g.id).filter(|c| c.waiting.is_some())?) } else { None };
    let minutes = if chat.is_some() { 25 } else { 5 };
    let time = minutes * MINUTE / haste;
    let line = lately(world, &world.tracks.get(&g.id)?.cpu, time)?;
    let most = processor(std::thread::available_parallelism().map_or(1, |n| n.get()) as f32);
    let average = line.iter().sum::<f32>() / line.len().max(1) as f32;
    let steady = line.iter().filter(|v| **v > most / 2.0).count() * 10 >= line.len() * 9;
    if average < most || !steady || !there(world, &g.id, time) {
        return None;
    }
    let end = match chat {
        Some(c) if !c.name.is_empty() => format!("Your chat \u{201C}{}\u{201D} started it and isn\u{2019}t working now.", c.name),
        Some(_) => "The chat that started it isn\u{2019}t working now.".into(),
        None => g.why.clone(),
    };
    let lasting = lasting(g);
    Some(Waste {
        why: Why::Busy,
        key: format!("busy:{}", g.id),
        name: format!("{}, when busy", g.name),
        group: g.id.clone(),
        title: format!("{} kept the processor busy", g.name),
        text: format!("It has used about {} of it in the background for {minutes} minutes. {end}", words::percent(average)),
        yes: "Quit",
        always: lasting && g.safe == Safe::Yes,
        lasting,
        keys: keys(g),
    })
}

fn grows(world: &World, g: &Group, haste: i64) -> Option<Waste> {
    const PARTS: usize = 7;
    let time = 28 * MINUTE / haste;
    if spared(g) || is_work(g) || g.memory < 800 * MB {
        return None;
    }
    // While you use an app it may well need more.
    if world.front.get(&g.id).is_some_and(|at| now(world) - at < time) {
        return None;
    }
    let line = lately(world, &world.tracks.get(&g.id)?.memory, time)?;
    if line.len() < PARTS * 3 {
        return None;
    }
    // Its low points: they only rise if nothing is ever given back.
    let low: Vec<f32> = line.chunks(line.len().div_ceil(PARTS)).map(|part| part.iter().copied().fold(f32::MAX, f32::min)).collect();
    let (first, last) = (low[0], *low.last()?);
    if first <= 0.0 || !low.windows(2).all(|p| p[1] > p[0] * 1.01) || last - first < (400 * MB) as f32 || last < first * 1.5 {
        return None;
    }
    let lasting = lasting(g);
    Some(Waste {
        why: Why::Grows,
        key: format!("grows:{}", g.id),
        name: format!("{}, when it grows", g.name),
        group: g.id.clone(),
        title: format!("{} kept growing", g.name),
        text: format!("It went from {} to {} in half an hour while you didn\u{2019}t use it. {}", words::memory(first as u64), words::memory(g.memory), g.why),
        yes: "Quit",
        always: lasting && g.safe == Safe::Yes && g.windows.is_empty(),
        lasting,
        keys: keys(g),
    })
}

/// Several builds are how memory ran out. They are work, so this only shows them.
fn builds(world: &World, haste: i64) -> Option<Waste> {
    let since = now(world) - 20 * SECOND / haste;
    // Each shows twice: the small program that picks a Rust version, and Rust itself.
    let runs = |g: &Group| g.members.iter().filter(|m| m.exe.eq_ignore_ascii_case("cargo.exe") && m.key.1 <= since).count().div_ceil(2);
    let building: Vec<&Group> = world.groups.iter().filter(|g| is_work(g) && runs(g) > 0).collect();
    let (count, memory) = building.iter().fold((0, 0), |(n, m), g| (n + runs(g), m + g.memory));
    let tight = |of: u64| world.free < world.total / of;
    if !(count >= 3 && world.free < world.total / 5 * 2 || count >= 2 && tight(5)) {
        return None;
    }
    Some(Waste {
        why: Why::Builds,
        key: "builds".into(),
        name: "Several Rust builds".into(),
        group: building.iter().max_by_key(|g| g.memory)?.id.clone(),
        title: format!("{count} Rust builds at once"),
        text: format!("They use {} and {} is left. More at the same time can fill the memory.", words::memory(memory), words::memory(world.free)),
        yes: "Show",
        always: false,
        lasting: true,
        keys: Vec::new(),
    })
}

fn left(world: &World, haste: i64) -> Option<Waste> {
    let time = 5 * MINUTE / haste;
    let g = world.groups.iter().find(|g| g.id == "work:0").filter(|g| there(world, &g.id, time))?;
    let old: Vec<_> = g.members.iter().filter(|m| now(world) - m.key.1 >= time).collect();
    let memory: u64 = old.iter().map(|m| m.memory).sum();
    if memory < 100 * MB {
        return None;
    }
    Some(Waste {
        why: Why::Left,
        key: "left".into(),
        name: "What ended chats left".into(),
        group: g.id.clone(),
        title: "Left over from a chat".into(),
        text: format!("{} still {} and {} {}. {}", words::count(old.len(), "program"), if old.len() == 1 { "runs" } else { "run" }, if old.len() == 1 { "uses" } else { "use" }, words::memory(memory), g.why),
        yes: "Quit",
        always: true,
        lasting: true,
        keys: old.iter().map(|m| m.key).collect(),
    })
}

fn back(world: &World, g: &Group, choices: &Choices, haste: i64) -> Option<Waste> {
    let again = choices.unwanted.contains(&g.id);
    if g.safe != Safe::Yes || spared(g) || !(again || UNWANTED.contains(&g.id.as_str())) {
        return None;
    }
    // What you opened yourself, or have open, is wanted.
    if !g.windows.is_empty() || !started_by_windows(g) || g.memory < 40 * MB || !there(world, &g.id, 2 * MINUTE / haste) {
        return None;
    }
    Some(Waste {
        why: Why::Back,
        key: format!("back:{}", g.id),
        name: g.name.clone(),
        group: g.id.clone(),
        title: format!("{} {}", g.name, if again { "came back" } else { "started by itself" }),
        text: format!("It uses {}. {}", words::memory(g.memory), g.why),
        yes: "Quit",
        always: true,
        lasting: true,
        keys: keys(g),
    })
}

pub fn started_by_windows(g: &Group) -> bool {
    g.by == "Windows" || g.by.starts_with("Windows,")
}

/// Chats that have waited for two hours.
#[derive(Default)]
struct Idle {
    count: usize,
    memory: u64,
    /// Theirs and their helpers'.
    keys: Vec<Key>,
    /// Since when the first of them waits.
    since: i64,
}

/// `sure` can look once more whether one still waits.
fn idle(world: &World, haste: i64, sure: impl Fn(Key) -> bool) -> Idle {
    let mut idle = Idle { since: i64::MAX, ..Default::default() };
    let Some(app) = world.groups.iter().find(|g| g.id == "claude") else { return idle };
    let since = now(world) - 2 * HOUR / haste;
    let is_chat = |label: &str| label.starts_with("Chat");
    // Only those the Claude app opened: it opens them again. One in a terminal would be gone from there.
    let hosts: HashSet<u32> = app.members.iter().filter(|m| !is_chat(&m.label) && !m.label.starts_with("File search")).map(|m| m.key.0).collect();
    for m in app.members.iter().filter(|m| is_chat(&m.label)) {
        let Some(chat) = world.chats.get(&m.key.0).filter(|c| c.created == m.key.1) else { continue };
        let Some(waiting) = chat.waiting.filter(|at| *at <= since) else { continue };
        if !world.parents.get(&m.key).is_some_and(|p| hosts.contains(p)) {
            continue;
        }
        let mut own: Vec<(Key, u64)> = vec![(m.key, m.memory)];
        let children = app.members.iter().filter(|c| c.key != m.key && world.parents.get(&c.key) == Some(&m.key.0));
        let work = world.groups.iter().find(|g| g.id == format!("work:{}:{}", m.key.0, m.key.1));
        // Something still runs for it: then it isn't really idle.
        if children.clone().any(|c| !c.label.starts_with("File search")) || work.is_some_and(|g| g.name != "Desktop Commander") {
            continue;
        }
        own.extend(children.map(|c| (c.key, c.memory)));
        own.extend(work.into_iter().flat_map(|g| &g.members).map(|c| (c.key, c.memory)));
        if !sure(m.key) {
            continue;
        }
        idle.count += 1;
        idle.since = idle.since.min(waiting);
        idle.memory += own.iter().map(|(_, m)| m).sum::<u64>();
        idle.keys.extend(own.into_iter().map(|(k, _)| k));
    }
    idle
}

fn chats(world: &World, haste: i64) -> Option<Waste> {
    let Idle { count, memory, keys, since } = idle(world, haste, |_| true);
    if count == 0 || !(memory >= 400 * MB && world.free < world.total / 2 || memory >= 3 * GB / 2) {
        return None;
    }
    let hours = ((now(world) - since) * haste / HOUR).max(2);
    let one = count == 1;
    Some(Waste {
        why: Why::Chats,
        key: "chats".into(),
        name: "Idle chats".into(),
        group: "claude".into(),
        title: if one { format!("A chat has been idle for {hours} hours") } else { format!("{count} chats are idle, one for {hours} hours") },
        text: format!("{} {}. What was said is saved. A timer set in {} would stop.", if one { "It holds" } else { "They hold" }, words::memory(memory), if one { "it" } else { "one" }),
        yes: if one { "Close It" } else { "Close Them" },
        always: true,
        lasting: true,
        keys,
    })
}

fn keys(g: &Group) -> Vec<Key> {
    g.members.iter().map(|m| m.key).collect()
}

/// Whether the app has the same name tomorrow. A command line is named by its process.
fn lasting(g: &Group) -> bool {
    !g.id.starts_with("tool:") && !is_work(g)
}

/// What of it may be closed now. Time has passed since the question: only what was there then and
/// is still what it was. This asks Windows and the chats' own files once more.
pub fn still(world: &World, waste: &Waste, haste: i64) -> Vec<Key> {
    let Some(g) = world.groups.iter().find(|g| g.id == waste.group) else { return Vec::new() };
    let mut keys: Vec<Key> = match waste.why {
        Why::Builds => Vec::new(),
        Why::Chats => {
            let since = now(world) - 2 * HOUR / haste;
            let waits = |(pid, created): Key| look::chat(pid, created).is_some_and(|c| c.waiting.is_some_and(|at| at <= since));
            // Not whether memory is short: that may have changed, the answer hasn't.
            let ready: HashSet<Key> = idle(world, haste, waits).keys.into_iter().collect();
            waste.keys.iter().filter(|k| ready.contains(k)).copied().collect()
        }
        Why::Left => waste.keys.iter().filter(|k| g.members.iter().any(|m| m.key == **k) && !wanted_by_chat(world, k.0)).copied().collect(),
        _ if g.safe == Safe::Never => Vec::new(),
        _ => waste.keys.iter().filter(|k| g.members.iter().any(|m| m.key == **k)).copied().collect(),
    };
    // Those that started the others first, so they can't start them again.
    keys.sort_by_key(|k| k.1);
    keys
}

/// Whether an open chat's mark is on it after all.
pub fn wanted_by_chat(world: &World, pid: u32) -> bool {
    sample::chat_of(pid).is_some_and(|mark| world.chats.values().any(|c| c.session == mark))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes = 1,
    Always = 2,
    Ignore = 3,
    /// Nobody answered.
    Gone = 4,
}

impl Answer {
    pub fn from(n: usize) -> Answer {
        [Answer::Yes, Answer::Always, Answer::Ignore].into_iter().find(|a| *a as usize == n).unwrap_or(Answer::Gone)
    }
}

/// What to do about what was found.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Ask(Waste),
    Quit(Waste),
}

/// Keeps the questions few.
pub struct Guard {
    pub haste: i64,
    /// Until when nothing is said about something.
    quiet: HashMap<String, i64>,
    /// When the next question may come at the earliest.
    next: i64,
}

impl Guard {
    pub fn new(haste: i64) -> Guard {
        Guard { haste: haste.max(1), quiet: HashMap::new(), next: 0 }
    }

    /// One thing at a time. `may_ask` is whether someone is there to answer.
    pub fn choose(&mut self, found: Vec<Waste>, choices: &Choices, may_ask: bool, now: i64) -> Option<Do> {
        self.quiet.retain(|_, until| *until > now);
        let open = |w: &&Waste| !self.quiet.contains_key(&w.key) && !choices.never.iter().any(|(k, _)| *k == w.key);
        if let Some(w) = found.iter().filter(open).find(|w| w.always && choices.always.iter().any(|(k, _)| *k == w.key)) {
            // What starts again at once isn't fought without end.
            self.quiet.insert(w.key.clone(), now + 30 * MINUTE / self.haste);
            return Some(Do::Quit(w.clone()));
        }
        if !may_ask || now < self.next {
            return None;
        }
        let w = found.iter().filter(open).find(|w| !choices.always.iter().any(|(k, _)| *k == w.key))?;
        self.next = now + 10 * MINUTE / self.haste;
        self.quiet.insert(w.key.clone(), now + 4 * HOUR / self.haste);
        Some(Do::Ask(w.clone()))
    }

    /// Nothing more about this while Activity runs: for what can't be remembered longer.
    pub fn never(&mut self, key: &str) {
        self.quiet.insert(key.to_string(), i64::MAX);
    }

    /// It was quit because you said so. If it comes back it may be asked about again, but not at
    /// once. If you said always, it only gets the time to end.
    pub fn done(&mut self, key: &str, always: bool, now: i64) {
        self.quiet.insert(key.to_string(), now + if always { 2 * MINUTE } else { HOUR } / self.haste);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds;
    use crate::look::Chat;
    use crate::model::{Member, Point, Track};
    use crate::windows_open::Window;

    /// A PC that was watched for `seconds`, with 32 GB of which `free` GB are free.
    fn pc(seconds: i64, free: u64) -> World {
        let mut w = World::default();
        (w.total, w.free) = (32 * GB, free * GB);
        w.points = (0..=seconds).map(|s| Point { at: T0 + s * SECOND, free: (free * GB) as f32, cpu: 5.0 }).collect();
        w
    }
    const T0: i64 = 100 * HOUR;

    fn add(w: &mut World, id: &str, members: &[(u32, &str, &str)], memory: impl Fn(i64) -> f32, cpu: impl Fn(i64) -> f32) {
        let known = kinds::known(if id.starts_with("work:") { "work" } else { id });
        let n = w.points.len() as i64;
        let track = Track { memory: (0..n).map(&memory).collect(), cpu: (0..n).map(&cpu).collect() };
        let now = *track.memory.back().unwrap() as u64;
        let members: Vec<Member> = members.iter().map(|(pid, exe, label)| Member { key: (*pid, T0 - 5 * HOUR), exe: (*exe).into(), label: (*label).into(), cpu: 0.0, memory: now / members.len() as u64 }).collect();
        w.groups.push(Group {
            id: id.into(), name: known.map_or("Something", |a| a.name).into(), about: String::new(), what: String::new(), by: "Windows, at 4:38 PM".into(), safe: known.map_or(Safe::Careful, |a| a.safe), why: known.map_or("Why.", |a| a.why).into(), icon: String::new(),
            members, windows: Vec::new(), cpu: 0.0, memory: now, steady_cpu: 0.0, steady_memory: 0.0,
        });
        w.tracks.insert(id.into(), track);
    }

    fn whys(w: &World) -> Vec<Why> {
        find(w, &Choices::default(), 1).iter().map(|w| w.why).collect()
    }

    fn window(front: bool) -> Vec<Window> {
        vec![Window { handle: 1, pid: 7, title: "x".into(), front }]
    }

    const FLAT: fn(i64) -> f32 = |_| (300 * MB) as f32;
    const IDLE: fn(i64) -> f32 = |_| 0.0;
    const HOT: fn(i64) -> f32 = |_| 80.0;

    #[test]
    fn a_background_app_that_never_rests_is_found() {
        let mut w = pc(400, 20);
        add(&mut w, r"c:\x\thing.exe", &[(7, "thing.exe", "thing")], FLAT, HOT);
        let found = find(&w, &Choices::default(), 1);
        assert_eq!(found[0].title, "Something kept the processor busy");
        assert!(found[0].text.starts_with("It has used about 80% of it in the background for 5 minutes."), "{}", found[0].text);
        assert!(!found[0].always, "nobody knows what it does");
        w.groups[0].windows = window(false);
        assert_eq!(whys(&w), [], "with a window it is in use");
    }

    #[test]
    fn a_short_or_broken_rush_is_no_waste() {
        let mut w = pc(200, 20);
        add(&mut w, "onedrive", &[(7, "OneDrive.exe", "")], FLAT, HOT);
        assert_eq!(whys(&w), [], "not watched for long enough");
        let mut w = pc(400, 20);
        add(&mut w, "onedrive", &[(7, "OneDrive.exe", "")], FLAT, |s| if s % 60 < 40 { 90.0 } else { 0.0 });
        assert_eq!(whys(&w), [], "it rests in between");
        let mut w = pc(400, 20);
        add(&mut w, "onedrive", &[(7, "OneDrive.exe", "")], FLAT, HOT);
        assert_eq!(whys(&w), [Why::Busy]);
        // The PC slept in the middle.
        w.points.iter_mut().take(300).for_each(|p| p.at -= HOUR);
        assert_eq!(whys(&w), []);
    }

    #[test]
    fn what_windows_needs_is_never_waste() {
        for id in ["windows", "security", "search", "windowsai", "claude", "activity", "touchpad", "officeupdate"] {
            let mut w = pc(1790, 1);
            add(&mut w, id, &[(7, "x.exe", "")], |s| (300 * MB) as f32 + s as f32 * MB as f32, HOT);
            assert_eq!(whys(&w), [], "{id}");
        }
    }

    #[test]
    fn the_work_of_a_working_chat_is_left_alone() {
        let id = format!("work:50:{}", T0 - 5 * HOUR);
        let mut w = pc(1790, 20);
        add(&mut w, &id, &[(7, "node.exe", "Node.js")], FLAT, HOT);
        assert_eq!(whys(&w), [], "nobody knows about its chat");
        w.chats.insert(50, Chat { name: "Build it".into(), created: T0 - 5 * HOUR, busy: true, ..Default::default() });
        assert_eq!(whys(&w), [], "its chat works");
        w.chats.get_mut(&50).unwrap().waiting = Some(T0);
        let found = find(&w, &Choices::default(), 1);
        assert_eq!(found[0].why, Why::Busy);
        assert!(found[0].text.contains("Your chat \u{201C}Build it\u{201D} started it and isn\u{2019}t working now."), "{}", found[0].text);
        assert!(!found[0].always && !found[0].lasting);
        let mut short = pc(900, 20);
        add(&mut short, &id, &[(7, "node.exe", "Node.js")], FLAT, HOT);
        short.chats = w.chats.clone();
        assert_eq!(whys(&short), [], "a long test gets more time");
    }

    #[test]
    fn memory_that_only_grows_is_found() {
        let leak = |s: i64| ((500 * MB) as f32) + s as f32 * 0.5 * MB as f32;
        let mut w = pc(1790, 20);
        add(&mut w, "spotify", &[(7, "Spotify.exe", "")], leak, IDLE);
        let found = find(&w, &Choices::default(), 1);
        assert_eq!(found[0].why, Why::Grows);
        assert!(found[0].text.contains(" to 1.4 GB in half an hour"), "{}", found[0].text);
        w.front.insert("spotify".into(), T0 + 1000 * SECOND);
        assert_eq!(whys(&w), [], "you used it");
        // It gives back what it took.
        let mut w = pc(1790, 20);
        add(&mut w, "spotify", &[(7, "Spotify.exe", "")], move |s| leak(s % 900) * 2.0, IDLE);
        assert_eq!(whys(&w), []);
        // It has only just been opened.
        let mut w = pc(1790, 20);
        add(&mut w, "spotify", &[(7, "Spotify.exe", "")], move |s| if s < 600 { 0.0 } else { leak(s) }, IDLE);
        assert_eq!(whys(&w), []);
    }

    #[test]
    fn many_builds_are_shown_only_when_memory_gets_tight() {
        let builds = |n: u32, free| {
            let mut w = pc(60, free);
            for i in 0..n {
                add(&mut w, &format!("work:{i}:9"), &[(100 + i, "cargo.exe", ""), (200 + i, "cargo.exe", ""), (300 + i, "rustc.exe", "")], |_| (3 * GB) as f32, HOT);
            }
            w
        };
        assert_eq!(whys(&builds(3, 20)), [], "there is enough");
        assert_eq!(whys(&builds(2, 12)), []);
        assert_eq!(whys(&builds(1, 1)), []);
        assert_eq!(whys(&builds(2, 5)), [Why::Builds]);
        let found = find(&builds(3, 12), &Choices::default(), 1);
        assert_eq!((found[0].title.as_str(), found[0].yes), ("3 Rust builds at once", "Show"));
        assert!(found[0].keys.is_empty() && !found[0].always, "it closes nothing");
        assert_eq!(found[0].text, "They use 9.0 GB and 12.0 GB is left. More at the same time can fill the memory.");
    }

    #[test]
    fn leftovers_are_found_after_a_while() {
        let mut w = pc(400, 20);
        add(&mut w, "work:0", &[(7, "node.exe", ""), (8, "node.exe", "")], FLAT, IDLE);
        w.groups[0].members[1].key.1 = T0 + 390 * SECOND;
        let found = find(&w, &Choices::default(), 1);
        assert_eq!((found[0].why, found[0].keys.len()), (Why::Left, 1), "the new one may still be placed");
        assert!(found[0].text.starts_with("1 program still runs and uses 150 MB."), "{}", found[0].text);
    }

    #[test]
    fn what_was_quit_and_came_back_is_found() {
        let mut w = pc(200, 25);
        add(&mut w, "widgets", &[(7, "WidgetBoard.exe", "")], |_| (85 * MB) as f32, IDLE);
        add(&mut w, "phonelink", &[(8, "PhoneExperienceHost.exe", "")], |_| (155 * MB) as f32, IDLE);
        let mut choices = Choices::default();
        assert_eq!(find(&w, &choices, 1).iter().map(|w| w.title.as_str()).collect::<Vec<_>>(), ["Widgets started by itself"], "Phone Link was never quit");
        choices.unwanted = vec!["phonelink".into(), "widgets".into(), "security".into()];
        assert_eq!(find(&w, &choices, 1).iter().map(|w| w.title.as_str()).collect::<Vec<_>>(), ["Widgets came back", "Phone Link came back"]);
        w.groups[1].by = "You, or Windows at sign-in, at 4:38 PM".into();
        w.groups[0].windows = window(true);
        assert_eq!(find(&w, &choices, 1), [], "opened by hand");
    }

    /// The Claude app with three chats: one waits since long ago, one works, one waits since a moment ago.
    fn claude(free: u64) -> World {
        let mut w = pc(100, free);
        let born = T0 - 5 * HOUR;
        add(&mut w, "claude", &[(1, "Claude.exe", "Page"), (50, "claude.exe", "Chat \u{201C}Old\u{201D}"), (51, "claude.exe", "Chat \u{201C}Busy\u{201D}, working"), (52, "claude.exe", "Chat \u{201C}New\u{201D}"), (60, "claude.exe", "File search for a chat")], |_| (2 * GB) as f32, IDLE);
        for (pid, parent) in [(50, 1), (51, 1), (52, 1), (60, 50)] {
            w.parents.insert((pid, born), parent);
        }
        w.chats.insert(50, Chat { name: "Old".into(), created: born, waiting: Some(T0 - 3 * HOUR), ..Default::default() });
        w.chats.insert(51, Chat { name: "Busy".into(), created: born, busy: true, ..Default::default() });
        w.chats.insert(52, Chat { name: "New".into(), created: born, waiting: Some(T0 - HOUR), ..Default::default() });
        w
    }

    #[test]
    fn only_chats_that_waited_for_hours_are_closed() {
        let w = claude(10);
        let found = find(&w, &Choices::default(), 1);
        assert_eq!(found[0].title, "A chat has been idle for 3 hours");
        assert_eq!(found[0].keys.iter().map(|k| k.0).collect::<Vec<_>>(), [50, 60], "with its search helper, and no other");
        assert_eq!(whys(&claude(20)), [], "there is plenty of memory");
        assert_eq!(idle(&claude(20), 1, |_| true).keys.len(), 2, "but closing them still works if memory came back after the question");
        assert_eq!(idle(&claude(10), 1, |_| false).keys.len(), 0, "it went on working since");
    }

    #[test]
    fn a_chat_with_something_running_or_in_a_terminal_is_not_idle() {
        let born = T0 - 5 * HOUR;
        let mut w = claude(10);
        let work = format!("work:50:{born}");
        add(&mut w, &work, &[(70, "node.exe", "Desktop Commander")], FLAT, IDLE);
        w.groups[1].name = "Desktop Commander".into();
        assert_eq!(find(&w, &Choices::default(), 1)[0].keys.iter().map(|k| k.0).collect::<Vec<_>>(), [50, 60, 70], "its helper goes with it");
        w.groups[1].name = "Commands".into();
        assert_eq!(whys(&w), [], "a command still runs for it");
        let mut w = claude(10);
        w.parents.insert((52, born), 50);
        assert_eq!(whys(&w), [], "it has a chat of its own at work");
        let mut w = claude(10);
        w.parents.insert((50, born), 999);
        assert_eq!(whys(&w), [], "it is in a terminal");
        let mut w = claude(10);
        w.chats.get_mut(&50).unwrap().created = 1;
        assert_eq!(whys(&w), [], "the file is about an older process");
    }

    #[test]
    fn closing_looks_once_more() {
        let mut w = pc(400, 20);
        add(&mut w, "onedrive", &[(7, "OneDrive.exe", ""), (8, "FileCoAuth.exe", "")], FLAT, HOT);
        let found = find(&w, &Choices::default(), 1).remove(0);
        w.groups[0].members.remove(0);
        w.groups[0].members.push(Member { key: (9, T0), exe: "OneDrive.exe".into(), label: String::new(), cpu: 0.0, memory: 0 });
        assert_eq!(still(&w, &found, 1), [(8, T0 - 5 * HOUR)], "not what started since");
        w.groups[0].safe = Safe::Never;
        assert_eq!(still(&w, &found, 1), []);
        // No file says that this made-up chat still waits, so it stays.
        let w = claude(10);
        let found = find(&w, &Choices::default(), 1).remove(0);
        assert_eq!(still(&w, &found, 1), []);
    }

    fn waste(key: &str) -> Waste {
        Waste { why: Why::Back, key: key.into(), name: key.into(), group: key.into(), title: String::new(), text: String::new(), yes: "Quit", always: true, lasting: true, keys: vec![(7, 1)] }
    }

    #[test]
    fn questions_stay_few() {
        let mut guard = Guard::new(1);
        let none = Choices::default();
        let both = || vec![waste("a"), waste("b")];
        assert_eq!(guard.choose(both(), &none, false, T0), None, "nobody is there");
        assert_eq!(guard.choose(both(), &none, true, T0), Some(Do::Ask(waste("a"))));
        assert_eq!(guard.choose(both(), &none, true, T0 + 9 * MINUTE), None);
        assert_eq!(guard.choose(both(), &none, true, T0 + 10 * MINUTE), Some(Do::Ask(waste("b"))));
        assert_eq!(guard.choose(both(), &none, true, T0 + 60 * MINUTE), None, "both were asked about");
        assert_eq!(guard.choose(both(), &none, true, T0 + 4 * HOUR), Some(Do::Ask(waste("a"))));
        guard.never("b");
        assert_eq!(guard.choose(vec![waste("b")], &none, true, T0 + 900 * HOUR), None);
    }

    #[test]
    fn choices_are_kept_to() {
        let mut guard = Guard::new(1);
        let choices = Choices { always: vec![("a".into(), "A".into())], never: vec![("b".into(), "B".into())], ..Default::default() };
        let found = || vec![waste("b"), waste("a")];
        assert_eq!(guard.choose(found(), &choices, false, T0), Some(Do::Quit(waste("a"))), "also when nobody is there");
        assert_eq!(guard.choose(found(), &choices, true, T0 + MINUTE), None, "not again at once, and no question instead");
        assert_eq!(guard.choose(found(), &choices, true, T0 + 31 * MINUTE), Some(Do::Quit(waste("a"))));
        guard.done("a", true, T0 + 40 * MINUTE);
        assert_eq!(guard.choose(found(), &choices, true, T0 + 41 * MINUTE), None);
        assert_eq!(guard.choose(found(), &choices, true, T0 + 43 * MINUTE), Some(Do::Quit(waste("a"))), "always means that it can't come back for an hour");
        guard.done("a", false, T0 + 80 * MINUTE);
        assert_eq!(guard.choose(vec![waste("a")], &Choices::default(), true, T0 + 120 * MINUTE), None);
        // What can lose something is never closed unasked, whatever the settings file says.
        let careful = Waste { always: false, ..waste("a") };
        assert_eq!(guard.choose(vec![careful], &choices, true, T0 + 190 * MINUTE), None);
    }
}
