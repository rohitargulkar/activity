//! A made-up PC to draw and test with: eight builds at once leave 0.1 GB of memory.

use std::collections::VecDeque;

use crate::kinds::{self, Safe};
use crate::model::{Event, Group, KEPT, Member, Point, Track, What, World};
use crate::windows_open::Window;

const SECOND: i64 = 10_000_000;
const GB: f64 = crate::words::GB;
/// 4:00:00 AM on December 29, 2026, in Boston, in Windows' time.
pub const NOW: i64 = 134_430_192_000_000_000;

type Curve = &'static [(f64, f64)];
// Minutes since 3:38 AM and GB, or percent.
const FREE: Curve = &[(-8.0, 9.0), (0.0, 5.9), (0.8, 4.8), (4.5, 4.4), (8.0, 1.1), (8.18, 0.1), (8.3, 6.3), (8.5, 7.0), (8.72, 15.9), (8.95, 13.8), (9.17, 11.6), (9.4, 9.8), (10.0, 10.3), (10.4, 11.9), (11.3, 14.0), (11.7, 15.1), (12.0, 17.9), (14.0, 16.5), (17.0, 15.0), (19.0, 16.2), (22.0, 14.5)];
const BUILDS: Curve = &[(-8.0, 3.0), (0.0, 5.7), (0.8, 7.9), (4.5, 12.0), (8.0, 14.9), (8.18, 15.3), (8.3, 10.3), (8.5, 9.7), (8.72, 0.2), (8.95, 2.5), (9.17, 4.7), (9.4, 6.8), (10.0, 6.2), (10.4, 5.5), (11.3, 3.0), (11.7, 2.2), (12.0, 1.8), (14.0, 2.6), (17.0, 3.4), (19.0, 2.1), (22.0, 3.2)];
const BUILDS_CPU: Curve = &[(-8.0, 6.0), (0.0, 9.5), (0.8, 17.0), (4.5, 38.0), (8.0, 45.0), (8.3, 30.0), (8.72, 4.0), (9.0, 25.0), (10.0, 24.0), (11.7, 8.0), (14.0, 10.0), (22.0, 9.0)];

fn at(curve: Curve, t: f64) -> f64 {
    let i = curve.partition_point(|(x, _)| *x < t).clamp(1, curve.len() - 1);
    let ((a, from), (b, to)) = (curve[i - 1], curve[i]);
    from + (to - from) * ((t - a) / (b - a)).clamp(0.0, 1.0)
}

struct App {
    id: &'static str,
    name: &'static str,
    about: &'static str,
    by: &'static str,
    path: &'static str,
    title: &'static str,
    parts: &'static [(&'static str, &'static str, f64)],
    memory: fn(f64) -> f64,
    cpu: fn(f64) -> f64,
}

const APPS: &[App] = &[
    App { id: "work:29664", name: "Rust build", about: "For your chat \u{201C}My website\u{201D}", by: "Your chat \u{201C}My website\u{201D}", path: "", title: "", parts: &[("rustc.exe", "Compiler, on \u{201C}macbar\u{201D}", 0.95), ("cargo.exe", "Rust tests", 0.02), ("bash.exe", "Commands", 0.02), ("timeout.exe", "Time limit for a command", 0.01)], memory: |t| at(BUILDS, t), cpu: |t| at(BUILDS_CPU, t) },
    App { id: "claude", name: "Claude", about: "4 chats loaded, 2 working", by: "You, or Windows at sign-in, at 12:32 AM", path: r"C:\Program Files\WindowsApps\Claude_20.3155.2.0_x64__pzs8sxrjxfjjc\app\Claude.exe", title: "Claude", parts: &[("Claude.exe", "Page", 0.4), ("claude.exe", "Chat \u{201C}Garden planner\u{201D}, working", 0.2), ("claude.exe", "Chat \u{201C}My website\u{201D}, working", 0.2), ("Claude.exe", "Graphics", 0.2)], memory: |t| 2.7 + 0.05 * (t * 1.3).sin(), cpu: |t| 1.0 + 0.5 * (t * 9.0).sin().abs() },
    App { id: "chrome", name: "Chrome", about: "The news", by: "You, or Windows at sign-in, at 1:02 AM", path: r"C:\Program Files\Google\Chrome\Application\chrome.exe", title: "The news - Google Chrome", parts: &[("chrome.exe", "Page", 0.5), ("chrome.exe", "Graphics", 0.2), ("chrome.exe", "Extension", 0.2), ("chrome.exe", "Network", 0.1)], memory: |t| 2.0 + 0.06 * (t * 0.7).sin(), cpu: |t| 4.3 + 0.8 * (t * 7.0).sin() },
    App { id: "offhand", name: "Offhand", about: "Listening", by: "You, with Alt + Copilot, at 2:58 AM", path: "", title: "Offhand", parts: &[("node.exe", "Speech to text", 0.85), ("node.exe", "Offhand", 0.1), ("offhand-mic.exe", "offhand-mic", 0.05)], memory: |_| 1.5, cpu: |t| 0.3 + 0.2 * (t * 5.0).sin() },
    App { id: "chatgpt", name: "ChatGPT", about: "In the background", by: "You, or Windows at sign-in, at 2:00 AM", path: "", title: "", parts: &[("ChatGPT.exe", "Page", 0.7), ("codex.exe", "codex", 0.3)], memory: |t| if t < 11.98 { 1.0 } else { 0.0 }, cpu: |_| 0.0 },
    App { id: "security", name: "Windows Security", about: "In the background", by: "Windows, yesterday at 7:50 PM", path: "", title: "", parts: &[("MsMpEng.exe", "MsMpEng", 0.9), ("NisSrv.exe", "NisSrv", 0.1)], memory: |_| 0.55, cpu: |t| 1.4 + 1.2 * (t * 3.1).sin().abs() },
    App { id: "macbar", name: "Macbar", about: "In the background", by: "A program that has ended, at 3:33 AM", path: "", title: "", parts: &[("macbar.exe", "macbar", 0.9), ("macbar.exe", "macbar", 0.1)], memory: |_| 0.034, cpu: |_| 0.1 },
    App { id: "onedrive", name: "OneDrive", about: "In the background", by: "You, or Windows at sign-in, yesterday at 8:43 PM", path: "", title: "", parts: &[("OneDrive.exe", "Microsoft OneDrive", 1.0)], memory: |_| 0.09, cpu: |_| 0.0 },
    App { id: "tailscale", name: "Tailscale", about: "In the background", by: "Windows, yesterday at 7:50 PM", path: "", title: "", parts: &[("tailscaled.exe", "Tailscale service", 1.0)], memory: |_| 0.02, cpu: |_| 0.0 },
    App { id: "sunshine", name: "Sunshine", about: "In the background", by: "Windows, yesterday at 10:37 PM", path: "", title: "", parts: &[("sunshine.exe", "Sunshine", 1.0)], memory: |_| 0.004, cpu: |_| 0.0 },
];

