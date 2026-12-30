//! What the PC is doing: apps with their numbers now, and what they were over the last half hour.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::kinds::{self, Place, Safe, Seen};
use crate::look::{Chat, First, Look, Looker};
use crate::sample::{self, Details, Key, Process};
use crate::windows_open::Window;
use crate::words;

const SECOND: i64 = 10_000_000;
/// How far back the timeline goes, in points of one second each.
pub const KEPT: usize = 1800;

/// One program inside an app.
#[derive(Clone, Debug)]
pub struct Member {
    pub key: Key,
    pub exe: String,
    pub label: String,
    pub cpu: f32,
    pub memory: u64,
}

/// An app with everything it runs.
#[derive(Clone, Debug)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub about: String,
    pub what: String,
    pub by: String,
    pub safe: Safe,
    pub why: String,
    /// The program whose icon stands for it.
    pub icon: String,
    pub members: Vec<Member>,
    pub windows: Vec<Window>,
    pub cpu: f32,
    pub memory: u64,
    /// The same, evened out over some seconds, to sort by.
    pub steady_cpu: f32,
    pub steady_memory: f32,
}

/// What one app used, a number for each point of the timeline.
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub memory: VecDeque<f32>,
    pub cpu: VecDeque<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub at: i64,
    /// Bytes.
    pub free: f32,
    pub cpu: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Low,
    Opened,
    Closed,
    Flash,
    /// Closed by Activity, because you said so.
    Quit,
}

/// Something worth pointing at on the timeline.
#[derive(Clone, Debug)]
pub struct Event {
    pub at: i64,
    pub kind: What,
    /// A few words for its button.
    pub short: String,
    pub title: String,
    pub what: String,
    pub by: String,
}

#[derive(Default)]
pub struct World {
    pub groups: Vec<Group>,
    pub total: u64,
    pub free: u64,
    pub cpu: f32,
    pub points: VecDeque<Point>,
    pub tracks: HashMap<String, Track>,
    /// Apps that have closed but are still on the timeline.
    pub gone: HashMap<String, Group>,
    pub events: VecDeque<Event>,
    looker: Looker,
    known: HashMap<Key, (Details, Place)>,
    before: HashMap<Key, i64>,
    before_all: (u64, u64),
    before_at: i64,
    pub chats: HashMap<u32, Chat>,
    /// The number of what started each process.
    pub parents: HashMap<Key, u32>,
    /// When an app was last the one in front.
    pub front: HashMap<String, i64>,
    low: bool,
    looks: u64,
    /// Apps seen lately: since when, the most memory they had, and when they were last there.
    seen: HashMap<String, (i64, u64, i64)>,
}

impl World {
    /// Looks at the PC and adds a point to the timeline.
    pub fn tick(&mut self) {
        let look = self.looker.look();
        self.take(look);
    }

