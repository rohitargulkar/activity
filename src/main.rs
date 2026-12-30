//! Activity: what is using this PC, in plain words.
//!   activity.exe           opens the window
//!   activity.exe --demo    opens it with a made-up PC, where nothing can be closed
//!   activity.exe --list    writes the same as text, for tests and for asking from a terminal
//!   activity.exe --disk    writes what fills the disk, and deletes nothing
//!   activity.exe --shot    draws the window into a picture, see shot.rs

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod close;
mod demo;
mod gfx;
mod keep;
mod kinds;
mod look;
mod message;
mod model;
mod profile;
mod sample;
mod shot;
mod storage;
mod ui;
mod waste;
mod win;
mod windows_open;
mod words;

fn main() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    if has("--list") {
        // Started from a terminal, it writes there.
        unsafe {
            let _ = windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS);
        }
        list(has("--all"));
    } else if has("--disk") {
        // What the tab about the disk shows. This only looks.
        unsafe {
            let _ = windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS);
        }
        storage::list(has("--all"));
    } else if let Some(i) = args.iter().position(|a| a == "--profile") {
        let _ = profile::run(args.get(i + 1).map_or("profile.txt", String::as_str));
    } else if has("--shot") {
        if let Err(e) = shot::run(&args) {
            eprintln!("{e}");
            std::process::exit(1);
        }
    } else if win::run(!has("--chip"), has("--hidden"), has("--demo")).is_err() {
        std::process::exit(1);
    }
}

/// Every app with its numbers over one second.
fn list(all: bool) {
    let mut world = model::World::default();
    world.tick();
    std::thread::sleep(std::time::Duration::from_millis(1000));
    let start = std::time::Instant::now();
    world.tick();
    let took = start.elapsed();
    println!("{} free of {}, processor {}. One look took {:.1} ms.", words::memory(world.free), words::memory(world.total), words::percent(world.cpu), took.as_secs_f64() * 1000.0);
    let mut groups: Vec<&model::Group> = world.groups.iter().collect();
    groups.sort_by(|a, b| b.memory.cmp(&a.memory));
    for g in groups {
        println!("{:>10} {:>6}  {} | {} | {} | {:?}: {}", words::memory(g.memory), words::percent(g.cpu), g.name, g.about, g.by, g.safe, g.why);
        if all {
            for m in &g.members {
                println!("{:>22} {:>6}    {} ({}, {})", words::memory(m.memory), words::percent(m.cpu), m.label, m.exe, m.key.0);
            }
        }
    }
}
