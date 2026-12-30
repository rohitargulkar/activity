//! The small message in the corner that asks before something is closed. It never takes the
//! keyboard, and goes away by itself.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::gfx::{self, Align, BODY, Canvas, HEAD, Ink, Kit, Rect, rect};
use crate::ui::{self, theme};
use crate::waste::Answer;

pub const CLASS: PCWSTR = w!("ActivityMessage");
/// Sent to the main window with the answer.
pub const ANSWERED: u32 = WM_APP + 5;
/// As in win.rs: a test asks for a picture.
const SAVE: u32 = WM_APP + 1;
const WIDE: f32 = 348.0;
const EDGE: f32 = 16.0;
/// A click that was on its way to something else when the message came doesn't count.
const SETTLE: Duration = Duration::from_millis(700);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub title: String,
    pub text: String,
    /// The program whose icon stands beside it, and a name to draw a letter of if it has none.
    pub icon: String,
    pub name: String,
    /// From left to right. The last one stands out.
    pub buttons: Vec<(String, Answer)>,
}

struct Shown {
    window: HWND,
    owner: HWND,
    kit: Rc<Kit>,
    canvas: Option<(Canvas, ID2D1HwndRenderTarget)>,
    message: Message,
    dark: bool,
    dpi: f32,
    mouse: Option<(f32, f32)>,
    pressed: Option<Answer>,
    hits: Vec<(Rect, Answer)>,
    since: Instant,
    /// How long it has been there without the pointer over it.
    alone: Duration,
    stays: Duration,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Shown) -> R) -> Option<R> {
    SHOWN.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

pub fn height(c: &mut Canvas, m: &Message) -> f32 {
    let w = WIDE - EDGE * 2.0 - 46.0;
    let words = c.paragraph_height(&m.title, w, HEAD) + 3.0 + c.paragraph_height(&m.text, w, BODY);
    (EDGE + words.max(34.0) + if m.buttons.is_empty() { EDGE } else { 14.0 + 28.0 + EDGE }).ceil()
}

/// Draws it and says where its buttons are.
pub fn paint(c: &mut Canvas, m: &Message, h: f32, dark: bool, mouse: Option<(f32, f32)>, pressed: Option<Answer>) -> Vec<(Rect, Answer)> {
    let t = theme(dark);
    let whole = rect(0.0, 0.0, WIDE, h);
    c.fill(whole, t.sheet);
    let tile = rect(EDGE, EDGE, 34.0, 34.0);
    if !c.icon(&m.icon, tile, 1.0) {
        c.round(tile, 8.0, Ink::hex(0x6E6E76));
        let letter: String = m.name.chars().next().map(|l| l.to_uppercase().collect()).unwrap_or_default();
        c.text(&letter, tile, gfx::TITLE, Ink(1.0, 1.0, 1.0, 1.0), Align::Middle);
    }
    let (x, w) = (EDGE + 46.0, WIDE - EDGE * 2.0 - 46.0);
    let mut y = EDGE;
    y += c.paragraph(&m.title, x, y, w, HEAD, t.ink) + 3.0;
    c.paragraph(&m.text, x, y, w, BODY, t.ink);
    let n = m.buttons.len();
    let (gap, y) = (8.0, h - EDGE - 28.0);
    let each = (WIDE - EDGE * 2.0 - gap * (n.max(1) - 1) as f32) / n.max(1) as f32;
    let mut hits = Vec::new();
    for (i, (name, answer)) in m.buttons.iter().enumerate() {
        let r = rect(EDGE + i as f32 * (each + gap), y, each, 28.0);
        let over = mouse.is_some_and(|(x, y)| r.has(x, y));
        ui::draw_button(c, t, r, name, i + 1 == n, true, over, over && pressed == Some(*answer));
        hits.push((r, *answer));
    }
    hits
}

impl Shown {
    fn size(&self) -> (u32, u32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.window, &mut r) };
        (r.right.max(1) as u32, r.bottom.max(1) as u32)
    }

    fn draw(&mut self) {
        let (w, h) = self.size();
        if self.canvas.is_none() {
            self.canvas = gfx::on_window(&self.kit, self.window, w, h, self.dpi, true).ok();
        }
        let Some((canvas, _)) = &mut self.canvas else { return };
        canvas.begin();
        self.hits = paint(canvas, &self.message, h as f32 / (self.dpi / 96.0), self.dark, self.mouse, self.pressed);
        if canvas.end().is_err() {
            self.canvas = None;
        }
    }

    fn at(&self, l: LPARAM) -> (f32, f32) {
        let scale = self.dpi / 96.0;
        ((l.0 as i16) as f32 / scale, ((l.0 >> 16) as i16) as f32 / scale)
    }

    fn under(&self) -> Option<Answer> {
        let (x, y) = self.mouse?;
        self.hits.iter().find(|(r, _)| r.has(x, y)).map(|(_, a)| *a)
    }
}

