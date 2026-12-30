//! Watching on after the window is closed: whether that is wanted, what was chosen about things
//! that waste memory or the processor, and the warning when memory runs out. It is off until it is
//! switched on in the window.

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

/// What was chosen, as it is kept in the settings file. A thing is remembered by a key that a
/// program reads and by a name that people do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub watch: bool,
    /// Closed without asking.
    pub always: Vec<(String, String)>,
    /// Never asked about.
    pub never: Vec<(String, String)>,
    /// Apps you quit that Windows starts by itself.
    pub unwanted: Vec<String>,
}

const WATCH: &str = "keep watching";
const ALWAYS: &str = "always quit";
const NEVER: &str = "never ask";
const UNWANTED: &str = "was quit";

impl Choices {
    pub fn read() -> Choices {
        file().and_then(|f| std::fs::read_to_string(f).ok()).map(|s| Choices::from(&s)).unwrap_or_default()
    }

    fn from(text: &str) -> Choices {
        let mut c = Choices::default();
        for (what, value) in text.lines().filter_map(|l| l.split_once(" = ")) {
            let value = value.trim();
            let named = || value.split_once('\t').map(|(key, name)| (key.to_string(), name.to_string())).unwrap_or_else(|| (value.to_string(), value.to_string()));
            match what.trim() {
                WATCH => c.watch = value == "yes",
                ALWAYS => c.always.push(named()),
                NEVER => c.never.push(named()),
                UNWANTED => c.unwanted.push(value.to_string()),
                _ => {}
            }
        }
        c
    }

    fn text(&self) -> String {
        let one = |s: &str| s.replace(['\t', '\r', '\n'], " ");
        let mut text = format!("{WATCH} = {}\r\n", if self.watch { "yes" } else { "no" });
        for (what, list) in [(ALWAYS, &self.always), (NEVER, &self.never)] {
            for (key, name) in list {
                text += &format!("{what} = {}\t{}\r\n", one(key), one(name));
            }
        }
        for id in &self.unwanted {
            text += &format!("{UNWANTED} = {}\r\n", one(id));
        }
        text
    }

    pub fn save(&self) -> bool {
        let Some(file) = file() else { return false };
        // Written beside it first: a cut in the middle must not lose what was chosen.
        let fresh = file.with_extension("new");
        file.parent().is_some_and(|p| std::fs::create_dir_all(p).is_ok()) && std::fs::write(&fresh, self.text()).is_ok() && std::fs::rename(&fresh, &file).is_ok()
    }

    /// The last choice counts: a thing is never in both lists.
    pub fn choose(&mut self, always: bool, key: &str, name: &str) {
        self.forget(key);
        if always { &mut self.always } else { &mut self.never }.push((key.to_string(), name.to_string()));
    }

    pub fn forget(&mut self, key: &str) {
        self.always.retain(|(k, _)| k != key);
        self.never.retain(|(k, _)| k != key);
    }
}

/// Starts with Windows, or no longer does. Returns whether it worked.
pub fn set(choices: &Choices) -> bool {
    let (on, saved) = (choices.watch, choices.save());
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
        assert_eq!(Choices::read(), Choices::default(), "it must be off at first");
        let mut c = Choices { watch: true, unwanted: vec!["widgets".into()], ..Default::default() };
        c.choose(false, "back:widgets", "Widgets");
        c.choose(true, "back:widgets", "Widgets");
        c.choose(false, r"busy:c:\a = b\x.exe|y", "A\tname\n, when busy");
        assert!(set(&c));
        let read = Choices::read();
        assert_eq!(read.always, [("back:widgets".to_string(), "Widgets".to_string())]);
        assert_eq!(read.never, [(r"busy:c:\a = b\x.exe|y".to_string(), "A name , when busy".to_string())]);
        assert_eq!((read.watch, &read.unwanted), (true, &c.unwanted));
        c.watch = false;
        c.forget("back:widgets");
        assert!(set(&c) && !Choices::read().watch && Choices::read().always.is_empty());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn older_and_broken_settings_are_read() {
        assert!(Choices::from("keep watching = yes\r\n").watch);
        let c = Choices::from("nonsense\nkeep watching = maybe\nalways quit = a\n= \n\u{0}");
        assert_eq!((c.watch, c.always.len()), (false, 1));
    }
}