    /// Adds what was seen to the timeline.
    pub fn take(&mut self, look: Look) {
        let Look { all, windows, memory, processor, at: now, new, chats } = look;
        if let Some(chats) = chats {
            self.chats = chats;
        }
        self.learn(&all, new);
        let passed = (now - self.before_at).max(1) as f32;
        let first = self.before_at == 0;
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        let (idle, whole) = (processor.0.saturating_sub(self.before_all.0), processor.1.saturating_sub(self.before_all.1));
        self.cpu = if first || whole == 0 { 0.0 } else { (100.0 * (1.0 - idle as f32 / whole as f32)).clamp(0.0, 100.0) };
        self.before_all = processor;
        self.total = memory.total;
        self.free = memory.free;

        let mut by_place: HashMap<Place, Vec<(&Process, Member)>> = HashMap::new();
        for p in &all {
            if p.pid == 0 {
                continue;
            }
            let Some((details, place)) = self.known.get(&p.key()) else { continue };
            let used = match self.before.get(&p.key()) {
                Some(before) => p.cpu - before,
                // New since the last look: all it used, it used since then.
                None if !first => p.cpu,
                None => 0,
            };
            let cpu = if first { 0.0 } else { (used.max(0) as f32 / passed / cores * 100.0).min(100.0) };
            // What the AI models hold counts as shared with the graphics chip, not as their own.
            let memory = if p.exe.to_lowercase().starts_with("workloadssessionhost") { p.working } else { p.private };
            let label = kinds::part(&p.exe, details);
            by_place.entry(place.clone()).or_default().push((p, Member { key: p.key(), exe: p.exe.clone(), label, cpu, memory }));
        }
        self.before = all.iter().map(|p| (p.key(), p.cpu)).collect();
        self.before_at = now;
        self.parents = all.iter().map(|p| (p.key(), p.parent)).collect();

        let numbers: HashMap<u32, &Process> = all.iter().map(|p| (p.pid, p)).collect();
        let old: HashMap<String, (f32, f32)> = self.groups.iter().map(|g| (g.id.clone(), (g.steady_cpu, g.steady_memory))).collect();
        let mut groups: Vec<Group> = by_place.into_iter().map(|(place, members)| self.group(place, members, &windows, &numbers, now)).collect();

        // What is in use but belongs to no single program: files kept ready, drivers, shared parts.
        let counted: u64 = groups.iter().map(|g| g.memory).sum();
        let shared = (memory.total - memory.free.min(memory.total)).saturating_sub(counted);
        if let Some(rest) = groups.iter_mut().find(|g| g.id == "windows") {
            rest.memory += shared;
            rest.members.push(Member { key: (0, 0), exe: String::new(), label: "Shared memory and drivers".into(), cpu: 0.0, memory: shared });
        }
        for g in &mut groups {
            g.members.sort_by(|a, b| b.memory.cmp(&a.memory).then(a.key.cmp(&b.key)));
            let (cpu, memory) = old.get(&g.id).copied().unwrap_or((g.cpu, g.memory as f32));
            g.steady_cpu = cpu + (g.cpu - cpu) * 0.3;
            g.steady_memory = memory + (g.memory as f32 - memory) * 0.3;
        }
        for g in &self.groups {
            if !groups.iter().any(|n| n.id == g.id) {
                self.gone.insert(g.id.clone(), g.clone());
            }
        }
        for g in &groups {
            self.gone.remove(&g.id);
            if g.windows.iter().any(|w| w.front) {
                self.front.insert(g.id.clone(), now);
            }
        }
        self.groups = groups;
        self.remember(now);
        self.notice(now);
    }

    /// Places processes that are new, and forgets those that have ended.
    fn learn(&mut self, all: &[Process], mut new: HashMap<Key, First>) {
        let there: HashSet<Key> = all.iter().map(|p| p.key()).collect();
        self.known.retain(|key, _| there.contains(key));
        new.retain(|key, _| !self.known.contains_key(key));
        if new.is_empty() {
            return;
        }
        let nothing = Details::default();
        let seen: HashMap<u32, Seen> = all.iter().map(|p| (p.pid, Seen { process: p, details: self.known.get(&p.key()).map(|(d, _)| d).or_else(|| new.get(&p.key()).map(|f| &f.details)).unwrap_or(&nothing) })).collect();
        let mut placed = Vec::with_capacity(new.len());
        for p in all.iter().filter(|p| new.contains_key(&p.key())) {
            let first = &new[&p.key()];
            let mut place = kinds::place(p.pid, &seen);
            // What started it has ended already. Then its mark tells which chat it is for.
            if let Some(mark) = first.mark.as_ref().filter(|_| kinds::unsure(p, &first.details, &place)) {
                place = Place::Work(self.chats.iter().find(|(_, c)| c.session == *mark).map_or((0, 0), |(pid, c)| (*pid, c.created)));
            }
            placed.push((p.key(), place));
        }
        drop(seen);
        for (key, place) in placed {
            // Kept from now on: when what started it ends, this can not be found out again.
            self.known.insert(key, (new.remove(&key).unwrap().details, place));
        }
    }

    /// Lets tests give what would be asked from Windows.
    #[cfg(test)]
    pub fn teach(&mut self, given: Vec<(Process, Details)>) {
        let seen: HashMap<u32, Seen> = given.iter().map(|(process, details)| (process.pid, Seen { process, details })).collect();
        self.known = given.iter().map(|(p, d)| (p.key(), (d.clone(), kinds::place(p.pid, &seen)))).collect();
    }

