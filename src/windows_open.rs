//! The windows that are open, as the taskbar would show them.

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, w};

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// The window's handle, as a number so that it can go between threads.
    pub handle: isize,
    pub pid: u32,
    pub title: String,
    pub front: bool,
}

pub fn list() -> Vec<Window> {
    let mut found: Vec<Window> = Vec::with_capacity(32);
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut found as isize));
    }
    found
}

unsafe extern "system" fn each(window: HWND, into: LPARAM) -> BOOL {
    let found = unsafe { &mut *(into.0 as *mut Vec<Window>) };
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            return true.into();
        }
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if style & WS_EX_TOOLWINDOW.0 != 0 || (owned && style & WS_EX_APPWINDOW.0 == 0) {
            return true.into();
        }
        // Store apps that wait in the background have a window that is hidden in another way.
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        let mut text = [0u16; 256];
        let len = GetWindowTextW(window, &mut text);
        if cloaked != 0 || len <= 0 {
            return true.into();
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        // A Store app's frame belongs to Windows. What is inside belongs to the app.
        if let Ok(inside) = FindWindowExW(Some(window), None, w!("Windows.UI.Core.CoreWindow"), None) {
            GetWindowThreadProcessId(inside, Some(&mut pid));
        }
        let title = String::from_utf16_lossy(&text[..len as usize]);
        if title != "Program Manager" {
            found.push(Window { handle: window.0 as isize, pid, title, front: GetForegroundWindow() == window });
        }
    }
    true.into()
}