pub fn is_open() -> bool {
    SHOWN.with(|s| s.try_borrow().map_or(true, |s| s.is_some()))
}

/// Shows it in the lower corner, above the taskbar: the upper one has the buttons that close windows.
pub fn show(owner: HWND, kit: &Rc<Kit>, message: Message, dark: bool, stays: Duration) -> bool {
    if is_open() {
        return false;
    }
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return false };
        let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DROPSHADOW, lpfnWndProc: Some(answer), hInstance: module.into(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: CLASS, ..Default::default() };
        // The second time it is there already, which is as good.
        RegisterClassExW(&class);
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut screen);
        let r = screen.rcWork;
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(window) = CreateWindowExW(style, CLASS, w!("Activity asks"), WS_POPUP, r.right - 400, r.bottom - 200, 10, 10, None, None, Some(module.into()), None) else { return false };
        let dpi = GetDpiForWindow(window) as f32;
        let scale = dpi / 96.0;
        let tall = gfx::on_picture(kit, 8, 8, dpi).map_or(150.0, |(mut c, _)| height(&mut c, &message));
        let (w, h) = ((WIDE * scale).round() as i32, (tall * scale).round() as i32);
        let away = (12.0 * scale) as i32;
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4);
        SHOWN.with(|s| *s.borrow_mut() = Some(Shown { window, owner, kit: kit.clone(), canvas: None, message, dark, dpi, mouse: None, pressed: None, hits: Vec::new(), since: Instant::now(), alone: Duration::ZERO, stays }));
        let _ = SetWindowPos(window, Some(HWND_TOPMOST), r.right - w - away, r.bottom - h - away, w, h, SWP_NOACTIVATE);
        with(Shown::draw);
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        SetTimer(Some(window), 1, TICK.as_millis() as u32, None);
        true
    }
}

const TICK: Duration = Duration::from_millis(500);

/// Takes it away without an answer.
pub fn hide() {
    let window = SHOWN.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take()).map(|s| s.window));
    if let Some(window) = window {
        let _ = unsafe { DestroyWindow(window) };
    }
}

fn finish(given: Answer) {
    if let Some(owner) = with(|s| s.owner) {
        hide();
        let _ = unsafe { PostMessageW(Some(owner), ANSWERED, WPARAM(given as usize), LPARAM(0)) };
    }
}