    fn group(&self, place: Place, members: Vec<(&Process, Member)>, windows: &[Window], numbers: &HashMap<u32, &Process>, now: i64) -> Group {
        let (cpu, memory) = members.iter().fold((0.0, 0), |(c, m), (_, x)| (c + x.cpu, m + x.memory));
        let pids: HashSet<u32> = members.iter().map(|(p, _)| p.pid).collect();
        let windows: Vec<Window> = windows.iter().filter(|w| pids.contains(&w.pid)).cloned().collect();
        // The one that started the others: started by something outside of the app, and the oldest of those.
        let root = members.iter().map(|(p, _)| *p).filter(|p| !pids.contains(&p.parent)).min_by_key(|p| p.created).unwrap_or(members[0].0);
        let details = |p: &Process| self.known.get(&p.key()).map(|(d, _)| d.clone()).unwrap_or_default();
        let app = match &place {
            Place::Known(id) => kinds::known(id),
            Place::Work(_) => Some(&kinds::WORK),
            Place::Other(_) => None,
        };
        let mut group = Group {
            id: match &place {
                Place::Known(id) => id.to_string(),
                Place::Work((0, _)) => "work:0".into(),
                // With its start: the number alone can go to another chat later.
                Place::Work((pid, created)) => format!("work:{pid}:{created}"),
                Place::Other(path) => path.clone(),
            },
            name: app.map(|a| a.name.to_string()).unwrap_or_else(|| kinds::name_of(&root.exe, &details(root))),
            about: String::new(),
            what: app.map(|a| a.what.to_string()).unwrap_or_default(),
            by: self.starter(root, numbers, now),
            safe: app.map_or(Safe::Careful, |a| a.safe),
            why: app.map(|a| a.why.to_string()).unwrap_or_default(),
            icon: self.icon(&members, root),
            members: members.into_iter().map(|(_, m)| m).collect(),
            windows,
            cpu,
            memory,
            steady_cpu: 0.0,
            steady_memory: 0.0,
        };
        match &place {
            Place::Work(chat) => self.describe_work(*chat, &mut group),
            Place::Known("claude") => {
                let chats = group.members.iter().filter(|m| m.label == "Chat").count();
                let busy = group.members.iter().filter(|m| m.label == "Chat" && self.chats.get(&m.key.0).is_some_and(|c| c.busy)).count();
                for m in &mut group.members {
                    if m.label == "Chat" && let Some(chat) = self.chats.get(&m.key.0) && !chat.name.is_empty() {
                        m.label = format!("Chat \u{201C}{}\u{201D}{}", chat.name, if chat.busy { ", working" } else { "" });
                    }
                }
                group.about = match (chats, busy) {
                    (0, _) => "No chats loaded".into(),
                    (n, 0) => format!("{} loaded, none working", words::count(n, "chat")),
                    (n, b) => format!("{} loaded, {b} working", words::count(n, "chat")),
                };
                // One that doesn't say what it does may be working.
                let all_known = group.members.iter().filter(|m| m.label.starts_with("Chat")).all(|m| self.chats.contains_key(&m.key.0));
                if busy == 0 && all_known {
                    group.safe = Safe::Yes;
                    group.why = "No chat is working now. What was said is saved.".into();
                }
            }
            Place::Known("windows") => {
                group.about = format!("Services, drivers and {}", words::count(group.members.len(), "program"));
                group.by = "Windows".into();
            }
            Place::Known(_) => group.about = shown(&group),
            Place::Other(_) => {
                group.about = shown(&group);
                let more = details(root);
                let maker = if more.company.is_empty() { String::new() } else { format!(" It is made by {}.", more.company.trim_end_matches('.')) };
                group.what = format!("A program on this PC.{maker}");
                let part_of_windows = more.path.to_lowercase().starts_with(r"c:\windows\");
                if part_of_windows {
                    group.what = "A part of Windows.".into();
                }
                let tool = kinds::is_tool(&root.exe);
                if let Some(host) = kinds::web_host(&root.exe, &more.command) {
                    group.name = format!("Web pages in {}", if host.is_empty() { "an app" } else { host.trim_end_matches(".exe") });
                    group.what = "Pages that another app shows with Windows\u{2019} built-in browser.".into();
                }
                if tool {
                    group.what = "A command line or a script.".into();
                }
                (group.safe, group.why) = if tool {
                    (Safe::Careful, "What it is doing stops.".into())
                } else if part_of_windows && group.windows.is_empty() {
                    (Safe::Never, "Windows may need it.".into())
                } else if group.windows.is_empty() {
                    (Safe::Careful, "It has no window open, but it may be doing something in the background.".into())
                } else {
                    (Safe::Careful, "It can ask about changes you haven't saved.".into())
                };
            }
        }
        group
    }

    fn chat(&self, key: Key) -> Option<&Chat> {
        self.chats.get(&key.0).filter(|c| c.created == key.1 && !c.name.is_empty())
    }

    /// The chat that a group of work is for, if it is open.
    pub fn chat_of_work(&self, id: &str) -> Option<&Chat> {
        let (pid, created) = id.strip_prefix("work:")?.split_once(':')?;
        self.chats.get(&pid.parse().ok()?).filter(|c| created.parse() == Ok(c.created))
    }

    fn describe_work(&self, chat: Key, group: &mut Group) {
        let has = |names: &[&str]| group.members.iter().any(|m| names.contains(&m.exe.to_lowercase().as_str()));
        let builds = group.members.iter().filter(|m| m.exe.eq_ignore_ascii_case("rustc.exe")).count();
        // Each build shows twice: the small program that picks a Rust version, and Rust itself.
        let runs = group.members.iter().filter(|m| m.exe.eq_ignore_ascii_case("cargo.exe")).count().div_ceil(2);
        group.name = if runs > 1 {
            format!("{runs} Rust builds")
        } else if runs == 1 || builds > 0 {
            "Rust build".into()
        } else if has(&["cl.exe", "link.exe", "csc.exe", "clang-cl.exe"]) {
            "Build".into()
        } else if group.members.iter().any(|m| m.label == "Desktop Commander") && group.members.iter().all(|m| m.label == "Desktop Commander" || ["cmd.exe", "conhost.exe"].contains(&m.exe.to_lowercase().as_str())) {
            "Desktop Commander".into()
        } else if has(&["node.exe", "python.exe"]) {
            "Scripts and tests".into()
        } else {
            "Commands".into()
        };
        match self.chat(chat).map(|c| c.name.as_str()) {
            Some(name) => {
                group.about = format!("For your chat \u{201C}{name}\u{201D}");
                group.by = format!("Your chat \u{201C}{name}\u{201D}");
            }
            None if chat.0 == 0 => {
                group.about = "Left by a chat that has ended".into();
                group.by = "A Claude chat that has ended".into();
                group.why = "The chat that wanted it has ended.".into();
                group.safe = Safe::Yes;
            }
            None => {
                group.about = "For a Claude chat".into();
                group.by = "A Claude chat".into();
            }
        }
        if runs > 0 || builds > 0 {
            group.what = "Turns code into a program and tests it. The memory comes back when it is done.".into();
        }
    }

    fn starter(&self, root: &Process, numbers: &HashMap<u32, &Process>, now: i64) -> String {
        let when = if root.created > 0 { format!(", {}", words::when(root.created, now)) } else { String::new() };
        let parent = numbers.get(&root.parent).filter(|p| p.created <= root.created);
        let who = match parent.map(|p| p.exe.to_lowercase()).as_deref() {
            Some("explorer.exe") => "You, or Windows at sign-in",
            Some("macbar.exe" | "limani.exe") => "You, from the Dock",
            Some("offhand-key.exe") => "You, with Alt + Copilot",
            Some("services.exe" | "svchost.exe" | "wininit.exe" | "winlogon.exe" | "sihost.exe" | "taskhostw.exe" | "system" | "smss.exe") => "Windows",
            Some(_) => {
                let parent = parent.unwrap();
                let name = match self.known.get(&parent.key()) {
                    Some((_, Place::Known(id))) => kinds::known(id).map_or("Windows", |a| if a.id == "windows" { "Windows" } else { a.name }).to_string(),
                    Some((d, _)) => kinds::name_of(&parent.exe, d),
                    None => kinds::name_of(&parent.exe, &Details::default()),
                };
                return format!("{name}{when}");
            }
            None => "A program that has ended",
        };
        format!("{who}{when}")
    }

    /// The program file with the app's own icon: not a helper's.
    fn icon(&self, members: &[(&Process, Member)], root: &Process) -> String {
        let path = |p: &Process| self.known.get(&p.key()).map(|(d, _)| d.path.clone()).unwrap_or_default();
        let plain = ["cmd.exe", "conhost.exe", "bash.exe", "node.exe", "powershell.exe"];
        if plain.contains(&root.exe.to_lowercase().as_str()) && let Some((p, _)) = members.iter().find(|(p, _)| !plain.contains(&p.exe.to_lowercase().as_str()) && !path(p).is_empty()) {
            return path(p);
        }
        path(root)
    }

    fn remember(&mut self, now: i64) {
        let point = Point { at: now, free: self.free as f32, cpu: self.cpu };
        self.points.push_back(point);
        let len = self.points.len();
        for g in &self.groups {
            let track = self.tracks.entry(g.id.clone()).or_default();
            // It wasn't there before: nothing was used until now.
            while track.memory.len() + 1 < len {
                track.memory.push_back(0.0);
                track.cpu.push_back(0.0);
            }
            track.memory.push_back(g.memory as f32);
            track.cpu.push_back(g.cpu);
        }
        for track in self.tracks.values_mut() {
            while track.memory.len() < len {
                track.memory.push_back(0.0);
                track.cpu.push_back(0.0);
            }
        }
        if len > KEPT {
            self.points.pop_front();
            for track in self.tracks.values_mut() {
                track.memory.pop_front();
                track.cpu.pop_front();
            }
        }
        // Counted by looks: once the timeline is full its length stays the same.
        self.looks += 1;
        if self.looks % 60 == 0 {
            // What closed and has left the timeline is forgotten.
            let live: HashSet<&String> = self.groups.iter().map(|g| &g.id).collect();
            self.tracks.retain(|id, track| live.contains(id) || track.memory.iter().any(|m| *m > 0.0));
            let tracks = &self.tracks;
            self.gone.retain(|id, _| tracks.contains_key(id));
            self.front.retain(|id, _| tracks.contains_key(id));
        }
        if let Some(from) = self.points.front().map(|p| p.at) {
            self.events.retain(|e| e.at >= from);
        }
    }

    fn notice(&mut self, now: i64) {
        const BIG: u64 = 300 << 20;
        let low_below = (self.total / 20).min(3 << 30);
        if !self.low && self.free < low_below {
            self.low = true;
            let top = self.groups.iter().filter(|g| g.id != "windows").max_by_key(|g| g.memory);
            let (name, used, by) = top.map_or(("Windows".into(), 0, String::new()), |g| (g.name.clone(), g.memory, g.by.clone()));
            self.add(Event { at: now, kind: What::Low, short: "Memory almost full".into(), title: format!("Only {} was free", words::memory(self.free)), what: format!("{name} used the most: {}.", words::memory(used)), by });
        } else if self.low && self.free > low_below * 2 {
            self.low = false;
        }
        let beginning = self.points.len() <= 2;
        let mut found = Vec::new();
        for g in &self.groups {
            match self.seen.get_mut(&g.id) {
                Some((since, most, last)) => {
                    let was = *most;
                    *most = g.memory.max(was);
                    *last = now;
                    // Told once it has grown to something, not for every small helper.
                    if was < BIG && *most >= BIG && *since > 0 && now - *since < 60 * SECOND {
                        found.push(Event { at: *since, kind: What::Opened, short: format!("{} opened", g.name), title: format!("{} opened", g.name), what: g.about.clone(), by: g.by.clone() });
                    }
                }
                None => {
                    self.seen.insert(g.id.clone(), (if beginning { 0 } else { now }, g.memory, now));
                }
            }
        }
        let mut ended = Vec::new();
        for (id, (_, most, last)) in &self.seen {
            if now - *last > 2 * SECOND {
                ended.push(id.clone());
                if *most >= BIG && let Some(g) = self.gone.get(id) {
                    let work = id.starts_with("work:");
                    let word = if work { "finished" } else { "closed" };
                    found.push(Event { at: *last, kind: What::Closed, short: format!("{} {word}", g.name), title: format!("{} {word}", g.name), what: format!("It used up to {}.", words::memory(*most)), by: g.by.clone() });
                }
            }
        }
        for id in ended {
            self.seen.remove(&id);
        }
        for event in found {
            self.add(event);
        }
    }

    pub fn add(&mut self, mut event: Event) {
        // Its time is also its name, so no two have the same.
        while self.events.iter().any(|e| e.at == event.at) {
            event.at -= 1;
        }
        let place = self.events.iter().position(|e| e.at > event.at).unwrap_or(self.events.len());
        self.events.insert(place, event);
        if self.events.len() > 60 {
            self.events.pop_front();
        }
    }

    /// Whether an app has only just started. Many commands are gone again a moment later.
    pub fn is_fresh(&self, id: &str) -> bool {
        self.seen.get(id).is_some_and(|(since, _, last)| *since > 0 && last - since < 3 * SECOND)
    }

    /// The point of the timeline nearest to a moment.
    pub fn index_at(&self, at: i64) -> usize {
        self.points.partition_point(|p| p.at < at).min(self.points.len().saturating_sub(1))
    }

    /// The app with this name on the timeline, open or closed.
    pub fn find(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id).or_else(|| self.gone.get(id))
    }

