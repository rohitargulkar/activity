//! The window: Windows' messages in, drawing out, and a rhythm that does no more than needed.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::{D2D1_WINDOW_STATE_OCCLUDED, ID2D1HwndRenderTarget};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ScreenToClient, ValidateRect};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{QUNS_ACCEPTS_NOTIFICATIONS, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, w};

use crate::gfx::{self, Canvas, Kit};
use crate::kinds::Safe;
use crate::model::{What, World};
use crate::ui::{Command, Hit, Key, Ui, View};
use crate::look::{Look, Looker};
use crate::storage::{self, How, Job, Store};
use crate::waste::{self, Answer, Do, Guard, Waste, Why};
use crate::{close, keep, message, sample, words};

const CLASS: PCWSTR = w!("ActivityWindow");
const SECOND: Duration = Duration::from_secs(1);
/// Asks a window under test to save what it shows. Only listened to when a test set the file's name.
const SAVE: u32 = WM_APP + 1;
/// Asks the one that is open already to come to the front.
const COME: u32 = WM_APP + 2;
/// The other thread has looked at the PC.
const LOOKED: u32 = WM_APP + 4;
/// The thread that knows the disk has something to tell.
const STORED: u32 = WM_APP + 6;

struct App {
    window: HWND,
    kit: Rc<Kit>,
    canvas: Option<(Canvas, ID2D1HwndRenderTarget)>,
    world: World,
    ui: Ui,
    dpi: f32,
    start: Instant,
    next_look: Instant,
    /// Everything has to be drawn again.
    stale: bool,
    moving: bool,
    drawn: Instant,
    /// When the mouse or the keyboard was last used in it.
    touched: Instant,
    battery: bool,
    software: bool,
    tracking: bool,
    /// The app that was asked to close, when, and what it is called.
    asked: Option<(String, Instant, String)>,
    /// Windows with a command line that have just opened: which, when, what opened them, title.
    opened: Vec<(isize, i64, String, String)>,
    picture: HICON,
    /// The newest warning given: which event, and when.
    warned: Option<(i64, Instant)>,
    choices: keep::Choices,
    guard: Guard,
    /// What the small message on the screen asks about.
    asking: Option<Waste>,
    looks: u32,
    demo: bool,
    /// To the thread that looks, and back. `looking`: it hasn't answered yet.
    ask: Sender<()>,
    seen: Receiver<Look>,
    looking: bool,
    /// To the thread that knows the disk, and back. It starts when that tab is opened first.
    disk: Option<(Sender<Job>, Receiver<Store>)>,
    disk_at: Option<Instant>,
    /// How often and how long: turns, looks at the PC, whole pictures, graphs, canvases made. For tests.
    spent: [(u32, Duration); 5],
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Does something with the app, unless it is already busy further up.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// `demo` shows a made-up PC. Then nothing is measured and nothing can be closed.
pub fn run(software: bool, hidden: bool, demo: bool) -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Tests and the made-up PC run beside the one that is really in use, and never in its way.
        let trial = std::env::var_os("ACTIVITY_HOME").is_some();
        let real = !demo && !trial;
        // Tests can't wait for hours.
        let haste = std::env::var("ACTIVITY_HASTE").ok().filter(|_| trial).and_then(|h| h.parse().ok()).unwrap_or(1);
        let _one = if real { CreateMutexW(None, true, w!("Local\\rohit-activity")).ok() } else { None };
        if real && GetLastError() == ERROR_ALREADY_EXISTS {
            // It is open already: bring that one to the front.
            if !hidden && let Ok(window) = FindWindowW(CLASS, None) {
                let mut owner = 0;
                GetWindowThreadProcessId(window, Some(&mut owner));
                let _ = AllowSetForegroundWindow(owner);
                let _ = PostMessageW(Some(window), COME, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(answer),
            hInstance: module.into(),
            hIcon: LoadIconW(Some(module.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
        let window = CreateWindowExW(WS_EX_APPWINDOW, CLASS, w!("Activity"), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 1000, 700, None, None, Some(module.into()), None)?;
        let dpi = GetDpiForWindow(window) as f32;

        let world = if demo { crate::demo::world() } else { World::default() };
        let (ask, asked) = channel::<()>();
        let (tell, seen) = channel();
        let handle = window.0 as isize;
        std::thread::spawn(move || {
            let mut looker = Looker::default();
            while asked.recv().is_ok() {
                let _ = tell.send(looker.look());
                let _ = PostMessageW(Some(HWND(handle as *mut _)), LOOKED, WPARAM(0), LPARAM(0));
            }
        });
        let now = Instant::now();
        let mut app = App {
            window, kit: Kit::new()?, canvas: None, world, ui: Ui::default(), dpi, start: now, next_look: now, stale: true, moving: false, drawn: now, touched: now, battery: sample::battery().0, software, tracking: false, asked: None, opened: Vec::new(), picture: class.hIcon, warned: None, choices: if demo { Default::default() } else { keep::Choices::read() }, guard: Guard::new(haste), asking: None, looks: 0, demo, ask, seen, looking: false, disk: None, disk_at: None, spent: Default::default(),
        };
        app.tell_choices();
        app.look_of_windows();
        dress(window, app.ui.dark);
        APP.with(|a| *a.borrow_mut() = Some(app));
        place(window, dpi);
        if !hidden {
            let _ = ShowWindow(window, SW_SHOWNORMAL);
        }
        let hook = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(shown), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let result = rhythm();
        let _ = windows::Win32::UI::Accessibility::UnhookWinEvent(hook);
        keep::unwarn(window);
        message::hide();
        APP.with(|a| *a.borrow_mut() = None);
        result
    }
}

/// In the middle of the screen, a little above, and never larger than fits.
fn place(window: HWND, dpi: f32) {
    unsafe {
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut screen);
        let r = screen.rcWork;
        let (sw, sh) = (r.right - r.left, r.bottom - r.top);
        let (w, h) = (((1000.0 * dpi / 96.0) as i32).min(sw * 9 / 10), ((720.0 * dpi / 96.0) as i32).min(sh * 9 / 10));
        let _ = SetWindowPos(window, None, r.left + (sw - w) / 2, r.top + (sh - h) * 2 / 5, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
}

/// The shadow and round corners that every window has, and a dark edge when it is dark.
fn dress(window: HWND, dark: bool) {
    unsafe {
        let dark = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4);
        let _ = DwmExtendFrameIntoClientArea(window, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 });
    }
}

/// Takes messages, looks at the PC once a second, and draws when there is something new to see.
fn rhythm() -> Result<()> {
    loop {
        let mut message = MSG::default();
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        let wait = with(|a| a.turn()).unwrap_or(SECOND);
        unsafe {
            // Rounded up, so it doesn't wake just before the time and find nothing to do.
            MsgWaitForMultipleObjectsEx(None, wait.as_micros().div_ceil(1000).min(1000) as u32, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
}

impl App {
    /// Does what is due. Returns how long nothing is.
    fn turn(&mut self) -> Duration {
        let now = Instant::now();
        self.spent[0].0 += 1;
        if now >= self.next_look {
            self.look();
            self.next_look += SECOND;
            // After the PC slept, or was too busy: start over instead of catching up.
            if self.next_look < now {
                self.next_look = now + SECOND;
            }
        }
        let until_look = self.next_look.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
        if !self.visible() {
            return until_look;
        }
        // The graph moves slowly. Drawing it twice per pixel looks smooth, more would be waste.
        let most = if self.battery { 15.0 } else { 30.0 };
        let often = (self.ui.speed() * self.dpi / 96.0 * 2.0).clamp(1.0, most);
        let glide = if self.ui.glides() { Duration::from_secs_f32(1.0 / often) } else { SECOND };
        // Not more pictures than a screen shows. Nothing else holds this back: on a window that
        // is drawn without the graphics chip Windows doesn't wait for the screen.
        let whole = self.stale || self.moving;
        let apart = if whole { Duration::from_millis(if self.battery || self.world_moves() { 32 } else { 15 }) } else { glide };
        let since = self.drawn.elapsed();
        if since < apart {
            return (apart - since).min(until_look);
        }
        if whole || self.ui.glides() {
            self.draw(whole);
        }
        (if self.moving { apart } else { glide }).min(until_look)
    }

    /// Nobody touches the window: what moves in it does so because the numbers changed.
    fn world_moves(&self) -> bool {
        self.touched.elapsed() > Duration::from_millis(1200)
    }

    fn count(&mut self, what: usize, since: Instant) {
        self.spent[what].0 += 1;
        self.spent[what].1 += since.elapsed();
    }

    fn visible(&self) -> bool {
        unsafe {
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(self.window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            IsWindowVisible(self.window).as_bool() && !IsIconic(self.window).as_bool() && cloaked == 0
        }
    }

    fn look(&mut self) {
        if self.demo || self.looking {
            return;
        }
        self.looking = self.ask.send(()).is_ok();
    }

    fn looked(&mut self) {
        self.looking = false;
        let Ok(look) = self.seen.try_recv() else { return };
        let began = Instant::now();
        self.world.take(look);
        self.count(1, began);
        self.battery = sample::battery().0;
        self.stale = true;
        // The tab about the disk keeps up by itself while it is looked at.
        if self.ui.storage && self.disk_at.is_some_and(|at| at.elapsed() > Duration::from_secs(60)) && self.visible() {
            self.on_disk(Job::Look);
        }
        let now = sample::now();
        // Windows that were there for a moment only.
        let opened = std::mem::take(&mut self.opened);
        for (window, at, by, title) in opened {
            let there = unsafe { IsWindowVisible(HWND(window as *mut _)).as_bool() };
            if !there {
                self.world.flashed(&title, by, at);
            } else if now - at < 25_000_000 {
                self.opened.push((window, at, by, title));
            }
        }
        self.warn();
        self.watch();
        if let Some((id, since, name)) = self.asked.clone() {
            match self.world.groups.iter().find(|g| g.id == id) {
                None => {
                    self.ui.note = None;
                    self.asked = None;
                }
                Some(g) if since.elapsed() > Duration::from_secs(5) => {
                    let text = if g.windows.is_empty() { format!("{name} closed its window and stays in the background.") } else { format!("{name} is still open. It may be asking you to save something.") };
                    self.ui.note = Some((id, text));
                    self.asked = None;
                }
                Some(_) => {}
            }
        }
    }

    /// Tells about low memory when the window isn't there to show it. Once each time, and not
    /// more than once in ten minutes.
    fn warn(&mut self) {
        if self.warned.is_some_and(|(_, when)| when.elapsed() > Duration::from_secs(30)) && !self.visible() {
            keep::unwarn(self.window);
        }
        let Some(e) = self.world.events.iter().rev().find(|e| e.kind == What::Low) else { return };
        let (at, title) = (e.at, e.title.clone());
        if self.visible() || sample::now() - at > 30_000_000 || self.warned.is_some_and(|(seen, when)| seen == at || when.elapsed() < Duration::from_secs(600)) {
            return;
        }
        let top = self.world.groups.iter().filter(|g| g.id != "windows").max_by_key(|g| g.memory);
        let text = top.map_or_else(|| title.clone(), |g| format!("{} left. {} uses {}. {}", words::memory(self.world.free), g.name, words::memory(g.memory), if g.id.starts_with("work:") { format!("{}.", g.about) } else { String::new() }));
        self.warned = Some((at, Instant::now()));
        keep::warn(self.window, self.picture, "Memory is almost full", text.trim());
    }

    /// Shows in the window what is chosen.
    fn tell_choices(&mut self) {
        self.ui.keep = self.choices.watch;
        let named = |list: &[(String, String)], always| list.iter().map(|(k, n)| (k.clone(), n.clone(), always)).collect::<Vec<_>>();
        self.ui.choices = [named(&self.choices.always, true), named(&self.choices.never, false)].concat();
        self.stale = true;
    }

    /// Looks for waste now and then, and asks about it or closes it as was chosen.
    fn watch(&mut self) {
        self.looks += 1;
        if self.demo || !self.choices.watch || self.asking.is_some() || message::is_open() || (self.guard.haste == 1 && self.looks % 10 != 0) {
            return;
        }
        let mut found = waste::find(&self.world, &self.choices, self.guard.haste);
        for w in found.iter_mut().filter(|w| w.why == Why::Left) {
            w.keys.retain(|k| !waste::wanted_by_chat(&self.world, k.0));
        }
        found.retain(|w| w.why == Why::Builds || !w.keys.is_empty());
        if std::env::var_os("ACTIVITY_HOME").is_some() {
            // A test names the one thing it may touch. Without a name it may touch nothing.
            let only = std::env::var("ACTIVITY_ONLY").unwrap_or_default().to_lowercase();
            // What would have been asked about on this PC, for a test that only looks.
            if let Some(tell) = std::env::var_os("ACTIVITY_TELL") {
                let lines: String = found.iter().map(|w| format!("{} | {} | {} | {} programs\r\n", w.key, w.title, w.text, w.keys.len())).collect();
                let _ = std::fs::OpenOptions::new().create(true).append(true).open(tell).and_then(|mut f| std::io::Write::write_all(&mut f, lines.as_bytes()));
            }
            found.retain(|w| !only.is_empty() && w.group.contains(&only));
        }
        if found.is_empty() {
            return;
        }
        match self.guard.choose(found, &self.choices, self.someone_is_there(), sample::now()) {
            Some(Do::Quit(w)) => drop(self.put_away(&w, true)),
            Some(Do::Ask(w)) => {
                let icon = self.world.find(&w.group).map(|g| g.icon.clone()).unwrap_or_default();
                if message::show(self.window, &self.kit, message::question(&w, &icon), self.ui.dark, Duration::from_secs(25)) {
                    self.asking = Some(w);
                }
            }
            None => {}
        }
    }

    /// Whether a question would be seen, and not over a film, a game or a talk.
    fn someone_is_there(&self) -> bool {
        if std::env::var_os("ACTIVITY_HOME").is_some() {
            return true;
        }
        unsafe {
            let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
            let used = GetLastInputInfo(&mut last).as_bool() && windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(last.dwTime) < 60_000;
            used && SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_ACCEPTS_NOTIFICATIONS)
        }
    }

    /// Closes what was found, after looking once more. Returns what came of it, in a title and a text.
    fn put_away(&mut self, w: &Waste, unasked: bool) -> (String, String) {
        let keys = waste::still(&self.world, w, self.guard.haste);
        let now = sample::now();
        // One that is quit unasked has its time already.
        if !unasked {
            self.guard.done(&w.key, self.choices.always.iter().any(|(k, _)| *k == w.key), now);
        }
        let Some(g) = self.world.groups.iter().find(|g| g.id == w.group).filter(|_| !keys.is_empty()) else {
            return ("Nothing to close anymore".into(), if w.why == Why::Chats { "A chat went on working, or was closed already.".into() } else { "It has ended by itself.".into() });
        };
        let (name, by, windows) = (g.name.clone(), g.by.clone(), g.windows.clone());
        let memory: u64 = g.members.iter().chain(self.world.groups.iter().filter(|o| o.id != g.id).flat_map(|o| &o.members)).filter(|m| keys.contains(&m.key)).map(|m| m.memory).sum();
        if w.why != Why::Chats && !windows.is_empty() {
            // It can still ask to save.
            let asked = close::ask(&windows);
            return if asked > 0 { (format!("Asked {name} to close"), "It may want to know about changes you haven\u{2019}t saved.".into()) } else { (format!("Couldn\u{2019}t close {name}"), "It didn\u{2019}t take the question.".into()) };
        }
        let wanted_gone = g.safe == Safe::Yes && waste::started_by_windows(g) && !self.choices.unwanted.contains(&g.id);
        let result = close::end(&keys);
        self.next_look = Instant::now() + Duration::from_millis(250);
        self.stale = true;
        if result.ended == 0 && result.refused > 0 {
            self.guard.never(&w.key);
            return (format!("{} couldn\u{2019}t be closed", if w.why == Why::Chats { "The chats" } else { name.as_str() }), "Windows didn\u{2019}t allow it. It may belong to an administrator.".into());
        }
        if wanted_gone {
            self.choices.unwanted.push(w.group.clone());
            self.choices.save();
        }
        let what = if w.why == Why::Chats { "Idle chats".to_string() } else if w.why == Why::Left { "Leftovers".to_string() } else { name };
        let freed = format!("{} used {}.", if result.ended == 1 { "It" } else { "They" }, words::memory(memory));
        self.world.add(crate::model::Event {
            at: now, kind: What::Quit, short: format!("{what} quit"), title: format!("Activity quit {}", if w.why == Why::Chats { "idle chats" } else if w.why == Why::Left { "leftovers" } else { &what }),
            what: format!("{freed} {}", if unasked { "You chose to always quit this. You can take that back where Keep watching is." } else { "You said so in the message." }), by,
        });
        let title = if w.why == Why::Chats || w.why == Why::Left { format!("{what} closed") } else { format!("Closed {what}") };
        (title, freed)
    }

    /// Gives the thread that knows the disk something to do.
    fn on_disk(&mut self, job: Job) {
        if self.demo {
            self.ui.store = storage::demo();
            return;
        }
        if self.disk.is_none() {
            let Some(home) = storage::Home::new() else { return };
            let ((ask, asked), (tell, told)) = (channel(), channel());
            let window = self.window.0 as isize;
            std::thread::spawn(move || unsafe {
                // It must not get in the way of anything.
                let _ = windows::Win32::System::Threading::SetThreadPriority(windows::Win32::System::Threading::GetCurrentThread(), windows::Win32::System::Threading::THREAD_PRIORITY_LOWEST);
                storage::work(&home, asked, |store| {
                    let _ = tell.send(store);
                    let _ = PostMessageW(Some(HWND(window as *mut _)), STORED, WPARAM(0), LPARAM(0));
                });
            });
            self.disk = Some((ask, told));
        }
        if matches!(job, Job::Look) {
            // Not twice at once: it reads much.
            if self.disk_at.is_some_and(|at| at.elapsed() < Duration::from_secs(10)) {
                return;
            }
            self.disk_at = Some(Instant::now());
            self.ui.store.looking = self.ui.store.places.is_empty();
        }
        if let Some((ask, _)) = &self.disk {
            let _ = ask.send(job);
        }
    }

    /// Someone answered the small message, or nobody did. Returns whether to come to the front.
    fn answered(&mut self, answer: Answer) -> bool {
        let Some(w) = self.asking.take() else { return false };
        match answer {
            Answer::Gone => return false,
            Answer::Yes if w.why == Why::Builds => {
                self.ui.show_app(&w.group);
                return true;
            }
            Answer::Ignore => {
                if w.lasting {
                    self.choices.choose(false, &w.key, &w.name);
                    self.choices.save();
                    self.tell_choices();
                } else {
                    self.guard.never(&w.key);
                }
                return false;
            }
            Answer::Always => {
                self.choices.choose(true, &w.key, &w.name);
                self.choices.save();
                self.tell_choices();
            }
            Answer::Yes => {}
        }
        let (title, text) = self.put_away(&w, false);
        let icon = self.world.find(&w.group).map(|g| g.icon.clone()).unwrap_or_default();
        message::show(self.window, &self.kit, message::Message { title, text, icon, name: w.name, buttons: Vec::new() }, self.ui.dark, Duration::from_secs(4));
        false
    }

    fn size(&self) -> (u32, u32) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.window, &mut r);
        }
        (r.right.max(1) as u32, r.bottom.max(1) as u32)
    }

    fn draw(&mut self, all: bool) {
        let began = Instant::now();
        let (w, h) = self.size();
        if self.canvas.is_none() {
            match gfx::on_window(&self.kit, self.window, w, h, self.dpi, self.software) {
                Ok(made) => self.canvas = Some(made),
                Err(_) => return,
            }
            self.count(4, began);
        }
        let (canvas, target) = self.canvas.as_mut().unwrap();
        // Behind a locked screen nothing can be seen.
        if unsafe { target.CheckWindowState() } == D2D1_WINDOW_STATE_OCCLUDED && !all && std::env::var_os("ACTIVITY_HOME").is_none() {
            self.drawn = Instant::now();
            return;
        }
        let clock = self.start.elapsed().as_secs_f64();
        let scale = self.dpi / 96.0;
        canvas.begin();
        if all {
            self.moving = self.ui.paint(canvas, &self.world, w as f32 / scale, h as f32 / scale, clock, sample::now());
            self.stale = false;
        } else {
            self.ui.paint_graph(canvas, &self.world, sample::now());
        }
        if canvas.end().is_err() {
            // The graphics chip was reset or the screen changed: start again with a new canvas.
            self.canvas = None;
            self.stale = true;
        }
        self.count(if all { 2 } else { 3 }, began);
        self.drawn = Instant::now();
    }

    /// Light or dark, and whether things may move, as Windows is set.
    fn look_of_windows(&mut self) {
        let mut light = 1u32;
        let mut size = 4u32;
        let mut motion = BOOL::from(true);
        unsafe {
            let _ = RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut light).cast()), Some(&mut size));
            let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut motion).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        }
        self.ui.dark = light == 0;
        self.ui.motion = motion.as_bool();
        self.stale = true;
    }

    fn at(&self, l: LPARAM) -> (f32, f32) {
        let scale = self.dpi / 96.0;
        ((l.0 as i16) as f32 / scale, ((l.0 >> 16) as i16) as f32 / scale)
    }

    fn save(&mut self) {
        let Some(path) = std::env::var_os("ACTIVITY_SAVE") else { return };
        let (w, h) = self.size();
        let scale = self.dpi / 96.0;
        let Ok((mut canvas, picture)) = gfx::on_picture(&self.kit, w, h, self.dpi) else { return };
        for _ in 0..40 {
            canvas.begin();
            let more = self.ui.paint(&mut canvas, &self.world, w as f32 / scale, h as f32 / scale, self.start.elapsed().as_secs_f64(), sample::now());
            if canvas.end().is_err() || !more {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let _ = gfx::save(&self.kit, &picture, &path.to_string_lossy());
        let _ = std::fs::write(std::path::Path::new(&path).with_extension("txt"), format!("drawn whole {} times: the bar moved in {}, the list in {}, icons were missing in {}", self.ui.drawn[0], self.ui.drawn[1], self.ui.drawn[2], self.ui.drawn[3]) + &format!("; turns, looks, whole, graph, canvases: {:?}", self.spent.map(|(n, t)| format!("{n} in {:.0} ms", t.as_secs_f64() * 1000.0))));
    }
}

/// Shows the window, wherever it was.
fn come(window: HWND) {
    unsafe {
        with(|a| a.stale = true);
        let _ = ShowWindow(window, if IsIconic(window).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(window);
    }
}

/// Does what the user asked for. Not while the app is borrowed: Windows answers some of these
/// with messages at once.
fn carry_out(window: HWND, command: Option<Command>) {
    let Some(command) = command else { return };
    if matches!(command, Command::Ask(_) | Command::End(..) | Command::Keep(_) | Command::Forget(_) | Command::Clean(_) | Command::Show(_) | Command::Open(_)) && with(|a| a.demo) != Some(false) {
        return;
    }
    unsafe {
        match command {
            Command::CloseWindow => drop(PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0))),
            Command::Keep(on) => {
                with(|a| {
                    a.choices.watch = on;
                    if !keep::set(&a.choices) {
                        a.choices.watch = false;
                    }
                    if !a.choices.watch {
                        a.asking = None;
                        message::hide();
                    }
                    a.tell_choices();
                });
            }
            Command::Forget(key) => {
                with(|a| {
                    a.choices.forget(&key);
                    a.choices.save();
                    a.tell_choices();
                });
            }
            Command::LookAtDisk => drop(with(|a| a.on_disk(Job::Look))),
            Command::Clean(ids) => drop(with(|a| a.on_disk(Job::Clean(ids)))),
            Command::Show(id) => {
                let place = with(|a| a.ui.store.places.iter().find(|p| p.id == id).map(|p| (p.how, p.roots.first().cloned()))).flatten();
                let what = match place {
                    Some((How::Apps, _)) => "ms-settings:appsfeatures".into(),
                    Some((_, Some(root))) => root.into_os_string(),
                    _ => return,
                };
                let _ = std::process::Command::new("explorer.exe").arg(what).spawn();
            }
            Command::Open(path) => {
                use std::os::windows::process::CommandExt;
                let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
            }
            Command::Minimize => drop(ShowWindow(window, SW_MINIMIZE)),
            Command::Zoom => drop(ShowWindow(window, if IsZoomed(window).as_bool() { SW_RESTORE } else { SW_MAXIMIZE })),
            Command::Ask(id) => {
                with(|a| {
                    let Some(g) = a.world.groups.iter().find(|g| g.id == id) else { return };
                    let asked = close::ask(&g.windows);
                    let text = if asked > 0 { format!("Asked {} to close.", g.name) } else { format!("{} didn\u{2019}t take the question. You can force it to quit.", g.name) };
                    a.asked = (asked > 0).then(|| (id.clone(), Instant::now(), g.name.clone()));
                    a.ui.note = Some((id, text));
                    a.stale = true;
                });
            }
            Command::End(id, mut keys) => {
                with(|a| {
                    if !a.world.groups.iter().any(|g| g.id == id && g.safe != Safe::Never) {
                        return;
                    }
                    // The ones that started the others first, so they can't start them again.
                    keys.sort_by_key(|k| k.1);
                    let result = close::end(&keys);
                    // If Windows starts it again, that is worth a question.
                    if result.ended > 0 && !a.choices.unwanted.contains(&id) && a.world.groups.iter().any(|g| g.id == id && g.safe == Safe::Yes && waste::started_by_windows(g)) {
                        a.choices.unwanted.push(id.clone());
                        a.choices.save();
                    }
                    let text = match result.refused {
                        0 => format!("Ended {}.", crate::words::count(result.ended, "program")),
                        n => format!("Windows didn\u{2019}t allow it for {}. They may belong to an administrator.", crate::words::count(n, "program")),
                    };
                    a.ui.note = Some((id, text));
                    a.next_look = Instant::now() + Duration::from_millis(250);
                    a.stale = true;
                });
            }
        }
    }
}