pub fn world() -> World {
    let mut w = World::default();
    w.total = (31.3 * GB) as u64;
    let minute = |i: usize| 22.0 - (KEPT - 1 - i) as f64 / 60.0;
    let mut windows = Track::default();
    for i in 0..KEPT {
        let t = minute(i);
        let free = at(FREE, t);
        let sum: f64 = APPS.iter().map(|a| (a.memory)(t)).sum();
        let system = 2.2 + 0.8 * (t * 2.3).sin().abs();
        let cpu = APPS.iter().map(|a| (a.cpu)(t)).sum::<f64>() + system + 0.6;
        w.points.push_back(Point { at: NOW - (KEPT - 1 - i) as i64 * SECOND, free: (free * GB) as f32, cpu: cpu as f32 });
        windows.memory.push_back(((31.3 - free - sum).max(0.5) * GB) as f32);
        windows.cpu.push_back(system as f32);
    }
    w.cpu = w.points.back().unwrap().cpu;
    w.free = w.points.back().unwrap().free as u64;
    for a in APPS {
        let along = |f: fn(f64) -> f64, by: f64| -> VecDeque<f32> { (0..KEPT).map(|i| (f(minute(i)) * by) as f32).collect() };
        let track = Track { memory: along(a.memory, GB), cpu: along(a.cpu, 1.0) };
        let known = kinds::known(if a.id.starts_with("work:") { "work" } else { a.id }).unwrap();
        let (memory, cpu) = (*track.memory.back().unwrap(), *track.cpu.back().unwrap());
        let pid = 1000 + 100 * w.tracks.len() as u32;
        let what = if a.id.starts_with("work:") { "Turns code into a program and tests it. The memory comes back when it is done." } else { known.what };
        let group = Group {
            id: a.id.into(), name: a.name.into(), about: a.about.into(), what: what.into(), by: a.by.into(), safe: known.safe, why: known.why.into(), icon: a.path.into(),
            members: a.parts.iter().enumerate().map(|(i, (exe, label, part))| Member { key: (pid + i as u32, 1), exe: (*exe).into(), label: (*label).into(), cpu: cpu * *part as f32, memory: (memory as f64 * part) as u64 }).collect(),
            windows: if a.title.is_empty() { Vec::new() } else { vec![Window { handle: 0, pid, title: a.title.into(), front: a.id == "chrome" }] },
            cpu, memory: memory as u64, steady_cpu: cpu, steady_memory: memory,
        };
        w.tracks.insert(a.id.into(), track);
        if memory > 0.0 { w.groups.push(group) } else { drop(w.gone.insert(a.id.into(), group)) }
    }
    let (memory, cpu) = (*windows.memory.back().unwrap(), *windows.cpu.back().unwrap());
    let known = kinds::known("windows").unwrap();
    w.groups.push(Group {
        id: "windows".into(), name: known.name.into(), about: "Services, drivers and 165 programs".into(), what: known.what.into(), by: "Windows".into(), safe: Safe::Never, why: known.why.into(), icon: String::new(),
        members: vec![Member { key: (0, 0), exe: String::new(), label: "Shared memory and drivers".into(), cpu: 0.0, memory: (memory * 0.8) as u64 }, Member { key: (1212, 1), exe: "svchost.exe".into(), label: "Windows service".into(), cpu, memory: (memory * 0.2) as u64 }],
        windows: Vec::new(), cpu, memory: memory as u64, steady_cpu: cpu, steady_memory: memory,
    });
    w.tracks.insert("windows".into(), windows);
    let when = |minute: f64| NOW - ((22.0 - minute) * 60.0) as i64 * SECOND;
    for (minute, kind, short, title, what, by) in [
        (8.18, What::Low, "Memory almost full", "Only 0.1 GB was free", "8 Rust builds used the most: 15.3 GB.", "Your chat \u{201C}My website\u{201D}"),
        (12.0, What::Closed, "ChatGPT closed", "ChatGPT closed", "It used up to 1.0 GB.", "You, or Windows at sign-in, at 2:00 AM"),
        (21.8, What::Flash, "3 windows flashed", "3 windows opened and closed", "It was there for less than two seconds. Its title was \u{201C}C:\\Windows\\System32\\cmd.exe\u{201D}.", "Your chat \u{201C}My website\u{201D}"),
    ] {
        w.add(Event { at: when(minute), kind, short: short.into(), title: title.into(), what: what.into(), by: by.into() });
    }
    w
}