    /// Who opened a window with a command line in it. Asked while it is there: a moment later
    /// the program may be gone. `owner` is the process that the window belongs to.
    pub fn opener(&mut self, all: &[Process], owner: u32) -> String {
        let new = all.iter().filter(|p| !self.known.contains_key(&p.key())).map(|p| (p.key(), First { details: sample::details(p.pid, &mut HashMap::new()), mark: sample::chat_of(p.pid) })).collect();
        self.learn(all, new);
        // Terminal shows windows for others. Then it is the newest command that wanted one.
        let shows = |p: &Process| ["windowsterminal.exe", "openconsole.exe", "conhost.exe"].contains(&p.exe.to_lowercase().as_str());
        let direct = all.iter().find(|p| p.pid == owner).filter(|p| !shows(p));
        let now = all.iter().map(|p| p.created).max().unwrap_or(0);
        let newest = || all.iter().filter(|p| !shows(p) && now - p.created < 3 * SECOND && all.iter().any(|c| c.parent == p.pid && c.exe.eq_ignore_ascii_case("conhost.exe") && c.created >= p.created)).max_by_key(|p| p.created);
        let Some(p) = direct.or_else(newest) else { return "A program that has ended".into() };
        match self.known.get(&p.key()).map(|(d, place)| (d, place.clone())) {
            Some((_, Place::Work((0, _)))) => "A Claude chat that has ended".into(),
            Some((_, Place::Work(chat))) => match self.chat(chat).map(|c| c.name.as_str()) {
                Some(name) => format!("Your chat \u{201C}{name}\u{201D}"),
                None => "A Claude chat".into(),
            },
            Some((_, Place::Known(id))) => kinds::known(id).map_or("Windows", |a| a.name).into(),
            Some((d, Place::Other(_))) => kinds::name_of(&p.exe, d),
            None => "A program that has ended".into(),
        }
    }

