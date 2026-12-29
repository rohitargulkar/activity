//! Watching on after the window is closed: whether that is wanted, and the warning when memory
//! runs out. It is off until it is switched on in the window.

use std::path::PathBuf;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW};
use windows::Win32::UI::Shell::{NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows::Win32::UI::WindowsAndMessaging::{HICON, WM_APP};
use windows::core::{HSTRING, w};

/// What Windows sends when someone clicks the warning.
pub const CLICKED: u32 = WM_APP + 3;

/// Tests keep their settings in a folder of their own and leave the start of Windows alone.
fn test_home() -> Option<PathBuf> {
    std::env::var_os("ACTIVITY_HOME").map(PathBuf::from)
}

fn file() -> Option<PathBuf> {
    let home = test_home().or_else(|| std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Activity")))?;
    Some(home.join("settings.txt"))
}

pub fn wanted() -> bool {
    file().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|s| s.lines().any(|l| l.trim() == "keep watching = yes"))
}

/// Remembers the choice, and starts with Windows or no longer does. Returns whether it worked.
pub fn set(on: bool) -> bool {
    let Some(file) = file() else { return false };
    let saved = file.parent().is_some_and(|p| std::fs::create_dir_all(p).is_ok()) && std::fs::write(&file, format!("keep watching = {}\r\n", if on { "yes" } else { "no" })).is_ok();
    if test_home().is_some() {
        return saved;
    }
    const RUN: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let result = unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return false };
            let line: Vec<u16> = format!("\"{}\" --hidden", exe.display()).encode_utf16().chain([0]).collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Activity"), REG_SZ.0, Some(line.as_ptr().cast()), (line.len() * 2) as u32).is_ok()
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Activity"));
            true
        }
    };
    saved && result
}

fn icon(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, ..Default::default() }
}

/// Windows' own notification. It follows Do Not Disturb.
pub fn warn(window: HWND, picture: HICON, title: &str, text: &str) {
    let mut data = icon(window);
    data.uFlags = NIF_ICON | NIF_INFO | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = CLICKED;
    data.hIcon = picture;
    data.dwInfoFlags = NIIF_WARNING;
    copy(&mut data.szTip, "Activity");
    copy(&mut data.szInfoTitle, title);
    copy(&mut data.szInfo, text);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &data);
    }
}

pub fn unwarn(window: HWND) {
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &icon(window));
    }
}

/// As much of a text as fits, never half a letter.
fn copy(into: &mut [u16], text: &str) {
    let text = HSTRING::from(text);
    let mut len = text.len().min(into.len() - 1);
    if len < text.len() && (0xD800..0xDC00).contains(&text[len - 1]) {
        len -= 1;
    }
    into[..len].copy_from_slice(&text[..len]);
    into[len] = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_cut_between_letters() {
        let mut small = [1u16; 5];
        copy(&mut small, "abc\u{1F600}");
        assert_eq!(small, ['a' as u16, 'b' as u16, 'c' as u16, 0, 1]);
        copy(&mut small, "ab\u{1F600}");
        assert_eq!(small[4], 0);
        assert_eq!(String::from_utf16_lossy(&small[..4]), "ab\u{1F600}");
        copy(&mut small, "");
        assert_eq!(small[0], 0);
    }

    #[test]
    fn the_choice_is_remembered() {
        let home = std::env::temp_dir().join(format!("activity-test-{}", std::process::id()));
        unsafe { std::env::set_var("ACTIVITY_HOME", &home) };
        assert!(!wanted(), "it must be off at first");
        assert!(set(true) && wanted());
        assert!(set(false) && !wanted());
        let _ = std::fs::remove_dir_all(home);
    }
}