/// Windows tells that some window has appeared. Only those with a command line matter here.
unsafe extern "system" fn shown(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != 0 || child != 0 || window.is_invalid() {
        return;
    }
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(window, &mut class) } as usize;
    let class = String::from_utf16_lossy(&class[..len]);
    if class != "ConsoleWindowClass" && class != "CASCADIA_HOSTING_WINDOW_CLASS" {
        return;
    }
    let mut owner = 0;
    let mut title = [0u16; 200];
    let title = unsafe {
        GetWindowThreadProcessId(window, Some(&mut owner));
        let len = GetWindowTextW(window, &mut title).max(0) as usize;
        String::from_utf16_lossy(&title[..len])
    };
    with(|a| {
        let all = sample::processes(&mut Vec::new());
        let by = a.world.opener(&all, owner);
        a.opened.push((window.0 as isize, sample::now(), by, title));
    });
}

fn pasted(window: HWND) -> Option<String> {
    const TEXT: u32 = 13;
    unsafe {
        OpenClipboard(Some(window)).ok()?;
        let found = GetClipboardData(TEXT).ok().and_then(|data| {
            let memory = HGLOBAL(data.0);
            let start = GlobalLock(memory) as *const u16;
            if start.is_null() {
                return None;
            }
            let len = (0..200).take_while(|i| *start.add(*i) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(start, len));
            let _ = GlobalUnlock(memory);
            Some(text)
        });
        let _ = CloseClipboard();
        found
    }
}

fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

unsafe extern "system" fn answer(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    let done = LRESULT(0);
    if matches!(message, WM_MOUSEFIRST..=WM_MOUSELAST | WM_KEYFIRST..=WM_KEYLAST | WM_SIZE | WM_SHOWWINDOW | WM_ACTIVATE) {
        with(|a| a.touched = Instant::now());
    }
    unsafe {
        match message {
            // The whole window is ours to draw: no title bar. Maximized, Windows makes it larger
            // than the screen by the width of its edges.
            WM_NCCALCSIZE if wide.0 != 0 => {
                if IsZoomed(window).as_bool() {
                    let dpi = GetDpiForWindow(window);
                    let edge = GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    let r = &mut (*(long.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    r.left += edge;
                    r.right -= edge;
                    r.top += edge;
                    r.bottom -= edge;
                }
                return done;
            }
            WM_NCHITTEST => return LRESULT(part_of(window, long) as isize),
            WM_GETMINMAXINFO => {
                let scale = GetDpiForWindow(window) as f32 / 96.0;
                (*(long.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (600.0 * scale) as i32, y: (440.0 * scale) as i32 };
                return done;
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                with(|a| {
                    a.stale = true;
                    a.draw(true);
                });
                let _ = ValidateRect(Some(window), None);
                return done;
            }
            WM_SIZE => {
                with(|a| {
                    let (w, h) = a.size();
                    if let Some((_, target)) = &a.canvas && target.Resize(&D2D_SIZE_U { width: w, height: h }).is_err() {
                        a.canvas = None;
                    }
                    // While an edge is dragged only messages run, so it is drawn here.
                    if wide.0 as u32 != SIZE_MINIMIZED {
                        a.draw(true);
                    }
                });
                return done;
            }
            WM_DPICHANGED => {
                with(|a| {
                    a.dpi = (wide.0 & 0xFFFF) as f32;
                    a.canvas = None;
                    a.stale = true;
                });
                let r = &*(long.0 as *const RECT);
                let _ = SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                return done;
            }
            WM_ACTIVATE => {
                with(|a| {
                    a.ui.active = wide.0 & 0xFFFF != 0;
                    a.stale = true;
                    // Back from Explorer, or from anywhere: something may have changed.
                    if a.ui.active && a.ui.storage {
                        a.on_disk(Job::Look);
                    }
                });
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED => {
                let dark = with(|a| {
                    a.look_of_windows();
                    a.ui.dark
                });
                if let Some(dark) = dark {
                    dress(window, dark);
                }
            }
            WM_MOUSEMOVE => {
                with(|a| {
                    if !a.tracking {
                        a.tracking = true;
                        let mut wanted = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
                        let _ = TrackMouseEvent(&mut wanted);
                    }
                    let (x, y) = a.at(long);
                    a.ui.moved(&a.world, x, y);
                    a.stale = true;
                });
                return done;
            }
            WM_MOUSELEAVE => {
                with(|a| {
                    a.tracking = false;
                    a.ui.left();
                    a.stale = true;
                });
                return done;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                SetCapture(window);
                with(|a| {
                    let (x, y) = a.at(long);
                    a.ui.press(&a.world, x, y);
                    a.stale = true;
                });
                return done;
            }
            WM_LBUTTONUP => {
                let command = with(|a| {
                    let (x, y) = a.at(long);
                    a.stale = true;
                    a.ui.release(&a.world, x, y)
                });
                let _ = ReleaseCapture();
                carry_out(window, command.flatten());
                return done;
            }
            WM_CAPTURECHANGED => {
                with(|a| {
                    a.ui.cancel();
                    a.stale = true;
                });
                return done;
            }
            WM_MOUSEWHEEL => {
                with(|a| {
                    a.ui.wheel((wide.0 >> 16) as i16 as f32 / 120.0 * 3.0);
                    a.stale = true;
                });
                return done;
            }
            WM_SETCURSOR if long.0 as u16 as u32 == HTCLIENT => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let _ = ScreenToClient(window, &mut p);
                let text = with(|a| {
                    let s = a.dpi / 96.0;
                    a.ui.hit(p.x as f32 / s, p.y as f32 / s) == Some(Hit::Search)
                });
                if text == Some(true) && let Ok(cursor) = LoadCursorW(None, IDC_IBEAM) {
                    SetCursor(Some(cursor));
                    return LRESULT(1);
                }
            }
            WM_CHAR => {
                let unit = wide.0 as u16;
                with(|a| {
                    if let Ok(text) = String::from_utf16(&[unit]) {
                        a.ui.typed(&text);
                        a.stale = true;
                    }
                });
                return done;
            }
            WM_KEYDOWN => {
                let (key, control) = (VIRTUAL_KEY(wide.0 as u16), down(VK_CONTROL));
                if control && key == VK_Q {
                    // Really ends it, whatever the switch says.
                    with(|a| a.ui.keep = false);
                    carry_out(window, Some(Command::CloseWindow));
                    return done;
                }
                if control && key == VK_W {
                    carry_out(window, Some(Command::CloseWindow));
                    return done;
                }
                if control && key == VK_V {
                    if let Some(text) = pasted(window) {
                        with(|a| {
                            a.ui.typed(&text);
                            a.stale = true;
                        });
                    }
                    return done;
                }
                let key = match key {
                    VK_UP => Key::Up,
                    VK_DOWN => Key::Down,
                    VK_LEFT => Key::Left,
                    VK_RIGHT => Key::Right,
                    VK_HOME => Key::First,
                    VK_END => Key::Last,
                    VK_RETURN => Key::Enter,
                    VK_ESCAPE => Key::Escape,
                    VK_BACK => Key::Back,
                    VK_DELETE => Key::Delete,
                    VK_F if control => Key::Find,
                    VK_A if control => Key::All,
                    VK_I if control => Key::Info,
                    VK_1 if control => Key::View(View::Memory),
                    VK_2 if control => Key::View(View::Processor),
                    VK_3 if control => Key::Storage,
                    _ => return done,
                };
                let command = with(|a| {
                    a.stale = true;
                    a.ui.key(&a.world, key)
                });
                carry_out(window, command.flatten());
                return done;
            }
            SAVE => {
                with(|a| a.save());
                return done;
            }
            WM_CLOSE if with(|a| a.ui.keep) == Some(true) => {
                // Out of sight, but watching on. What was only needed for drawing goes.
                let _ = ShowWindow(window, SW_HIDE);
                with(|a| {
                    a.canvas = None;
                    a.ui.hide();
                });
                let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
                return done;
            }
            LOOKED => {
                with(|a| a.looked());
                return done;
            }
            STORED => {
                with(|a| {
                    while let Some(store) = a.disk.as_ref().and_then(|(_, told)| told.try_recv().ok()) {
                        a.ui.store = store;
                        a.stale = true;
                    }
                });
                return done;
            }
            message::ANSWERED => {
                if with(|a| a.answered(Answer::from(wide.0))) == Some(true) {
                    come(window);
                }
                return done;
            }
            COME => {
                come(window);
                return done;
            }
            // Someone clicked the warning.
            keep::CLICKED => {
                const CLICK: u32 = WM_USER + 5;
                if long.0 as u32 == CLICK || long.0 as u32 == WM_LBUTTONUP {
                    with(|a| {
                        if let Some((at, _)) = a.warned {
                            a.ui.show_event(&a.world, at);
                        }
                    });
                    keep::unwarn(window);
                    come(window);
                }
                return done;
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return done;
            }
            _ => {}
        }
        DefWindowProcW(window, message, wide, long)
    }
}

/// Which part of the window is at this place: an edge to resize it, the bar to move it, or inside.
fn part_of(window: HWND, long: LPARAM) -> u32 {
    unsafe {
        let mut r = RECT::default();
        let _ = GetWindowRect(window, &mut r);
        let (x, y) = ((long.0 as i16) as i32, ((long.0 >> 16) as i16) as i32);
        let dpi = GetDpiForWindow(window);
        let edge = (GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)) * 3 / 4;
        if !IsZoomed(window).as_bool() {
            let (left, right, top, bottom) = (x < r.left + edge, x >= r.right - edge, y < r.top + edge, y >= r.bottom - edge);
            let part = match (left, right, top, bottom) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, ..) => HTLEFT,
                (_, true, ..) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => 0,
            };
            if part != 0 {
                return part;
            }
        }
        let mut p = POINT { x, y };
        let _ = ScreenToClient(window, &mut p);
        let handle = with(|a| {
            let s = a.dpi / 96.0;
            a.ui.is_handle(p.x as f32 / s, p.y as f32 / s)
        });
        if handle == Some(true) { HTCAPTION } else { HTCLIENT }
    }
}