    /// A window that was there for a moment only. `by` is what opened it.
    pub fn flashed(&mut self, title: &str, by: String, at: i64) {
        // Several in a row are one thing to know.
        if let Some(e) = self.events.back_mut().filter(|e| e.kind == What::Flash && at - e.at < 10 * SECOND) {
            let times = e.short.split(' ').next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(1) + 1;
            e.short = format!("{times} windows flashed");
            e.title = format!("{times} windows opened and closed");
            return;
        }
        let named = if title.trim().is_empty() { "It had no title.".to_string() } else { format!("Its title was \u{201C}{}\u{201D}.", title.trim()) };
        self.add(Event { at, kind: What::Flash, short: "Window flashed".into(), title: "A window opened and closed".into(), what: format!("It was there for less than two seconds. {named}"), by });
    }
}

/// What an app shows on the screen, in one line.
fn shown(group: &Group) -> String {
    let main = group.windows.iter().max_by_key(|w| w.front);
    match (group.windows.len(), main) {
        (0, _) => "In the background".into(),
        (1, Some(w)) => clean(&w.title, &group.name),
        (n, _) => words::count(n, "window"),
    }
}

/// A window's title without the app's own name at its end.
fn clean(title: &str, name: &str) -> String {
    for dash in [" - ", " \u{2014} ", " \u{2013} "] {
        if let Some((start, end)) = title.rsplit_once(dash) && end.to_lowercase().contains(&name.to_lowercase()) && !start.trim().is_empty() {
            return start.trim().to_string();
        }
    }
    if title.eq_ignore_ascii_case(name) || title.trim().is_empty() { "1 window open".into() } else { title.trim().to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::Memory;

    const G: u64 = 1 << 30;

    fn world() -> (World, Vec<Process>) {
        let given = kinds::tests::night();
        let all: Vec<Process> = given.iter().map(|(p, _)| p.clone()).collect();
        let mut w = World::default();
        w.teach(given);
        (w, all)
    }

    /// One look per second. `change` says what is different from the start.
    fn step(w: &mut World, all: &[Process], free: u64, second: i64) {
        w.take(Look { all: all.to_vec(), memory: Memory { total: 32 * G, free }, processor: (second as u64 * 50, second as u64 * 100), at: (1000 + second) * SECOND, ..Default::default() });
    }

    #[test]
    fn a_mark_finds_the_chat_when_the_starter_is_gone() {
        let (mut w, mut all) = world();
        w.chats.insert(29664, Chat { name: "Build it".into(), session: "abc".into(), busy: true, created: 30, waiting: None });
        let orphan = |pid: u32| Process { pid, parent: 88888, exe: "rustc.exe".into(), created: 500, private: 1 << 30, ..Default::default() };
        all.extend([orphan(901), orphan(902), orphan(903)]);
        let first = |mark: Option<&str>| First { mark: mark.map(String::from), ..Default::default() };
        let new = HashMap::from([((901, 500), first(Some("abc"))), ((902, 500), first(Some("closed since"))), ((903, 500), first(None))]);
        w.take(Look { all, new, memory: Memory { total: 32 * G, free: G }, at: SECOND, ..Default::default() });
        let of = |pid: u32| w.groups.iter().find(|g| g.members.iter().any(|m| m.key.0 == pid)).unwrap();
        assert_eq!(of(901).about, "For your chat \u{201C}Build it\u{201D}");
        assert_eq!(of(902).id, "work:0");
        assert!(!of(903).id.starts_with("work:"), "nothing says that it is a chat's");
    }

    #[test]
    fn all_memory_in_use_is_told() {
        let (mut w, all) = world();
        step(&mut w, &all, 12 * G, 1);
        let sum: u64 = w.groups.iter().map(|g| g.memory).sum();
        assert_eq!(sum, 20 * G, "the parts are the whole");
        assert_eq!(w.groups.iter().map(|g| g.members.len()).sum::<usize>(), all.len() + 1, "nobody is missing");
    }

    #[test]
    fn processor_use_is_a_share_of_the_whole_pc() {
        let (mut w, mut all) = world();
        step(&mut w, &all, 12 * G, 1);
        assert!(w.groups.iter().all(|g| g.cpu == 0.0), "one look alone says nothing");
        let cores = std::thread::available_parallelism().unwrap().get() as i64;
        all.iter_mut().find(|p| p.pid == 102).unwrap().cpu = SECOND * cores / 4;
        step(&mut w, &all, 12 * G, 2);
        let build = w.groups.iter().find(|g| g.id == "work:29664:30").unwrap();
        assert!((build.cpu - 25.0).abs() < 0.1, "{}", build.cpu);
        assert_eq!(w.cpu, 50.0);
        assert_eq!(build.name, "Rust build");
    }

    #[test]
    fn a_process_that_ended_takes_nothing_away() {
        let (mut w, mut all) = world();
        all.iter_mut().find(|p| p.pid == 102).unwrap().cpu = 900 * SECOND;
        step(&mut w, &all, 12 * G, 1);
        // The same number, but another process that has used almost nothing.
        let p = all.iter_mut().find(|p| p.pid == 102).unwrap();
        p.cpu = 0;
        step(&mut w, &all, 12 * G, 2);
        assert!(w.groups.iter().all(|g| g.cpu >= 0.0));
    }

    #[test]
    fn the_timeline_keeps_every_app_in_step() {
        let (mut w, all) = world();
        for s in 1..=(KEPT as i64 + 50) {
            // Chrome is there for the middle part only.
            let some: Vec<Process> = all.iter().filter(|p| p.exe != "chrome.exe" || (100..400).contains(&s)).cloned().collect();
            let known = kinds::tests::night();
            w.teach(known);
            step(&mut w, &some, 12 * G, s);
            assert!(w.tracks.values().all(|t| t.memory.len() == w.points.len() && t.cpu.len() == w.points.len()), "second {s}");
        }
        assert_eq!(w.points.len(), KEPT);
        let chrome = &w.tracks["chrome"];
        let i = w.index_at((1000 + 200) * SECOND);
        assert!(chrome.memory[i] > 0.0 && chrome.memory[w.index_at((1000 + 500) * SECOND)] == 0.0);
        assert_eq!(w.find("chrome").unwrap().name, "Chrome", "still known after it closed");
        for s in 1..=KEPT as i64 {
            let some: Vec<Process> = all.iter().filter(|p| p.exe != "chrome.exe").cloned().collect();
            w.teach(kinds::tests::night());
            step(&mut w, &some, 12 * G, KEPT as i64 + 50 + s);
        }
        assert!(!w.tracks.contains_key("chrome") && w.find("chrome").is_none(), "forgotten when it leaves the timeline");
    }

    #[test]
    fn a_helper_never_gives_its_name_to_other_work() {
        let name = |parts: &[(&str, &str)]| {
            let mut g = Group { id: String::new(), name: String::new(), about: String::new(), what: String::new(), by: String::new(), safe: Safe::Careful, why: String::new(), icon: String::new(), members: Vec::new(), windows: Vec::new(), cpu: 0.0, memory: 0, steady_cpu: 0.0, steady_memory: 0.0 };
            g.members = parts.iter().map(|(exe, label)| Member { key: (9, 9), exe: (*exe).into(), label: (*label).into(), cpu: 0.0, memory: 0 }).collect();
            World::default().describe_work((9, 9), &mut g);
            g.name
        };
        let helper = [("node.exe", "Desktop Commander"), ("cmd.exe", "Commands"), ("conhost.exe", "Command window")];
        assert_eq!(name(&helper), "Desktop Commander");
        for busy in [("bash.exe", "Commands"), ("powershell.exe", "Commands"), ("node.exe", "Node.js"), ("test.exe", "test")] {
            assert_ne!(name(&[&helper[..], &[busy]].concat()), "Desktop Commander", "{busy:?} is work");
        }
    }

    #[test]
    fn events_of_one_moment_stay_apart() {
        let mut w = World::default();
        for short in ["a", "b", "c"] {
            w.add(Event { at: 5 * SECOND, kind: What::Closed, short: short.into(), title: String::new(), what: String::new(), by: String::new() });
        }
        let times: HashSet<i64> = w.events.iter().map(|e| e.at).collect();
        assert_eq!(times.len(), 3);
    }

    #[test]
    fn low_memory_is_told_once() {
        let (mut w, all) = world();
        for (s, free) in [(1, 12 * G), (2, G), (3, G / 2), (4, 2 * G), (5, G), (6, 12 * G), (7, G)] {
            step(&mut w, &all, free, s);
        }
        let low: Vec<&Event> = w.events.iter().filter(|e| e.kind == What::Low).collect();
        assert_eq!(low.len(), 2, "again only after there was enough");
        assert_eq!(low[0].title, "Only 1.0 GB was free");
    }

    #[test]
    fn big_apps_that_open_and_close_are_told() {
        let (mut w, mut all) = world();
        let small: Vec<Process> = all.iter().filter(|p| p.exe != "chrome.exe").cloned().collect();
        for s in 1..=5 {
            step(&mut w, &small, 12 * G, s);
        }
        all.iter_mut().filter(|p| p.exe == "chrome.exe").for_each(|p| p.private = 50 << 20);
        w.teach(kinds::tests::night());
        step(&mut w, &all, 12 * G, 6);
        all.iter_mut().filter(|p| p.exe == "chrome.exe").for_each(|p| p.private = G);
        step(&mut w, &all, 10 * G, 7);
        for s in 8..=12 {
            step(&mut w, &small, 12 * G, s);
        }
        let told: Vec<&str> = w.events.iter().map(|e| e.short.as_str()).collect();
        assert_eq!(told, ["Chrome opened", "Chrome closed"]);
        assert_eq!(w.events[1].what, "It used up to 2.0 GB.");
    }

    #[test]
    fn windows_that_flash_are_counted_together() {
        let (mut w, all) = world();
        step(&mut w, &all, 12 * G, 1);
        for i in 0..3 {
            let by = w.opener(&all, 100);
            w.flashed(r"C:\Windows\System32\cmd.exe", by, 1001 * SECOND + i * SECOND);
        }
        assert_eq!(w.events.len(), 1);
        assert_eq!(w.events[0].short, "3 windows flashed");
        assert_eq!(w.events[0].by, "A Claude chat");
    }

    #[test]
    fn titles_lose_the_name_of_the_app() {
        assert_eq!(clean("The news - Google Chrome", "Chrome"), "The news");
        assert_eq!(clean("a - b - Notepad", "Notepad"), "a - b");
        assert_eq!(clean("Settings", "Settings"), "1 window open");
        assert_eq!(clean("Plan \u{2014} Claude", "Claude"), "Plan");
        assert_eq!(clean("Something - else", "Chrome"), "Something - else");
    }

    #[test]
    fn looks_at_this_pc() {
        let mut w = World::default();
        w.tick();
        std::thread::sleep(std::time::Duration::from_millis(300));
        w.tick();
        let windows = w.groups.iter().find(|g| g.id == "windows").expect("no Windows?");
        assert!(windows.members.len() > 20);
        let sum: f32 = w.groups.iter().map(|g| g.cpu).sum();
        assert!(sum <= 115.0, "{sum}% of the processor");
        let used = w.total - w.free;
        let told: u64 = w.groups.iter().map(|g| g.memory).sum();
        assert!(told >= used && told < used + used / 5, "{} used, {} told", words::memory(used), words::memory(told));
        assert!(w.groups.iter().all(|g| !g.name.is_empty() && !g.what.is_empty() && !g.by.is_empty() && !g.why.is_empty()));
    }
}
