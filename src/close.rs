//! Closing apps: asking first, by force only when wanted, and never the wrong process.

use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, IsProcessCritical, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW, SC_CLOSE, WM_SYSCOMMAND};
use windows::core::BOOL;

use crate::sample::Key;
use crate::windows_open::Window;

/// Asks windows to close, as their own close button does, so an app can still ask to save.
/// Returns how many were asked.
pub fn ask(windows: &[Window]) -> usize {
    windows
        .iter()
        .filter(|w| unsafe {
            let window = HWND(w.handle as *mut _);
            // Only if the number still belongs to a window of a program, not to a later one of nobody.
            GetWindowThreadProcessId(window, None) != 0 && PostMessageW(Some(window), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)).is_ok()
        })
        .count()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ended {
    pub ended: usize,
    pub refused: usize,
}

/// Ends processes at once. Each must still be the one it was when it was listed.
pub fn end(keys: &[Key]) -> Ended {
    let mut result = Ended::default();
    for &(pid, created) in keys {
        match end_one(pid, created) {
            Some(true) => result.ended += 1,
            Some(false) => result.refused += 1,
            None => {}
        }
    }
    result
}

/// None if it has ended by itself or its number belongs to another process now.
fn end_one(pid: u32, created: i64) -> Option<bool> {
    if pid <= 4 || pid == std::process::id() {
        return Some(false);
    }
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            // It may be gone, or belong to Windows or an administrator.
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut code = 0;
            let over = GetExitCodeProcess(p, &mut code).is_ok() && code != 259;
            let _ = CloseHandle(p);
            return if over { None } else { Some(false) };
        };
        let (mut start, mut a, mut b, mut c) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let known = GetProcessTimes(process, &mut start, &mut a, &mut b, &mut c).is_ok();
        let started = (start.dwHighDateTime as i64) << 32 | start.dwLowDateTime as i64;
        let mut critical = BOOL::default();
        let checked = IsProcessCritical(process, &mut critical).is_ok();
        // It can have ended by itself while something still holds on to its name.
        const RUNS: u32 = 259;
        let mut code = 0;
        let over = GetExitCodeProcess(process, &mut code).is_ok() && code != RUNS;
        let done = if !known || started != created || over {
            None
        } else if !checked || critical.as_bool() {
            Some(false)
        } else {
            Some(TerminateProcess(process, 1).is_ok())
        };
        let _ = CloseHandle(process);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};

    const NO_WINDOW: u32 = 0x0800_0000;

    /// A program that waits, without a window, for these tests to end.
    fn waiting() -> (Child, Key) {
        let child = Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).creation_flags(NO_WINDOW).spawn().unwrap();
        let p = crate::sample::processes(&mut Vec::new()).into_iter().find(|p| p.pid == child.id()).unwrap();
        (child, p.key())
    }

    #[test]
    fn ends_the_process_it_was_given() {
        let (mut child, key) = waiting();
        assert_eq!(end(&[key]), Ended { ended: 1, refused: 0 });
        assert_eq!(child.wait().unwrap().code(), Some(1));
    }

    #[test]
    fn leaves_a_later_process_with_the_same_number_alone() {
        let (mut child, (pid, created)) = waiting();
        assert_eq!(end(&[(pid, created - 1)]), Ended::default());
        assert!(child.try_wait().unwrap().is_none(), "the wrong process was ended");
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn never_ends_windows_or_itself() {
        let all = crate::sample::processes(&mut Vec::new());
        let key = |name: &str| all.iter().find(|p| p.exe.eq_ignore_ascii_case(name)).map(|p| p.key());
        // Only what is refused before anything is tried: this must be safe even if it were broken.
        assert_eq!(end_one(std::process::id(), 0), Some(false));
        assert_eq!(end_one(4, 0), Some(false));
        assert_eq!(end_one(0, 0), Some(false));
        // With a wrong start time, a real Windows process is never touched.
        if let Some((pid, created)) = key("csrss.exe") {
            assert_ne!(end_one(pid, created - 1), Some(true));
        }
    }

    #[test]
    fn an_ended_process_is_no_failure() {
        let (mut child, key) = waiting();
        child.kill().unwrap();
        child.wait().unwrap();
        drop(child);
        assert_eq!(end(&[key]), Ended::default());
    }
}