unsafe extern "system" fn answer(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    let done = LRESULT(0);
    unsafe {
        match message {
            // The app you are in stays the one that hears the keyboard.
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                with(Shown::draw);
                let _ = ValidateRect(Some(window), None);
                return done;
            }
            WM_TIMER => {
                let over = with(|s| {
                    if s.mouse.is_none() {
                        s.alone += TICK;
                    }
                    s.alone >= s.stays
                });
                if over == Some(true) {
                    finish(Answer::Gone);
                }
                return done;
            }
            WM_MOUSEMOVE => {
                let first = with(|s| {
                    let first = s.mouse.is_none();
                    s.mouse = Some(s.at(long));
                    first
                });
                if first == Some(true) {
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 });
                }
                let _ = InvalidateRect(Some(window), None, false);
                return done;
            }
            WM_MOUSELEAVE => {
                with(|s| s.mouse = None);
                let _ = InvalidateRect(Some(window), None, false);
                return done;
            }
            WM_LBUTTONDOWN => {
                SetCapture(window);
                with(|s| {
                    s.mouse = Some(s.at(long));
                    s.pressed = s.under().filter(|_| s.since.elapsed() >= SETTLE);
                });
                let _ = InvalidateRect(Some(window), None, false);
                return done;
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let given = with(|s| {
                    s.mouse = Some(s.at(long));
                    let pressed = s.pressed.take();
                    s.under().filter(|a| pressed == Some(*a))
                });
                let _ = InvalidateRect(Some(window), None, false);
                if let Some(given) = given.flatten() {
                    finish(given);
                }
                return done;
            }
            SAVE => {
                if let Some(path) = std::env::var_os("ACTIVITY_SAVE") {
                    with(|s| {
                        let (w, h) = s.size();
                        if let Ok((mut c, picture)) = gfx::on_picture(&s.kit, w, h, s.dpi) {
                            c.begin();
                            paint(&mut c, &s.message, h as f32 / (s.dpi / 96.0), s.dark, s.mouse, s.pressed);
                            let _ = c.end();
                            let _ = gfx::save(&s.kit, &picture, &path.to_string_lossy());
                            let _ = std::fs::write(std::path::Path::new(&path).with_extension("txt"), format!("{} | {}", s.message.title, s.message.text));
                        }
                    });
                }
                return done;
            }
            _ => {}
        }
        DefWindowProcW(window, message, wide, long)
    }
}

/// How a waste is asked about.
pub fn question(w: &crate::waste::Waste, icon: &str) -> Message {
    let mut buttons = vec![("Ignore".to_string(), Answer::Ignore)];
    if w.always {
        buttons.push((if w.yes == "Quit" { "Always Quit" } else { "Always" }.into(), Answer::Always));
    }
    buttons.push((w.yes.into(), Answer::Yes));
    Message { title: w.title.clone(), text: w.text.clone(), icon: icon.into(), name: w.name.clone(), buttons }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_words_and_buttons_fit() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        let kit = Kit::new().unwrap();
        let (mut c, _) = gfx::on_picture(&kit, 400, 400, 96.0).unwrap();
        let mut m = Message { title: "Something with a rather long name keeps the processor busy".into(), text: "It has used about 80% of it for 5 minutes, with no window open. It has no window open, but it may be doing something in the background.".into(), name: "x".into(), ..Default::default() };
        for names in [vec![], vec!["Ignore", "Quit"], vec!["Ignore", "Always Quit", "Close Them"]] {
            m.buttons = names.iter().zip([Answer::Ignore, Answer::Always, Answer::Yes]).map(|(n, a)| (n.to_string(), a)).collect();
            let h = height(&mut c, &m);
            c.begin();
            let hits = paint(&mut c, &m, h, false, None, None);
            c.end().unwrap();
            assert_eq!(hits.len(), names.len());
            let words = EDGE + c.paragraph_height(&m.title, WIDE - EDGE * 2.0 - 46.0, HEAD) + 3.0 + c.paragraph_height(&m.text, WIDE - EDGE * 2.0 - 46.0, BODY);
            assert!(words < h - EDGE + 1.0 && hits.iter().all(|(r, _)| r.y > words && r.bottom() < h && r.right() <= WIDE - EDGE + 0.1), "{words} of {h}");
            for (name, (r, _)) in names.iter().zip(&hits) {
                assert!(c.width(name, HEAD) < r.w - 8.0, "{name} is cut off");
            }
        }
    }
}
