//! Uses the real window on a desktop of its own that is never shown: no key, no click and no
//! window reaches the screen that someone is looking at.
//!   drive.exe PATH\activity.exe [--with "arguments"] click 100 200 , type claude , save out.png , measure 20 , close
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PWSTR};

const SAVE: u32 = WM_APP + 1;

unsafe extern "system" fn each(window: HWND, into: LPARAM) -> BOOL {
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(window, &mut class) } as usize;
    if String::from_utf16_lossy(&class[..len]) == "ActivityWindow" && unsafe { IsWindowVisible(window) }.as_bool() {
        unsafe { *(into.0 as *mut HWND) = window };
        return false.into();
    }
    true.into()
}

unsafe extern "system" fn each_message(window: HWND, into: LPARAM) -> BOOL {
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(window, &mut class) } as usize;
    if String::from_utf16_lossy(&class[..len]) == "ActivityMessage" && unsafe { IsWindowVisible(window) }.as_bool() {
        unsafe { *(into.0 as *mut HWND) = window };
        return false.into();
    }
    true.into()
}

fn times(process: HANDLE) -> f64 {
    let (mut a, mut b, mut kernel, mut user) = Default::default();
    unsafe { GetProcessTimes(process, &mut a, &mut b, &mut kernel, &mut user).unwrap() };
    let join = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7;
    join(kernel) + join(user)
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let exe = args.remove(0);
    let with = if args.first().is_some_and(|a| a == "--with") { args.remove(0); args.remove(0) } else { String::new() };
    let saved = std::env::temp_dir().join(format!("activity-save-{}.png", std::process::id()));
    unsafe {
        std::env::set_var("ACTIVITY_SAVE", &saved);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let name = &format!("activity-test-{}", std::process::id());
        let desktop = CreateDesktopW(&HSTRING::from(name), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).expect("no hidden desktop");
        let mut place: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut line: Vec<u16> = format!("\"{exe}\" {with}").encode_utf16().chain([0]).collect();
        let start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(place.as_mut_ptr()), ..Default::default() };
        let mut process = PROCESS_INFORMATION::default();
        let began = Instant::now();
        CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, PROCESS_CREATION_FLAGS(0), None, None, &start, &mut process).expect("didn't start");
        let mut window = HWND::default();
        while window.is_invalid() && began.elapsed() < Duration::from_secs(15) {
            std::thread::sleep(Duration::from_millis(5));
            let _ = EnumDesktopWindows(Some(desktop), Some(each), LPARAM(&raw mut window as isize));
        }
        assert!(!window.is_invalid(), "its window never came");
        println!("window after {} ms", began.elapsed().as_millis());
        let scale = GetDpiForWindow(window) as f32 / 96.0;
        let post = |m: u32, w: usize, l: isize| PostMessageW(Some(window), m, WPARAM(w), LPARAM(l)).expect("message not taken");
        let spot = |x: &str, y: &str| {
            let (x, y) = (x.parse::<f32>().unwrap() * scale, y.parse::<f32>().unwrap() * scale);
            ((y as i32) << 16 | (x as i32 & 0xFFFF)) as isize
        };
        let mut others: Vec<(String, HANDLE)> = Vec::new();
        let message = || {
            let mut found = HWND::default();
            let _ = EnumDesktopWindows(Some(desktop), Some(each_message), LPARAM(&raw mut found as isize));
            (!found.is_invalid()).then_some(found)
        };
        for step in args.split(|a| a == ",") {
            let step: Vec<&str> = step.iter().map(String::as_str).collect();
            match step[..] {
                ["move", x, y] => post(WM_MOUSEMOVE, 0, spot(x, y)),
                ["click", x, y] => {
                    post(WM_MOUSEMOVE, 0, spot(x, y));
                    post(WM_LBUTTONDOWN, 1, spot(x, y));
                    post(WM_LBUTTONUP, 0, spot(x, y));
                }
                ["drag", x, y, x2, y2] => {
                    post(WM_LBUTTONDOWN, 1, spot(x, y));
                    post(WM_MOUSEMOVE, 1, spot(x2, y2));
                    post(WM_LBUTTONUP, 0, spot(x2, y2));
                }
                ["key", code] => post(WM_KEYDOWN, usize::from_str_radix(code, 16).unwrap(), 0),
                ["type", text] => text.encode_utf16().for_each(|u| post(WM_CHAR, u as usize, 0)),
                ["wheel", lines] => post(WM_MOUSEWHEEL, ((lines.parse::<i32>().unwrap() * 40) << 16) as usize, 0),
                ["size", w, h] => drop(SetWindowPos(window, None, 0, 0, (w.parse::<f32>().unwrap() * scale) as i32, (h.parse::<f32>().unwrap() * scale) as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE)),
                // Many things at random, without waiting: only for "--demo", where nothing can be closed.
                ["monkey", times, seed] => {
                    assert!(with.contains("--demo"), "never on the real list");
                    let mut n = seed.parse::<u64>().unwrap() | 1;
                    let mut next = |most: u64| { n ^= n << 13; n ^= n >> 7; n ^= n << 17; n % most };
                    let keys = [0x26, 0x28, 0x25, 0x27, 0x24, 0x23, 0x0D, 0x1B, 0x08, 0x2E];
                    for i in 0..times.parse::<u32>().unwrap() {
                        let at = ((next(720) as f32 * scale) as isize) << 16 | (next(1000) as f32 * scale) as isize;
                        // Not the three lights: they end the test.
                        let at = if (at & 0xFFFF) < (90.0 * scale) as isize && (at >> 16) < (52.0 * scale) as isize { at + ((100.0 * scale) as isize) } else { at };
                        match next(12) {
                            0..=2 => post(WM_MOUSEMOVE, 0, at),
                            3..=5 => { post(WM_MOUSEMOVE, 0, at); post(WM_LBUTTONDOWN, 1, at); post(WM_LBUTTONUP, 0, at); }
                            6 => { post(WM_LBUTTONDOWN, 1, at); post(WM_MOUSEMOVE, 1, at ^ 0x700000); post(WM_LBUTTONUP, 0, at); }
                            7 => post(WM_MOUSEWHEEL, (((next(21) as i32 - 10) * 60) << 16) as u32 as usize, 0),
                            8 | 9 => post(WM_KEYDOWN, keys[next(10) as usize], 0),
                            10 => post(WM_CHAR, [97, 122, 0x1F600 & 0xFFFF, 32, 0xD83D][next(5) as usize], 0),
                            _ => { let _ = SetWindowPos(window, None, 0, 0, 300 + next(1600) as i32, 200 + next(1100) as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE); }
                        }
                        if i % 40 == 0 { std::thread::sleep(Duration::from_millis(15)); }
                    }
                }
                ["wait", ms] => std::thread::sleep(Duration::from_millis(ms.parse().unwrap())),
                ["save", file] => {
                    std::thread::sleep(Duration::from_millis(120));
                    SendMessageW(window, SAVE, None, None);
                    std::fs::copy(&saved, file).expect("no picture");
                    println!("{}", std::fs::read_to_string(saved.with_extension("txt")).unwrap_or_default());
                }
                ["measure", seconds] => {
                    let seconds: f64 = seconds.parse().unwrap();
                    let (before, clock) = (times(process.hProcess), Instant::now());
                    std::thread::sleep(Duration::from_secs_f64(seconds));
                    let used = (times(process.hProcess) - before) / clock.elapsed().as_secs_f64();
                    let mut m = PROCESS_MEMORY { size: size_of::<PROCESS_MEMORY>() as u32, ..Default::default() };
                    K32GetProcessMemoryInfo(process.hProcess, (&raw mut m).cast(), m.size);
                    println!("processor {:.2}% of one core, {:.3}% of the PC. Memory of its own {:.1} MB, in RAM with shared parts {:.1} MB", used * 100.0, used * 100.0 / std::thread::available_parallelism().unwrap().get() as f64, m.private as f64 / 1048576.0, m.working as f64 / 1048576.0);
                }
                // Another program on the same hidden desktop.
                ["start", name, program] | ["start", name, program, _] => {
                    let mut line: Vec<u16> = format!("\"{program}\" {}", step.get(3).unwrap_or(&"")).encode_utf16().chain([0]).collect();
                    let mut other = PROCESS_INFORMATION::default();
                    CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, PROCESS_CREATION_FLAGS(0), None, None, &start, &mut other).expect("didn't start");
                    others.push((name.to_string(), other.hProcess));
                }
                // Waits for the small message, saves and tells it, and clicks a button: 0 is the left one, 1 the middle, 2 the right, - none.
                ["message", seconds, about, button, file] => {
                    let since = Instant::now();
                    let found = loop {
                        if let Some(found) = message() { break Some(found) }
                        if since.elapsed().as_secs_f64() > seconds.parse().unwrap() { break None }
                        std::thread::sleep(Duration::from_millis(100));
                    };
                    let Some(found) = found else { println!("no message in {seconds} s"); continue };
                    SendMessageW(found, SAVE, None, None);
                    std::fs::copy(&saved, file).expect("no picture");
                    let text = std::fs::read_to_string(saved.with_extension("txt")).unwrap_or_default();
                    println!("message after {:.1} s: {text}", since.elapsed().as_secs_f64());
                    let mut r = RECT::default();
                    GetWindowRect(found, &mut r).unwrap();
                    println!("  at {:?}, takes the keyboard: {}", (r.left, r.top, r.right - r.left, r.bottom - r.top), GetForegroundWindow() == found);
                    if button != "-" {
                        assert!(text.contains(about), "it is about something else");
                        let x = (40.0 + 134.0 * button.parse::<f32>().unwrap()) * scale;
                        let at = LPARAM(((r.bottom - r.top - (30.0 * scale) as i32) << 16 | x as i32) as isize);
                        let click = || for (m, w) in [(WM_MOUSEMOVE, 0), (WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] { let _ = PostMessageW(Some(found), m, WPARAM(w), at); };
                        // One that comes too early must not count.
                        click();
                        std::thread::sleep(Duration::from_millis(250));
                        println!("  a click at once closes it: {}", message() != Some(found));
                        std::thread::sleep(Duration::from_millis(700));
                        click();
                        std::thread::sleep(Duration::from_millis(400));
                        println!("  a later click is taken: {}", message() != Some(found));
                    }
                }
                ["alive", name] => println!("{name} runs: {}", WaitForSingleObject(others.iter().find(|(n, _)| n == name).unwrap().1, 0) != WAIT_OBJECT_0),
                ["visible"] => println!("window visible: {}", IsWindowVisible(window).as_bool()),
                ["come"] => post(WM_APP + 2, 0, 0),
                ["close"] => post(WM_CLOSE, 0, 0),
                [] => {}
                _ => panic!("what is {step:?}?"),
            }
        }
        if WaitForSingleObject(process.hProcess, 4000) != WAIT_OBJECT_0 {
            println!("still open: ended by the test");
            let _ = TerminateProcess(process.hProcess, 9);
        } else {
            let mut code = 0;
            let _ = GetExitCodeProcess(process.hProcess, &mut code);
            println!("closed with code {code}");
        }
        for (_, other) in others {
            let _ = TerminateProcess(other, 0);
        }
        let _ = std::fs::remove_file(&saved);
        let _ = CloseDesktop(desktop);
    }
}

#[repr(C)]
#[derive(Default)]
struct PROCESS_MEMORY { size: u32, faults: u32, peak: usize, working: usize, a: usize, b: usize, c: usize, d: usize, page: usize, peak_page: usize, private: usize }
#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn K32GetProcessMemoryInfo(process: HANDLE, into: *mut c_void, size: u32) -> i32;
}
