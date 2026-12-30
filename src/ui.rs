//! What the window shows and how it answers to the mouse and the keyboard. It knows nothing of
//! the window itself: it draws on a canvas and gives back what should be done.
//!
//! The look follows Apple's Human Interface Guidelines, as Macbar does: 13-point text, colour
//! only where it means something and never as the only sign, what matters most at the top, more
//! detail only when asked for (triangles, the inspector at the side), and a question before
//! anything that can't be undone. How it is drawn and how it moves is in `ui/paint.rs`.

mod paint;
pub use paint::draw_button;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1PathGeometry};

use crate::gfx::*;
use crate::kinds::Safe;
use crate::model::{Event, Group, What, World};
use crate::words;

const SECOND: i64 = 10_000_000;
pub const BAR: f32 = 52.0;
const SIDE: f32 = 280.0;
const ROW: f32 = 42.0;
const PART: f32 = 24.0;
const HEADS: f32 = 30.0;
/// Apps below this are shown together as one line until asked for.
const SMALL_MEMORY: f32 = (30u64 << 20) as f32;
const SMALL_CPU: f32 = 0.5;
/// The line that stands for the small ones.
pub const SMALLS: &str = "small";
/// What isn't among the biggest, in the bar and the graph.
const REST: &str = "rest";
pub const SPANS: [(usize, &str); 3] = [(120, "2 min"), (600, "10 min"), (1800, "30 min")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Memory,
    Processor,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Light(u8),
    View(View),
    /// The tab about the disk, and what can be done in it.
    Storage,
    Place(String),
    /// The triangle of a place, and something in it.
    Unfold(String),
    Open(std::path::PathBuf),
    Clean(String),
    CleanAll,
    Show(String),
    Span(usize),
    Search,
    ClearSearch,
    Info,
    Stop,
    Graph,
    Row(String),
    /// An app's part of the bar, or its name below.
    Part(String),
    Arrow(String),
    Sort(View),
    Event(i64),
    Now,
    Quit,
    Force,
    Yes,
    No,
    /// Whether to watch on when the window is closed.
    Keep,
    /// Takes back what was chosen about something.
    Forget(String),
    /// Behind a question: takes clicks so that nothing else gets them.
    Shade,
}

/// What the window should do.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    CloseWindow,
    Minimize,
    Zoom,
    /// Ask this app's windows to close.
    Ask(String),
    /// End these processes of this app: the ones that were there when the question was asked.
    End(String, Vec<crate::sample::Key>),
    /// Watch on when the window is closed, or don't.
    Keep(bool),
    /// Ask about this again.
    Forget(String),
    /// Look at what fills the disk.
    LookAtDisk,
    /// Delete what is in these places.
    Clean(Vec<String>),
    /// Open this place in Explorer.
    Show(String),
    /// Show this file or folder in Explorer.
    Open(std::path::PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub id: String,
    pub title: String,
    pub text: String,
    pub yes: &'static str,
    pub keys: Vec<crate::sample::Key>,
    /// The places on the disk it is about, if it isn't about an app.
    pub clean: Vec<String>,
}

pub struct Theme {
    pub window: Ink,
    /// What lies on the window.
    pub card: Ink,
    /// What lies in front of everything: a question, a message, the bubble in the graph.
    pub sheet: Ink,
    /// The fine edge of both.
    pub edge: Ink,
    /// What marks the choice that is on.
    pub thumb: Ink,
    /// Signs that are on, on a card.
    pub link: Ink,
    pub ink: Ink,
    pub dim: Ink,
    pub line: Ink,
    pub field: Ink,
    pub button: Ink,
    pub hover: Ink,
    pub track: Ink,
    pub accent: Ink,
    pub picked: Ink,
    pub picked_behind: Ink,
    pub good: Ink,
    pub warn: Ink,
    pub red: Ink,
    pub rest: Ink,
    /// Windows itself, in the bar and the graph.
    pub system: Ink,
    pub colours: [Ink; 9],
}

// macOS's system colours. The two inks are its label colours, the second one a little darker
// than Apple's so that small text keeps a contrast of 4.5 to 1.
const LIGHT: Theme = Theme {
    window: Ink::hex(0xF1F1F5),
    card: Ink::hex(0xFFFFFF),
    sheet: Ink::hex(0xFFFFFF),
    edge: Ink(0.0, 0.0, 0.0, 0.055),
    thumb: Ink::hex(0xFFFFFF),
    link: Ink::hex(0x0A62E6),
    ink: Ink(0.0, 0.0, 0.0, 0.87),
    dim: Ink(0.0, 0.0, 0.0, 0.58),
    line: Ink(0.0, 0.0, 0.0, 0.10),
    field: Ink(0.0, 0.0, 0.0, 0.055),
    button: Ink(0.0, 0.0, 0.0, 0.07),
    hover: Ink(0.0, 0.0, 0.0, 0.04),
    track: Ink(0.0, 0.0, 0.0, 0.06),
    accent: Ink::hex(0x0A62E6),
    picked: Ink::hex(0x0A62E6),
    picked_behind: Ink(0.0, 0.0, 0.0, 0.10),
    good: Ink::hex(0x17703A),
    warn: Ink::hex(0x9A5200),
    red: Ink::hex(0xC4001A),
    rest: Ink::hex(0xD3D3DA),
    system: Ink::hex(0xB1B1BA),
    colours: [Ink::hex(0x007AFF), Ink::hex(0xFF9500), Ink::hex(0xAF52DE), Ink::hex(0x30B0C7), Ink::hex(0xFF2D55), Ink::hex(0x34C759), Ink::hex(0x5856D6), Ink::hex(0xA2845E), Ink::hex(0xFFCC00)],
};

const DARK: Theme = Theme {
    window: Ink::hex(0x151517),
    card: Ink::hex(0x222226),
    sheet: Ink::hex(0x303036),
    edge: Ink(1.0, 1.0, 1.0, 0.075),
    thumb: Ink::hex(0x5E5E66),
    link: Ink::hex(0x4DA3FF),
    ink: Ink(1.0, 1.0, 1.0, 0.88),
    dim: Ink(1.0, 1.0, 1.0, 0.60),
    line: Ink(1.0, 1.0, 1.0, 0.11),
    field: Ink(1.0, 1.0, 1.0, 0.08),
    button: Ink(1.0, 1.0, 1.0, 0.12),
    hover: Ink(1.0, 1.0, 1.0, 0.05),
    track: Ink(1.0, 1.0, 1.0, 0.07),
    accent: Ink::hex(0x0A62E6),
    picked: Ink::hex(0x0A62E6),
    picked_behind: Ink(1.0, 1.0, 1.0, 0.13),
    good: Ink::hex(0x5FD38A),
    warn: Ink::hex(0xFFB340),
    red: Ink::hex(0xFF8A84),
    rest: Ink::hex(0x47474E),
    system: Ink::hex(0x66666F),
    colours: [Ink::hex(0x0A84FF), Ink::hex(0xFF9F0A), Ink::hex(0xBF5AF2), Ink::hex(0x40C8E0), Ink::hex(0xFF375F), Ink::hex(0x30D158), Ink::hex(0x7D7AFF), Ink::hex(0xB59469), Ink::hex(0xFFD60A)],
};

pub fn theme(dark: bool) -> &'static Theme {
    if dark { &DARK } else { &LIGHT }
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: String,
    pub name: String,
    pub about: String,
    pub cpu: f32,
    pub memory: f32,
    /// How far in: programs of an app, and small apps when they are shown.
    pub depth: u8,
    pub part: bool,
}

/// The graph's shapes, made once per point and then only moved.
struct Shapes {
    key: (i64, View, usize, [i32; 5], Vec<String>),
    /// Whose it is, its area, and the line along its top.
    bands: Vec<(String, ID2D1PathGeometry, ID2D1PathGeometry)>,
}

/// The graph as a picture, to move it without drawing its shapes again.
struct Still {
    canvas: u32,
    dark: bool,
    lit: Vec<String>,
    picture: ID2D1Bitmap,
}

pub struct Ui {
    /// The tab about the disk is shown.
    pub storage: bool,
    pub store: crate::storage::Store,
    pub store_picked: Option<String>,
    store_open: HashSet<String>,
    /// The line that has the mark, and where it was.
    store_marked: Option<(String, f32)>,
    pub view: View,
    pub sort: View,
    pub span: usize,
    pub picked: Option<String>,
    pub event: Option<i64>,
    pub open: HashSet<String>,
    pub search: String,
    pub searching: bool,
    all_marked: bool,
    /// The moment looked back at, or None for now.
    pub past: Option<i64>,
    /// The moment that the graph is drawn for. It stands still while looking back, so that nothing
    /// moves under the pointer, and behind a question.
    present: i64,
    /// How far that is behind the real time.
    lag: i64,
    pub inspector: bool,
    pub keep: bool,
    /// What was chosen about wasteful things: its key, its name, and whether it is quit unasked.
    pub choices: Vec<(String, String, bool)>,
    pub question: Option<Question>,
    /// The question that is drawn: a moment longer than it is asked.
    asked: Option<Question>,
    asked_at: Option<Instant>,
    /// For so long its yes can't be clicked: a second click that was meant for what was there
    /// before must not end anything.
    settle: Duration,
    /// What came of closing something: for which app, and what to say.
    pub note: Option<(String, String)>,
    pub dark: bool,
    /// The window is in front.
    pub active: bool,
    /// Whether things may move by themselves (Windows' own setting).
    pub motion: bool,
    pub mouse: Option<(f32, f32)>,
    pressed: Option<Hit>,
    scroll: f32,
    scroll_to: f32,
    order: Vec<String>,
    ordered_by: Option<View>,
    /// Apps that have a line of their own. They keep it until they are clearly small.
    large: HashSet<String>,
    top: Vec<String>,
    top_at: (i64, View, usize),
    colours: HashMap<String, usize>,
    places: HashMap<String, f32>,
    shares: HashMap<String, f32>,
    /// The parts of the bar that are on their way to a new width.
    gliding: HashSet<String>,
    last_frame: f64,
    /// Seconds since the last picture.
    passed: f32,
    /// Whether something in this picture is still on its way.
    moves: bool,
    springs: HashMap<String, paint::Spring>,
    /// How much each part of the bar and the graph stands out.
    lit: HashMap<String, f32>,
    /// What the graph last grew for, and how far it has.
    rose: Option<(View, usize)>,
    rise: f32,
    /// How much of the processor reaches to the top of the graph: 25, 50 or 100 percent.
    reach: f32,
    /// The line that has the mark, and what the card at the side tells about.
    marked: Option<String>,
    told: Option<String>,
    hits: Vec<(Rect, Hit)>,
    list: Rect,
    list_height: f32,
    graph: Rect,
    shapes: Option<Shapes>,
    drawing: Option<Still>,
    shown: Vec<Line>,
    /// How often everything was drawn, and how often because the bar moved, the list moved, or an
    /// icon was still to come. Tests look at it.
    pub drawn: [u32; 4],
}

impl Default for Ui {
    fn default() -> Self {
        Ui {
            storage: false, store: Default::default(), store_picked: None, store_open: HashSet::new(), store_marked: None,
            view: View::Memory, sort: View::Memory, span: 120, picked: None, event: None, open: HashSet::new(), search: String::new(), searching: false, all_marked: false, past: None, present: 0, lag: 0, inspector: true, keep: false, choices: Vec::new(), question: None, asked: None, asked_at: None, settle: Duration::from_millis(500), note: None,
            dark: false, active: true, motion: true, mouse: None, pressed: None, scroll: 0.0, scroll_to: 0.0, order: Vec::new(), ordered_by: None, large: HashSet::new(), top: Vec::new(), top_at: (0, View::Memory, 0), colours: HashMap::new(), places: HashMap::new(), shares: HashMap::new(), gliding: HashSet::new(), last_frame: 0.0, passed: 0.0, moves: false, springs: HashMap::new(), lit: HashMap::new(), rose: None, rise: 1.0, reach: 100.0, marked: None, told: None,
            hits: Vec::new(), list: Rect::default(), list_height: 0.0, graph: Rect::default(), shapes: None, drawing: None, shown: Vec::new(), drawn: [0; 4],
        }
    }
}

/// One coloured part of the bar.
struct Share {
    id: String,
    name: String,
    value: f32,
    /// It isn't there at the shown moment, but it is in the graph.
    closed: bool,
}

impl Ui {
    fn theme(&self) -> &'static Theme {
        theme(self.dark)
    }

    /// The point of the timeline that is shown, or None for now.
    fn index(&self, world: &World) -> Option<usize> {
        self.past.map(|at| world.index_at(at))
    }

    // ---- what is shown ----

    /// The apps at the shown moment, without order: id, name, about, processor, memory.
    fn apps(&self, world: &World) -> Vec<Line> {
        let line = |g: &Group, cpu: f32, memory: f32| Line { id: g.id.clone(), name: g.name.clone(), about: g.about.clone(), cpu, memory, depth: 0, part: false };
        match self.index(world) {
            None => world.groups.iter().map(|g| line(g, g.cpu, g.memory as f32)).collect(),
            Some(i) => world
                .tracks
                .iter()
                .filter_map(|(id, t)| {
                    let (cpu, memory) = (*t.cpu.get(i)?, *t.memory.get(i)?);
                    (memory > 0.0).then(|| world.find(id).map(|g| line(g, cpu, memory)))?
                })
                .collect(),
        }
    }

    fn matches(&self, world: &World, line: &Line) -> bool {
        let wanted = self.search.trim().to_lowercase();
        if wanted.is_empty() {
            return true;
        }
        let has = |s: &str| s.to_lowercase().contains(&wanted);
        has(&line.name) || has(&line.about) || world.find(&line.id).is_some_and(|g| has(&g.by) || g.members.iter().any(|m| has(&m.exe) || has(&m.label)))
    }

    /// The list from top to bottom. While the pointer is over it the order stays as it is, so
    /// that nothing moves away under a click.
    fn lines(&mut self, world: &World) -> Vec<Line> {
        let mut apps: Vec<Line> = self.apps(world).into_iter().filter(|l| self.matches(world, l)).collect();
        let steady: HashMap<&str, (f32, f32)> = if self.past.is_none() { world.groups.iter().map(|g| (g.id.as_str(), (g.steady_cpu, g.steady_memory))).collect() } else { HashMap::new() };
        let weight = |l: &Line| {
            let (cpu, memory) = steady.get(l.id.as_str()).copied().unwrap_or((l.cpu, l.memory));
            if self.sort == View::Memory { (memory, cpu) } else { (cpu, memory) }
        };
        let over_list = self.past.is_none() && self.question.is_none() && self.mouse.is_some_and(|(x, y)| self.list.has(x, y));
        let was: HashMap<&str, usize> = self.order.iter().enumerate().map(|(i, id)| (id.as_str(), i)).collect();
        apps.sort_by(|a, b| {
            // Windows itself stays at the end: it is the one that nobody can do anything about.
            let by_kind = (a.id == "windows").cmp(&(b.id == "windows"));
            let by_place = if over_list { was.get(a.id.as_str()).unwrap_or(&usize::MAX).cmp(was.get(b.id.as_str()).unwrap_or(&usize::MAX)) } else { std::cmp::Ordering::Equal };
            let (wa, wb) = (weight(a), weight(b));
            by_kind.then(by_place).then(wb.0.total_cmp(&wa.0)).then(wb.1.total_cmp(&wa.1)).then(a.id.cmp(&b.id))
        });
        if !over_list && self.past.is_none() && self.ordered_by == Some(self.sort) {
            // Two that are about the same size don't change places again and again.
            let mut calm: Vec<Line> = Vec::with_capacity(apps.len());
            let (mut old, fresh): (Vec<Line>, Vec<Line>) = apps.into_iter().partition(|l| was.contains_key(l.id.as_str()));
            old.sort_by_key(|l| was[l.id.as_str()]);
            for l in old.into_iter().chain(fresh) {
                let mine = weight(&l).0;
                let mut at = calm.len();
                while at > 0 && l.id != "windows" && (calm[at - 1].id == "windows" || mine > weight(&calm[at - 1]).0 * 1.08) {
                    at -= 1;
                }
                calm.insert(at, l);
            }
            apps = calm;
        }
        self.ordered_by = Some(self.sort);
        self.order = apps.iter().map(|l| l.id.clone()).collect();

        let searched = !self.search.trim().is_empty();
        let small = |l: &Line| {
            let (cpu, memory) = steady.get(l.id.as_str()).copied().unwrap_or((l.cpu, l.memory));
            let by = if self.large.contains(&l.id) { 0.75 } else { 1.0 };
            let little = memory < SMALL_MEMORY * by && cpu < SMALL_CPU * by * by;
            let fresh = !self.large.contains(&l.id) && self.past.is_none() && world.is_fresh(&l.id);
            !searched && l.id != "windows" && (little || fresh) && self.picked.as_deref() != Some(&l.id) && !world.find(&l.id).is_some_and(|g| !g.windows.is_empty())
        };
        let (smalls, bigs): (Vec<Line>, Vec<Line>) = apps.into_iter().partition(small);
        if !searched && self.past.is_none() {
            self.large = bigs.iter().map(|l| l.id.clone()).collect();
        }
        let mut lines = Vec::new();
        for l in bigs {
            self.with_parts(world, l, &mut lines);
        }
        if !smalls.is_empty() {
            let (cpu, memory) = smalls.iter().fold((0.0, 0.0), |(c, m), l| (c + l.cpu, m + l.memory));
            lines.push(Line { id: SMALLS.into(), name: words::count(smalls.len(), "small program"), about: "Each one uses under 30 MB".into(), cpu, memory, depth: 0, part: false });
            if self.open.contains(SMALLS) {
                for l in smalls {
                    self.with_parts(world, Line { depth: 1, ..l }, &mut lines);
                }
            }
        }
        lines
    }

    fn with_parts(&self, world: &World, line: Line, into: &mut Vec<Line>) {
        let open = self.open.contains(&line.id) && self.past.is_none();
        let (id, depth) = (line.id.clone(), line.depth);
        into.push(line);
        if open && let Some(g) = world.groups.iter().find(|g| g.id == id) {
            let mut members: Vec<&crate::model::Member> = g.members.iter().collect();
            if self.sort == View::Processor {
                members.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
            }
            into.extend(members.into_iter().map(|m| Line { id: format!("{id}\u{1}{}\u{1}{}", m.key.0, m.key.1), name: m.label.clone(), about: if m.exe.is_empty() { String::new() } else { format!("{}, {}", m.exe, m.key.0) }, cpu: m.cpu, memory: m.memory as f32, depth: depth + 1, part: true }));
        }
    }

    /// The apps that used the most over the shown time. They get a colour of their own.
    fn rank(&mut self, world: &World) {
        let last = world.points.back().map_or(0, |p| p.at);
        if self.top_at == (last, self.view, self.span) {
            return;
        }
        self.top_at = (last, self.view, self.span);
        let from = world.points.len().saturating_sub(self.span);
        let mut sums: Vec<(f32, &String)> = world
            .tracks
            .iter()
            .filter(|(id, _)| *id != "windows")
            .map(|(id, t)| (if self.view == View::Memory { &t.memory } else { &t.cpu }.iter().skip(from).sum::<f32>() * if self.top.contains(id) { 1.15 } else { 1.0 }, id))
            .filter(|(sum, _)| *sum > 0.0)
            .collect();
        sums.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
        self.top = sums.into_iter().take(5).map(|(_, id)| id.clone()).collect();
        // A colour stays with an app for as long as it is among the biggest.
        let top = self.top.clone();
        self.colours.retain(|id, _| top.contains(id));
        for id in top {
            if self.colours.contains_key(&id) {
                continue;
            }
            let liked = match id.as_str() {
                "chrome" | "edge" => 0,
                "claude" => 2,
                "offhand" => 3,
                "chatgpt" => 4,
                "security" | "spotify" => 5,
                i if i.starts_with("work:") => 1,
                _ => 6,
            };
            let taken: HashSet<usize> = self.colours.values().copied().collect();
            let colour = (0..9).map(|k| (liked + k) % 9).find(|k| !taken.contains(k)).unwrap_or(liked);
            self.colours.insert(id, colour);
        }
    }

    pub fn colour(&self, id: &str) -> Ink {
        match id {
            "windows" => self.theme().system,
            _ => self.colours.get(id).map_or(self.theme().rest, |c| self.theme().colours[*c]),
        }
    }

    /// The parts of the bar from left to right: the biggest apps, the rest, Windows.
    fn shares(&self, world: &World) -> (Vec<Share>, f32) {
        let i = self.index(world);
        let apps = self.apps(world);
        let value = |l: &Line| if self.view == View::Memory { l.memory } else { l.cpu };
        let (whole, used) = match (self.view, i) {
            (View::Memory, None) => (world.total as f32, world.total.saturating_sub(world.free) as f32),
            (View::Memory, Some(i)) => (world.total as f32, world.total as f32 - world.points[i].free),
            (View::Processor, None) => (100.0, world.cpu),
            (View::Processor, Some(i)) => (100.0, world.points[i].cpu),
        };
        let mut shares: Vec<Share> = self
            .top
            .iter()
            .filter_map(|id| match apps.iter().find(|l| l.id == *id) {
                Some(l) => Some(Share { id: l.id.clone(), name: l.name.clone(), value: value(l), closed: false }),
                // What has a colour in the graph needs a name below it.
                None => world.find(id).map(|g| Share { id: id.clone(), name: g.name.clone(), value: 0.0, closed: true }),
            })
            .collect();
        let windows = apps.iter().find(|l| l.id == "windows").map_or(0.0, value);
        let named: f32 = shares.iter().map(|s| s.value).sum();
        shares.push(Share { id: REST.into(), name: "Everything else".into(), value: (used - named - windows).max(0.0), closed: false });
        shares.push(Share { id: "windows".into(), name: "Windows".into(), value: windows, closed: false });
        (shares, whole.max(1.0))
    }

    fn amount(&self, value: f32) -> String {
        if self.view == View::Memory { words::memory(value as u64) } else { words::percent(value) }
    }

    /// One line that says how the PC is doing.
    pub fn mood(&self, world: &World) -> (&'static str, bool) {
        let share = world.free as f32 / world.total.max(1) as f32;
        if world.total == 0 {
            ("Looking\u{2026}", false)
        } else if share < 0.06 {
            ("Memory is almost full", true)
        } else if share < 0.14 {
            ("Memory is getting tight", true)
        } else if world.points.len() >= 10 && world.points.iter().rev().take(10).all(|p| p.cpu > 85.0) {
            ("The processor is busy", true)
        } else {
            ("Everything is fine", false)
        }
    }

    // ---- answering ----

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let found = self.hits.iter().rev().find(|(r, _)| r.has(x, y)).map(|(_, h)| h.clone());
        // From the moment a question is asked only its answers count, even before it is drawn.
        let ready = self.asked.is_some() && self.asked_at.is_some_and(|at| at.elapsed() >= self.settle);
        if self.question.is_some() && !(matches!(found, Some(Hit::No)) || matches!(found, Some(Hit::Yes)) && ready) {
            return Some(Hit::Shade);
        }
        found
    }

    /// Whether the window can be moved by this place.
    pub fn is_handle(&self, x: f32, y: f32) -> bool {
        y < BAR && self.question.is_none() && self.hit(x, y).is_none()
    }

    /// The moment under this place of the graph.
    fn moment(&self, world: &World, x: f32) -> Option<i64> {
        let (end, late) = self.edge(world);
        let step = self.graph.w / (self.span - 1) as f32;
        let back = ((self.graph.right() - x) / step + late).round().max(0.0) as usize;
        world.points.get(end.saturating_sub(back)).map(|p| p.at)
    }

    fn look_back(&mut self, world: &World, x: f32) {
        if let Some(at) = self.moment(world, x.clamp(self.graph.x, self.graph.right() - 1.0)) {
            self.past = Some(at);
            self.event = None;
        }
    }

    pub fn to_now(&mut self) {
        self.past = None;
        self.event = None;
    }

    pub fn press(&mut self, world: &World, x: f32, y: f32) {
        self.mouse = Some((x, y));
        self.pressed = self.hit(x, y);
        if self.pressed != Some(Hit::Search) && self.pressed != Some(Hit::ClearSearch) {
            self.searching = false;
        }
        self.all_marked = false;
        match self.pressed.clone() {
            Some(Hit::Graph) => self.look_back(world, x),
            Some(Hit::Search) => self.searching = true,
            Some(Hit::Row(id)) => self.pick(id),
            Some(Hit::Place(id)) => self.store_picked = Some(id),
            _ => {}
        }
    }

    fn pick(&mut self, id: String) {
        if self.picked.as_deref() != Some(&id) {
            self.note = None;
        }
        self.picked = Some(id);
        self.event = None;
    }

    pub fn moved(&mut self, world: &World, x: f32, y: f32) {
        self.mouse = Some((x, y));
        if self.pressed == Some(Hit::Graph) {
            self.look_back(world, x);
        }
    }

    /// The mouse went to something else while its button was down.
    pub fn cancel(&mut self) {
        self.pressed = None;
    }

    /// The window goes out of sight. A question must not wait there for hours. When it comes back
    /// it begins afresh.
    pub fn hide(&mut self) {
        (self.question, self.asked) = (None, None);
        (self.present, self.lag, self.rose, self.marked, self.told) = (0, 0, None, None, None);
        self.springs.clear();
        self.shares.clear();
        self.places.clear();
        (self.shapes, self.drawing) = (None, None);
        self.to_now();
        self.cancel();
        self.left();
    }

    pub fn left(&mut self) {
        self.mouse = None;
    }

    /// The button was let go. Something happens only if that was where it was pressed.
    pub fn release(&mut self, world: &World, x: f32, y: f32) -> Option<Command> {
        self.mouse = Some((x, y));
        let pressed = self.pressed.take()?;
        if self.hit(x, y).as_ref() != Some(&pressed) {
            return None;
        }
        self.act(world, pressed)
    }

    fn act(&mut self, world: &World, hit: Hit) -> Option<Command> {
        match hit {
            Hit::Light(0) => return Some(Command::CloseWindow),
            Hit::Light(1) => return Some(Command::Minimize),
            Hit::Light(_) => return Some(Command::Zoom),
            Hit::Storage => return self.show_storage(),
            Hit::Place(_) => {}
            Hit::Unfold(id) => {
                if !self.store_open.remove(&id) {
                    self.store_open.insert(id);
                }
            }
            Hit::Open(path) => return Some(Command::Open(path)),
            Hit::Clean(id) => self.ask_clean(Some(&id)),
            Hit::CleanAll => self.ask_clean(None),
            Hit::Show(id) => return Some(Command::Show(id)),
            Hit::View(view) => {
                self.leave_storage();
                self.view = view;
                self.sort = view;
                self.scroll_to = 0.0;
            }
            Hit::Span(span) => {
                self.span = span;
                self.to_now();
            }
            Hit::ClearSearch => self.search.clear(),
            Hit::Info => self.inspector = !self.inspector,
            Hit::Arrow(id) => {
                if !self.open.remove(&id) {
                    self.open.insert(id);
                }
            }
            Hit::Sort(view) => self.sort = view,
            Hit::Event(at) => {
                if self.event == Some(at) {
                    self.to_now();
                } else {
                    self.show_event(world, at);
                }
            }
            Hit::Now => self.to_now(),
            Hit::Quit | Hit::Stop => return self.quit(world),
            Hit::Force => self.ask_force(world),
            Hit::Yes => return self.question.take().map(|q| {
                // It shows at once that something happens.
                self.store.places.iter_mut().filter(|p| q.clean.contains(&p.id)).for_each(|p| (p.cleaning, p.note) = (true, String::new()));
                q
            }).map(|q| if q.clean.is_empty() { Command::End(q.id, q.keys) } else { Command::Clean(q.clean) }),
            Hit::No => self.question = None,
            Hit::Keep => {
                self.keep = !self.keep;
                return Some(Command::Keep(self.keep));
            }
            Hit::Forget(key) => return Some(Command::Forget(key)),
            Hit::Part(id) => {
                if self.picked.as_deref() == Some(&id) && self.event.is_none() {
                    self.picked = None;
                } else if self.shown.iter().any(|l| l.id == id) {
                    self.pick(id);
                    self.reveal();
                }
            }
            Hit::Graph | Hit::Search | Hit::Row(_) | Hit::Shade => {}
        }
        None
    }

    /// Picks an app and shows it now, whatever was shown before.
    pub fn show_app(&mut self, id: &str) {
        self.leave_storage();
        self.question = None;
        self.search.clear();
        self.to_now();
        self.pick(id.to_string());
        self.inspector = true;
    }

    pub fn show_event(&mut self, world: &World, at: i64) {
        self.leave_storage();
        // The graph stays where it is, unless this happened after that.
        self.present = if self.present == 0 { world.points.back().map_or(at, |p| p.at) } else { self.present.max(at) };
        // One that is further back than the graph shows: show more.
        let back = world.points.len() - world.index_at(at);
        if back > self.span {
            self.span = SPANS.iter().map(|(n, _)| *n).find(|n| *n >= back).unwrap_or(1800);
        }
        self.past = Some(at);
        self.event = Some(at);
    }

    fn show_storage(&mut self) -> Option<Command> {
        if self.storage {
            return None;
        }
        self.storage = true;
        self.to_now();
        self.search.clear();
        (self.scroll, self.scroll_to) = (0.0, 0.0);
        Some(Command::LookAtDisk)
    }

    fn leave_storage(&mut self) {
        if std::mem::take(&mut self.storage) {
            self.search.clear();
            (self.scroll, self.scroll_to) = (0.0, 0.0);
            // The graph comes up again, as when the window opens.
            (self.rose, self.present, self.lag) = (None, 0, 0);
        }
    }

    /// The picked app, if it may be closed.
    fn closable<'a>(&self, world: &'a World) -> Option<&'a Group> {
        let id = self.picked.as_deref().filter(|_| !self.storage && self.past.is_none() && self.event.is_none())?;
        // Not one that a search has put out of sight.
        world.groups.iter().find(|g| g.id == id).filter(|g| g.safe != Safe::Never && self.shown.iter().any(|l| l.id == g.id))
    }

    fn quit(&mut self, world: &World) -> Option<Command> {
        let g = self.closable(world)?;
        if g.windows.is_empty() {
            // There is no window to ask, so it would end at once: that needs a question.
            self.question = Some(Question { id: g.id.clone(), title: format!("Quit \u{201C}{}\u{201D}?", g.name), text: format!("It has no window that could ask you to save, so it ends at once. {}", g.why), yes: "Quit", keys: g.members.iter().map(|m| m.key).collect(), clean: Vec::new() });
            return None;
        }
        Some(Command::Ask(g.id.clone()))
    }

    fn ask_force(&mut self, world: &World) {
        if let Some(g) = self.closable(world) {
            self.question = Some(Question { id: g.id.clone(), title: format!("Force \u{201C}{}\u{201D} to quit?", g.name), text: "It ends at once. Anything you haven\u{2019}t saved in it is lost.".into(), yes: "Force Quit", keys: g.members.iter().map(|m| m.key).collect(), clean: Vec::new() });
        }
    }

    pub fn wheel(&mut self, lines: f32) {
        if self.question.is_none() && self.mouse.is_some_and(|(x, y)| self.list.has(x, y)) {
            self.scroll_to = (self.scroll_to - lines * 20.0).clamp(0.0, (self.list_height - self.list.h).max(0.0));
        }
    }

    pub fn typed(&mut self, text: &str) {
        if self.question.is_some() {
            return;
        }
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        // A space alone doesn't start a search.
        if text.is_empty() || (!self.searching && text.trim().is_empty()) {
            return;
        }
        if self.all_marked {
            self.search.clear();
        }
        self.all_marked = false;
        self.searching = true;
        self.search.extend(text.chars().take(60usize.saturating_sub(self.search.chars().count())));
        self.scroll_to = 0.0;
    }

    pub fn key(&mut self, world: &World, key: Key) -> Option<Command> {
        if self.question.is_some() {
            if matches!(key, Key::Escape | Key::Enter) {
                self.question = None;
            }
            return None;
        }
        if self.storage {
            match key {
                Key::Up | Key::Down | Key::First | Key::Last => {
                    self.searching = false;
                    let ids: Vec<String> = self.store.places.iter().map(|p| p.id.clone()).collect();
                    let Some(last) = ids.len().checked_sub(1) else { return None };
                    let at = self.store_picked.as_ref().and_then(|id| ids.iter().position(|i| i == id));
                    let to = match (key, at) {
                        (Key::First, _) | (Key::Down, None) => 0,
                        (Key::Down, Some(i)) => (i + 1).min(last),
                        (Key::Up, Some(i)) => i.saturating_sub(1),
                        _ => last,
                    };
                    self.store_picked = Some(ids[to].clone());
                    self.search.clear();
                    let open = |id: &String| self.store.places.iter().find(|p| p.id == *id && self.store_open.contains(id)).map_or(0, |p| p.rows());
                    let top = to as f32 * ROW + ids[..to].iter().map(open).sum::<usize>() as f32 * PART;
                    self.scroll_to = self.scroll_to.min(top).max(top + ROW + 36.0 - self.list.h);
                    return None;
                }
                Key::Escape if !self.searching && self.search.is_empty() => {
                    self.store_picked = None;
                    return None;
                }
                Key::Left | Key::Right if !self.searching => {
                    if let Some(id) = self.store_picked.clone() {
                        if key == Key::Right { self.store_open.insert(id); } else { self.store_open.remove(&id); }
                    }
                    return None;
                }
                Key::Delete if !self.searching => return None,
                _ => {}
            }
        }
        match key {
            Key::Storage => return self.show_storage(),
            Key::Escape => {
                if self.searching || !self.search.is_empty() {
                    self.search.clear();
                    self.searching = false;
                } else if self.past.is_some() {
                    self.to_now();
                } else {
                    self.picked = None;
                }
            }
            Key::Back if self.searching => {
                if self.all_marked {
                    self.search.clear();
                } else {
                    self.search.pop();
                }
                self.all_marked = false;
            }
            // Goes on with the search. It must never close anything.
            Key::Back => {
                if !self.search.is_empty() {
                    self.searching = true;
                    self.search.pop();
                }
            }
            Key::Delete if self.searching => {}
            Key::Delete => return self.quit(world),
            Key::Find => {
                self.searching = true;
                self.all_marked = !self.search.is_empty();
            }
            Key::All if self.searching => self.all_marked = !self.search.is_empty(),
            Key::All => {}
            Key::Enter => self.searching = false,
            Key::Up | Key::Down | Key::First | Key::Last => {
                self.searching = false;
                self.step(key);
            }
            Key::Left | Key::Right => {
                if self.past.is_some() && !self.searching {
                    let i = world.index_at(self.past.unwrap());
                    let to = if key == Key::Left { i.saturating_sub(1) } else { i + 1 };
                    match world.points.get(to) {
                        Some(p) => {
                            self.past = Some(p.at);
                            self.present = self.present.max(p.at);
                        }
                        None => self.to_now(),
                    }
                    self.event = None;
                } else if let Some(id) = self.picked.clone().filter(|_| !self.searching) {
                    if key == Key::Right {
                        self.open.insert(id);
                    } else {
                        self.open.remove(&id);
                    }
                }
            }
            Key::View(view) => {
                self.leave_storage();
                self.view = view;
                self.sort = view;
            }
            Key::Info => self.inspector = !self.inspector,
        }
        None
    }

    fn step(&mut self, key: Key) {
        let rows: Vec<usize> = (0..self.shown.len()).filter(|i| !self.shown[*i].part).collect();
        let Some(last) = rows.len().checked_sub(1) else { return };
        let at = self.picked.as_ref().and_then(|id| rows.iter().position(|i| self.shown[*i].id == *id));
        let to = match (key, at) {
            (Key::First, _) | (Key::Down, None) => 0,
            (Key::Last, _) | (Key::Up, None) => last,
            (Key::Down, Some(i)) => (i + 1).min(last),
            (_, Some(i)) => i.saturating_sub(1),
            _ => 0,
        };
        self.pick(self.shown[rows[to]].id.clone());
        self.reveal();
    }

    /// Scrolls to what is picked.
    fn reveal(&mut self) {
        let Some(at) = self.shown.iter().position(|l| !l.part && self.picked.as_deref() == Some(&l.id)) else { return };
        let top: f32 = 6.0 + self.shown[..at].iter().map(|l| if l.part { PART } else { ROW }).sum::<f32>();
        if top - 6.0 < self.scroll_to {
            self.scroll_to = top - 6.0;
        } else if top + ROW + 30.0 > self.scroll_to + self.list.h {
            // Not only just: the last lines fade out.
            self.scroll_to = top + ROW + 30.0 - self.list.h;
        }
    }

    /// How far the graph moves in a second, in units of the window: how often it must be drawn.
    pub fn speed(&self) -> f32 {
        self.graph.w / self.span.max(2) as f32
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    First,
    Last,
    Enter,
    Escape,
    Back,
    Delete,
    Find,
    All,
    Info,
    View(View),
    Storage,
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|c| c.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
}

/// Moves `value` some of the way to `to`, as much as fits the time that passed.
fn ease(value: &mut f32, to: f32, passed: f32, motion: bool, near: f32, moving: &mut bool) {
    if !motion || (*value - to).abs() <= near {
        *value = to;
    } else {
        *value += (to - *value) * (1.0 - (-passed * 14.0).exp());
        *moving = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    struct Try {
        ui: Ui,
        world: World,
        canvas: Canvas,
        picture: windows::Win32::Graphics::Imaging::IWICBitmap,
        kit: std::rc::Rc<Kit>,
        size: (f32, f32),
        clock: f64,
    }

    impl Try {
        fn new(w: f32, h: f32) -> Try {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            }
            Try::scaled(w, h, 1.0)
        }

        fn scaled(w: f32, h: f32, scale: f32) -> Try {
            let kit = Kit::new().unwrap();
            let (canvas, picture) = on_picture(&kit, (w * scale) as u32, (h * scale) as u32, 96.0 * scale).unwrap();
            let mut t = Try { ui: Ui { motion: false, settle: Duration::ZERO, ..Default::default() }, world: demo::world(), canvas, picture, kit, size: (w, h), clock: 0.0 };
            t.paint();
            t
        }

        fn paint(&mut self) -> bool {
            self.clock += 0.05;
            self.canvas.begin();
            let moving = self.ui.paint(&mut self.canvas, &self.world, self.size.0, self.size.1, self.clock, demo::NOW);
            self.canvas.end().unwrap();
            moving
        }

        /// The middle of what answers like this.
        fn find(&self, hit: &Hit) -> Option<(f32, f32)> {
            self.ui.hits.iter().rev().filter(|(_, h)| h == hit).map(|(r, _)| (r.x + r.w / 2.0, r.y + r.h / 2.0)).find(|(x, y)| self.ui.hit(*x, *y).as_ref() == Some(hit))
        }

        fn click(&mut self, hit: Hit) -> Option<Command> {
            let (x, y) = self.find(&hit).unwrap_or_else(|| panic!("{hit:?} can't be clicked"));
            self.ui.press(&self.world, x, y);
            let command = self.ui.release(&self.world, x, y);
            self.ui.left();
            self.paint();
            command
        }

        fn names(&self) -> Vec<&str> {
            self.ui.shown.iter().filter(|l| !l.part).map(|l| l.name.as_str()).collect()
        }
    }

    fn row(id: &str) -> Hit {
        Hit::Row(id.into())
    }

    #[test]
    fn biggest_first_small_ones_together_windows_near_the_end() {
        let t = Try::new(980.0, 720.0);
        assert_eq!(t.names(), ["Rust build", "Claude", "Chrome", "Offhand", "Windows Security", "OneDrive", "Macbar", "Windows and the rest", "2 small programs"]);
    }

    #[test]
    fn small_programs_open_and_close() {
        let mut t = Try::new(980.0, 1200.0);
        t.click(Hit::Arrow(SMALLS.into()));
        assert_eq!(t.names()[9..], ["Tailscale", "Sunshine"]);
        t.click(Hit::Arrow(SMALLS.into()));
        assert_eq!(t.names().len(), 9);
    }

    #[test]
    fn a_click_picks_and_the_triangle_shows_the_parts() {
        let mut t = Try::new(980.0, 900.0);
        t.click(row("chrome"));
        assert_eq!(t.ui.picked.as_deref(), Some("chrome"));
        assert!(t.ui.shown.iter().all(|l| !l.part));
        t.click(Hit::Arrow("chrome".into()));
        let parts: Vec<&str> = t.ui.shown.iter().filter(|l| l.part).map(|l| l.name.as_str()).collect();
        assert_eq!(parts, ["Page", "Graphics", "Extension", "Network"]);
    }

    #[test]
    fn the_order_holds_while_the_pointer_is_over_the_list() {
        let mut t = Try::new(980.0, 900.0);
        let before: Vec<String> = t.names().iter().map(|s| s.to_string()).collect();
        let (x, y) = t.find(&row("chrome")).unwrap();
        t.ui.moved(&t.world, x, y);
        t.world.groups.iter_mut().find(|g| g.id == "offhand").unwrap().steady_memory = 20e9;
        t.paint();
        assert_eq!(t.names(), before, "it moved under the pointer");
        t.ui.left();
        t.paint();
        assert_eq!(t.names()[0], "Offhand", "it didn't sort again afterwards");
    }

    #[test]
    fn about_the_same_size_is_no_reason_to_move() {
        let mut t = Try::new(980.0, 900.0);
        let names = |t: &Try| t.names().iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let before = names(&t);
        let set = |t: &mut Try, id: &str, gb: f32| t.world.groups.iter_mut().find(|g| g.id == id).unwrap().steady_memory = gb * 1e9;
        for k in 0..6 {
            // Chrome and Offhand take turns at being a little bigger.
            set(&mut t, "chrome", 2.0 + 0.05 * (k % 2) as f32);
            set(&mut t, "offhand", 2.05 - 0.05 * (k % 2) as f32);
            t.paint();
            assert_eq!(names(&t), before);
        }
        set(&mut t, "offhand", 9.0);
        t.paint();
        assert_eq!(t.names()[0], "Offhand", "a real change does move it");
        set(&mut t, "offhand", 0.2);
        t.paint();
        let at = |name: &str| t.names().iter().position(|n| *n == name).unwrap();
        assert!(at("Offhand") > at("Windows Security") && at("Offhand") < at("OneDrive"));
        // Near the limit of what counts as small it doesn't come and go.
        for mb in [31.0, 28.0, 31.0, 26.0] {
            set(&mut t, "onedrive", mb * 1.048576 / 1000.0);
            t.paint();
            assert!(t.names().contains(&"OneDrive"), "{mb} MB");
        }
        set(&mut t, "onedrive", 0.015);
        t.paint();
        assert!(!t.names().contains(&"OneDrive"));
    }

    #[test]
    fn closing_asks_first_when_nothing_else_can() {
        let mut t = Try::new(980.0, 720.0);
        // Chrome has a window, so Chrome itself can ask.
        t.click(row("chrome"));
        assert_eq!(t.click(Hit::Quit), Some(Command::Ask("chrome".into())));
        // A build has none.
        t.click(row("work:29664"));
        assert_eq!(t.click(Hit::Quit), None);
        assert!(t.ui.question.is_some());
        assert!(t.find(&row("chrome")).is_none(), "nothing behind a question can be clicked");
        assert_eq!(t.click(Hit::No), None);
        assert!(t.ui.question.is_none());
        t.click(Hit::Force);
        // More has started since: that wasn't asked about.
        t.world.groups.iter_mut().find(|g| g.id == "work:29664").unwrap().members.push(crate::model::Member { key: (4242, 1), exe: "new.exe".into(), label: "New".into(), cpu: 0.0, memory: 1 });
        let Some(Command::End(id, keys)) = t.click(Hit::Yes) else { panic!("nothing happened") };
        assert_eq!((id.as_str(), keys.len()), ("work:29664", 4));
        assert!(!keys.contains(&(4242, 1)));
        assert!(t.ui.question.is_none());
    }

    #[test]
    fn backspace_never_closes_anything() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.typed("chr");
        t.paint();
        t.ui.key(&t.world, Key::Down);
        t.paint();
        assert_eq!(t.ui.picked.as_deref(), Some("chrome"));
        assert_eq!(t.ui.key(&t.world, Key::Back), None);
        assert_eq!((t.ui.search.as_str(), t.ui.searching), ("ch", true), "it goes on with the search");
        t.ui.key(&t.world, Key::Escape);
        assert_eq!(t.ui.key(&t.world, Key::Back), None);
        assert!(t.ui.question.is_none());
    }

    #[test]
    fn what_is_out_of_sight_cannot_be_closed() {
        let mut t = Try::new(980.0, 720.0);
        t.click(row("chrome"));
        t.ui.typed("sunsh");
        t.ui.key(&t.world, Key::Enter);
        t.paint();
        assert_eq!(t.names(), ["Sunshine"]);
        assert_eq!(t.ui.key(&t.world, Key::Delete), None);
        assert!(t.ui.question.is_none() && t.find(&Hit::Quit).is_none() && t.find(&Hit::Force).is_none() && t.find(&Hit::Stop).is_none());
    }

    #[test]
    fn hiding_and_losing_the_mouse_end_what_was_begun() {
        let mut t = Try::new(980.0, 720.0);
        t.click(row("chrome"));
        t.click(Hit::Force);
        t.ui.hide();
        assert!(t.ui.question.is_none());
        t.paint();
        let g = t.ui.graph;
        t.ui.press(&t.world, g.x + 50.0, g.y + 5.0);
        let at = t.ui.past;
        t.ui.cancel();
        t.ui.moved(&t.world, g.right() - 50.0, g.y + 5.0);
        assert_eq!(t.ui.past, at, "the graph follows a button that is up");
    }

    #[test]
    fn a_question_blocks_the_rest_at_once() {
        let mut t = Try::new(980.0, 720.0);
        t.click(row("chrome"));
        let (claude, quit, close) = (t.find(&row("claude")).unwrap(), t.find(&Hit::Force).unwrap(), t.find(&Hit::Light(0)).unwrap());
        // Fast clicks, before anything is drawn again.
        t.ui.press(&t.world, quit.0, quit.1);
        t.ui.release(&t.world, quit.0, quit.1);
        assert_eq!(t.ui.question.as_ref().unwrap().id, "chrome");
        for (x, y) in [claude, quit, close] {
            t.ui.press(&t.world, x, y);
            assert_eq!(t.ui.release(&t.world, x, y), None);
        }
        assert_eq!(t.ui.picked.as_deref(), Some("chrome"));
        assert_eq!(t.ui.question.as_ref().unwrap().id, "chrome");
        // It goes away with what it was about.
        t.world.groups.retain(|g| g.id != "chrome");
        t.paint();
        assert!(t.ui.question.is_none());
    }

    #[test]
    fn return_and_escape_never_force() {
        let mut t = Try::new(980.0, 720.0);
        for key in [Key::Enter, Key::Escape] {
            t.click(row("chrome"));
            t.click(Hit::Force);
            assert_eq!(t.ui.key(&t.world, key), None);
            assert!(t.ui.question.is_none());
            t.paint();
        }
    }

    #[test]
    fn windows_and_its_guards_cannot_be_closed() {
        let mut t = Try::new(980.0, 900.0);
        for id in ["windows", "security"] {
            t.click(row(id));
            assert!(t.find(&Hit::Quit).is_none() && t.find(&Hit::Force).is_none() && t.find(&Hit::Stop).is_none(), "{id}");
            assert_eq!(t.ui.key(&t.world, Key::Delete), None);
            assert!(t.ui.question.is_none(), "{id}");
        }
    }

    #[test]
    fn nothing_can_be_closed_in_the_past() {
        let mut t = Try::new(980.0, 720.0);
        t.click(row("chrome"));
        t.click(Hit::Graph);
        assert!(t.ui.past.is_some());
        assert!(t.find(&Hit::Quit).is_none() && t.find(&Hit::Stop).is_none());
        assert_eq!(t.ui.key(&t.world, Key::Delete), None);
        t.click(Hit::Now);
        assert!(t.find(&Hit::Quit).is_some());
    }

    #[test]
    fn an_event_shows_its_moment() {
        let mut t = Try::new(980.0, 720.0);
        let low = t.world.events.iter().find(|e| e.kind == What::Low).unwrap().at;
        t.click(Hit::Event(low));
        assert_eq!(t.ui.past, Some(low));
        assert_eq!(t.ui.span, 1800, "it was longer ago than the graph showed");
        assert_eq!(t.names()[0], "Rust build");
        assert!(t.ui.shown[0].memory > 15e9, "the numbers of that moment");
        assert!(t.names().contains(&"ChatGPT"), "it was open then");
        t.click(Hit::Event(low));
        assert_eq!(t.ui.past, None);
        assert!(!t.names().contains(&"ChatGPT"));
    }

    #[test]
    fn dragging_looks_back_and_the_arrows_go_on() {
        let mut t = Try::new(980.0, 720.0);
        let g = t.ui.graph;
        t.ui.press(&t.world, g.right() - 1.0, g.y + 5.0);
        t.ui.moved(&t.world, g.x + g.w / 2.0, g.y - 200.0);
        t.ui.release(&t.world, g.x + g.w / 2.0, g.y - 200.0);
        let at = t.ui.past.unwrap();
        assert!(((demo::NOW - at) / SECOND - 60).abs() <= 1, "half of two minutes, not {} s", (demo::NOW - at) / SECOND);
        t.ui.key(&t.world, Key::Left);
        assert_eq!(t.ui.past, Some(at - SECOND));
        t.ui.moved(&t.world, 0.0, 0.0);
        assert_eq!(t.ui.past, Some(at - SECOND), "the button is up: the pointer alone changes nothing");
        // Far outside of the graph is its edge.
        t.ui.press(&t.world, g.x + 5.0, g.y + 5.0);
        t.ui.moved(&t.world, -500.0, g.y);
        assert!(t.ui.past.unwrap() >= demo::NOW - 121 * SECOND);
    }

    #[test]
    fn search_finds_by_name_part_and_starter() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.typed("  ");
        assert!(!t.ui.searching, "a space alone is no search");
        for (text, first) in [("chro", "Chrome"), ("rustc", "Rust build"), ("sunsh", "Sunshine"), ("alt + cop", "Offhand")] {
            t.ui.key(&t.world, Key::Escape);
            t.ui.typed(text);
            t.paint();
            assert_eq!(t.names().first(), Some(&first), "{text}");
        }
        t.ui.typed("zzz");
        t.paint();
        assert!(t.names().is_empty());
        t.click(Hit::ClearSearch);
        assert_eq!(t.names().len(), 9);
    }

    #[test]
    fn the_search_field_edits() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.typed("abc\u{8}\r");
        assert_eq!(t.ui.search, "abc", "control letters are no text");
        t.ui.key(&t.world, Key::Back);
        assert_eq!(t.ui.search, "ab");
        t.ui.key(&t.world, Key::All);
        t.ui.typed("x");
        assert_eq!(t.ui.search, "x");
        t.ui.typed(&"y".repeat(500));
        assert_eq!(t.ui.search.len(), 60);
        t.ui.key(&t.world, Key::Escape);
        assert!(t.ui.search.is_empty() && !t.ui.searching);
        // With the list in charge, the same key means closing.
        t.click(row("chrome"));
        assert_eq!(t.ui.key(&t.world, Key::Delete), Some(Command::Ask("chrome".into())));
    }

    #[test]
    fn arrows_walk_the_list_and_keep_it_in_sight() {
        let mut t = Try::new(980.0, 520.0);
        for _ in 0..20 {
            t.ui.key(&t.world, Key::Down);
            t.paint();
            let id = t.ui.picked.clone().unwrap();
            let (r, _) = t.ui.hits.iter().find(|(_, h)| *h == Hit::Row(id.clone())).unwrap_or_else(|| panic!("{id} is out of sight"));
            assert!(r.h >= ROW - 1.0, "{id} is cut off");
        }
        assert_eq!(t.ui.picked.as_deref(), Some(SMALLS));
        t.ui.key(&t.world, Key::First);
        assert_eq!(t.ui.picked.as_deref(), Some("work:29664"));
        t.ui.key(&t.world, Key::Right);
        t.paint();
        assert!(t.ui.shown.iter().any(|l| l.part));
        t.ui.key(&t.world, Key::Left);
        t.paint();
        assert!(t.ui.shown.iter().all(|l| !l.part));
    }

    #[test]
    fn letting_go_elsewhere_does_nothing() {
        let mut t = Try::new(980.0, 720.0);
        let (x, y) = t.find(&Hit::Light(0)).unwrap();
        t.ui.press(&t.world, x, y);
        assert_eq!(t.ui.release(&t.world, 400.0, 400.0), None);
        assert_eq!(t.click(Hit::Light(0)), Some(Command::CloseWindow));
        assert_eq!(t.click(Hit::Light(1)), Some(Command::Minimize));
        assert_eq!(t.click(Hit::Light(2)), Some(Command::Zoom));
    }

    #[test]
    fn the_switch_is_off_until_clicked() {
        let mut t = Try::new(980.0, 720.0);
        assert!(!t.ui.keep);
        assert_eq!(t.click(Hit::Keep), Some(Command::Keep(true)));
        assert_eq!(t.click(Hit::Keep), Some(Command::Keep(false)));
    }

    #[test]
    fn choices_are_shown_and_can_be_taken_back() {
        for (w, h) in [(980.0, 720.0), (760.0, 440.0)] {
            let mut t = Try::new(w, h);
            t.ui.choices = (0..30).map(|i| (format!("busy:{i}"), format!("Something with a very long name {i}, when busy"), i % 2 == 0)).collect();
            t.paint();
            assert!(t.find(&Hit::Forget("busy:0".into())).is_none(), "nothing is watched, so nothing applies");
            t.click(Hit::Keep);
            let shown = |t: &Try| t.ui.hits.iter().filter(|(_, h)| matches!(h, Hit::Forget(_))).count();
            if h > 700.0 {
                assert!(shown(&t) > 3 && shown(&t) < 30);
                assert_eq!(t.click(Hit::Forget("busy:0".into())), Some(Command::Forget("busy:0".into())));
            }
            // None of them lies on something else.
            for (r, hit) in t.ui.hits.iter().filter(|(_, h)| matches!(h, Hit::Forget(_))) {
                assert_eq!(t.ui.hit(r.x + 10.0, r.y + 10.0).as_ref(), Some(hit));
            }
        }
    }

    #[test]
    fn a_message_can_show_an_app() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.show_event(&t.world, demo::NOW - 60 * SECOND);
        t.ui.show_app("work:29664");
        t.paint();
        assert_eq!((t.ui.picked.as_deref(), t.ui.past, t.ui.event), (Some("work:29664"), None, None));
    }

    #[test]
    fn the_bar_adds_up() {
        let mut t = Try::new(980.0, 720.0);
        for view in [View::Memory, View::Processor] {
            t.click(Hit::View(view));
            let (shares, whole) = t.ui.shares(&t.world);
            let sum: f32 = shares.iter().map(|s| s.value).sum();
            let used = if view == View::Memory { (t.world.total - t.world.free) as f32 } else { t.world.cpu };
            assert!((sum - used).abs() < whole * 0.005, "{view:?}: {sum} of {used}");
        }
    }

    #[test]
    fn colours_stay_with_their_app_and_differ() {
        let mut t = Try::new(980.0, 720.0);
        let before: Vec<(String, usize)> = t.ui.colours.iter().map(|(k, v)| (k.clone(), *v)).collect();
        let different: HashSet<usize> = before.iter().map(|(_, c)| *c).collect();
        assert_eq!(different.len(), 5);
        t.click(Hit::Span(1800));
        t.click(Hit::Span(120));
        for (id, colour) in before.iter().filter(|(id, _)| t.ui.colours.contains_key(id) && *id != "security") {
            assert_eq!(t.ui.colours[id], *colour, "{id}");
        }
    }

    #[test]
    fn everything_fits_at_every_size() {
        for (w, h) in [(600.0, 440.0), (640.0, 480.0), (759.0, 600.0), (760.0, 600.0), (980.0, 680.0), (1600.0, 1000.0), (2560.0, 1400.0)] {
            let mut t = Try::new(w, h);
            t.click(row("claude"));
            for (r, hit) in &t.ui.hits {
                assert!(r.x >= -0.5 && r.right() <= w + 0.5 && r.y >= -0.5 && r.bottom() <= h + 0.5, "{hit:?} is outside at {w} x {h}: {r:?}");
            }
            // Nothing in the bar at the top lies over something else.
            let bar: Vec<&(Rect, Hit)> = t.ui.hits.iter().filter(|(r, h)| r.y < BAR && *h != Hit::ClearSearch).collect();
            for (i, (a, ha)) in bar.iter().enumerate() {
                for (b, hb) in &bar[i + 1..] {
                    assert!(a.right() <= b.x + 0.1 || b.right() <= a.x + 0.1, "{ha:?} over {hb:?} at {w}");
                }
            }
            assert!(t.ui.list.h > 60.0, "no room for the list at {w} x {h}");
            assert!(t.find(&Hit::View(View::Processor)).is_some());
        }
    }

    #[test]
    fn text_can_be_read_in_light_and_dark() {
        fn light(c: f32) -> f32 {
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let over = |ink: Ink, back: Ink| Ink(back.0 + (ink.0 - back.0) * ink.3, back.1 + (ink.1 - back.1) * ink.3, back.2 + (ink.2 - back.2) * ink.3, 1.0);
        let shine = |i: Ink| 0.2126 * light(i.0) + 0.7152 * light(i.1) + 0.0722 * light(i.2);
        let contrast = |ink: Ink, back: Ink| {
            let (a, b) = (shine(over(ink, back)), shine(back));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for (name, t) in [("light", &LIGHT), ("dark", &DARK)] {
            for back in [t.window, t.card, t.sheet, over(t.field, t.card), over(t.button, t.card), over(t.hover, t.card)] {
                for (what, ink) in [("ink", t.ink), ("dim", t.dim), ("warn", t.warn), ("good", t.good), ("red", t.red)] {
                    let c = contrast(ink, back);
                    assert!(c >= 4.5, "{name}: {what} has {c:.2} to 1 on {back:?}");
                }
            }
            assert!(contrast(Ink(1.0, 1.0, 1.0, 0.82), t.picked) >= 4.0 && contrast(Ink(1.0, 1.0, 1.0, 1.0), t.accent) >= 4.5, "{name}");
        }
    }

    #[test]
    fn the_glide_draws_what_a_full_picture_shows() {
        Try::new(300.0, 300.0);
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let (w, h) = ((980.0 * scale) as u32, (720.0 * scale) as u32);
            let mut t = Try::scaled(980.0, 720.0, scale);
            let whole = pixels(&t.picture, w, h);
            for _ in 0..5 {
                t.canvas.begin();
                t.ui.paint_graph(&mut t.canvas, &t.world, demo::NOW);
                t.canvas.end().unwrap();
            }
            let after = pixels(&t.picture, w, h);
            let different = whole.chunks(4).zip(after.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 1)).count();
            assert_eq!(different, 0, "pixels changed at {scale} though no time passed");
        }
    }

    /// Between two whole pictures the window draws the graph alone. That must never show over a
    /// question, which stands in front of it.
    #[test]
    fn the_graph_is_not_drawn_over_a_question() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.motion = true;
        t.click(row("offhand"));
        t.ui.ask_force(&t.world);
        assert!(t.ui.question.is_some());
        while t.paint() {}
        let asked = pixels(&t.picture, 980, 720);
        if t.ui.glides() {
            t.canvas.begin();
            t.ui.paint_graph(&mut t.canvas, &t.world, demo::NOW + SECOND / 2);
            t.canvas.end().unwrap();
        }
        let after = pixels(&t.picture, 980, 720);
        let different = asked.chunks(4).zip(after.chunks(4)).filter(|(a, b)| a != b).count();
        assert_eq!(different, 0, "the graph shows over the question");
    }

    /// The graph glides as a picture. That must look like the shapes themselves.
    #[test]
    fn the_picture_of_the_graph_looks_like_the_graph() {
        Try::new(300.0, 300.0);
        for (scale, span, dark) in [(1.0, 120, false), (1.25, 120, true), (1.5, 600, false), (2.0, 1800, true)] {
            let (w, h) = ((980.0 * scale) as u32, (720.0 * scale) as u32);
            let mut t = Try::scaled(980.0, 720.0, scale);
            (t.ui.motion, t.ui.dark, t.ui.span) = (true, dark, span);
            while t.paint() {}
            let draw = |t: &mut Try, picture: bool, part: i64| {
                if !picture {
                    // Something that is on its way is drawn from its shapes.
                    t.ui.lit.insert("nobody".into(), 0.5);
                }
                t.canvas.begin();
                t.ui.paint_graph(&mut t.canvas, &t.world, demo::NOW + part);
                t.canvas.end().unwrap();
                assert!(t.ui.drawing.is_some());
                t.ui.lit.remove("nobody");
                pixels(&t.picture, w, h)
            };
            for part in [0, SECOND / 3, SECOND - 1] {
                let (a, b) = (draw(&mut t, true, part), draw(&mut t, false, part));
                let far = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y) as u64).sum::<u64>() as f64 / (t.ui.graph.w * t.ui.graph.h * scale * scale * 3.0) as f64;
                assert!(far < 2.0, "{far:.2} of 255 away on average at {scale}, {span}, {part}");
            }
        }
    }

    /// While a question is open the graph waits. Then it catches up, and never jumps back.
    #[test]
    fn the_graph_waits_behind_a_question_and_catches_up() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.motion = true;
        t.click(row("offhand"));
        while t.paint() {}
        let mut now = demo::NOW;
        let paint = |t: &mut Try, now: i64| {
            t.clock += 0.016;
            t.canvas.begin();
            t.ui.paint(&mut t.canvas, &t.world, 980.0, 720.0, t.clock, now);
            t.canvas.end().unwrap();
            t.ui.present
        };
        let still = paint(&mut t, now);
        t.ui.ask_force(&t.world);
        for _ in 0..60 {
            now += SECOND / 12;
            assert_eq!(paint(&mut t, now), still, "it moved behind the question");
        }
        t.ui.key(&t.world, Key::Escape);
        let (mut last, mut pictures) = (still, 0);
        while t.ui.present != now {
            now += SECOND / 60;
            let present = paint(&mut t, now);
            assert!(present >= last && present <= now);
            (last, pictures) = (present, pictures + 1);
            assert!(pictures < 120, "it never catches up");
        }
        assert!(pictures > 5, "it jumped");
        assert!(t.ui.glides() && t.ui.asked.is_none());
    }

    /// Turned around halfway, nothing jumps: not the mark, not the question.
    #[test]
    fn what_moves_never_jumps() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.motion = true;
        while t.paint() {}
        let mut last: HashMap<String, f32> = HashMap::new();
        for i in 0..240 {
            match i % 24 {
                0 => drop(t.ui.key(&t.world, if i % 48 == 0 { Key::Down } else { Key::Up })),
                3 => drop(t.ui.key(&t.world, Key::Info)),
                5 => drop(t.ui.ask_force(&t.world)),
                9 => drop(t.ui.key(&t.world, Key::Escape)),
                _ => {}
            }
            t.clock -= 0.034;
            t.paint();
            for key in ["side", "sheet"] {
                let at = t.ui.springs.get(key).map_or(0.0, |s| s.at());
                let was = last.insert(key.into(), at).unwrap_or(at);
                assert!((at - was).abs() < 0.35, "{key} jumped from {was} to {at}");
                assert!((-0.2..1.2).contains(&at), "{key} is at {at}");
            }
        }
    }

    /// A second click right after the first was meant for the list, not for the question that came
    /// up between them.
    #[test]
    fn a_question_cannot_be_answered_with_yes_at_once() {
        let mut t = Try::new(980.0, 720.0);
        (t.ui.motion, t.ui.settle) = (true, Duration::from_millis(80));
        t.click(row("offhand"));
        t.ui.ask_force(&t.world);
        t.paint();
        let (r, _) = *t.ui.hits.iter().find(|(_, h)| *h == Hit::Yes).unwrap();
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        t.ui.press(&t.world, x, y);
        assert_eq!(t.ui.release(&t.world, x, y), None);
        assert!(t.ui.question.is_some(), "it still asks");
        // Pressed too early and let go later doesn't count either.
        t.ui.press(&t.world, x, y);
        std::thread::sleep(Duration::from_millis(90));
        assert_eq!(t.ui.release(&t.world, x, y), None);
        t.ui.press(&t.world, x, y);
        assert!(matches!(t.ui.release(&t.world, x, y), Some(Command::End(id, _)) if id == "offhand"));
        // The second click of a double click doesn't go through what is still fading out.
        t.paint();
        t.ui.press(&t.world, 300.0, 440.0);
        assert_eq!(t.ui.pressed, Some(Hit::Shade));
        t.ui.cancel();
        while t.paint() {}
        t.ui.press(&t.world, 300.0, 440.0);
        assert!(matches!(t.ui.pressed, Some(Hit::Row(_))));
    }

    /// The first seconds after the start: one point, then two, then three.
    #[test]
    fn a_short_past_is_drawn_too() {
        for kept in [0, 1, 2, 3, 40] {
            for (view, span) in [(View::Memory, 120), (View::Processor, 600), (View::Memory, 1800)] {
                let mut t = Try::new(980.0, 720.0);
                let gone = t.world.points.len() - kept;
                t.world.points.drain(..gone);
                t.world.tracks.values_mut().for_each(|t| {
                    t.memory.drain(..gone);
                    t.cpu.drain(..gone);
                });
                t.ui = Ui { view, span, settle: Duration::ZERO, ..Default::default() };
                for picked in [None, Some("claude"), Some("windows"), Some("chatgpt")] {
                    t.ui.picked = picked.map(String::from);
                    t.paint();
                    t.ui.moved(&t.world, 300.0, t.ui.graph.y + 40.0);
                    t.paint();
                    t.ui.press(&t.world, 300.0, t.ui.graph.y + 40.0);
                    t.ui.release(&t.world, 300.0, t.ui.graph.y + 40.0);
                    t.paint();
                    t.ui.to_now();
                    while t.paint() {}
                }
            }
        }
    }

    #[test]
    fn a_clock_that_was_set_back_does_not_empty_the_graph() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.motion = true;
        while t.paint() {}
        let back = demo::NOW - 3600 * SECOND;
        let last = *t.world.points.back().unwrap();
        t.world.points.push_back(crate::model::Point { at: back, ..last });
        for t in t.world.tracks.values_mut() {
            t.memory.push_back(1.0);
            t.cpu.push_back(1.0);
        }
        t.canvas.begin();
        t.ui.paint(&mut t.canvas, &t.world, 980.0, 720.0, t.clock + 0.05, back);
        t.canvas.end().unwrap();
        assert_eq!(t.ui.edge(&t.world).0, t.world.points.len() - 1);
    }

    #[test]
    fn a_moment_that_is_no_longer_kept_is_let_go() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.past = Some(t.world.points[3].at);
        t.paint();
        assert!(t.ui.past.is_some());
        t.world.points.drain(..10);
        t.world.tracks.values_mut().for_each(|t| {
            t.memory.drain(..10);
            t.cpu.drain(..10);
        });
        t.paint();
        assert_eq!(t.ui.past, None);
    }

    /// The marked moment is always in sight, also the newest one, which waits outside otherwise.
    #[test]
    fn the_marked_moment_is_in_the_graph() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.motion = true;
        while t.paint() {}
        let g = t.ui.graph;
        t.ui.press(&t.world, g.right() - 2.0, g.y + 30.0);
        t.ui.release(&t.world, g.right() - 2.0, g.y + 30.0);
        for _ in 0..4 {
            t.paint();
            let Some(past) = t.ui.past else { break };
            let ((end, late), i) = (t.ui.edge(&t.world), t.world.index_at(past));
            let x = g.right() - (end as f32 - i as f32 - late) * g.w / (t.ui.span - 1) as f32;
            assert!(x <= g.right() + 0.1 && x >= g.x, "it is at {x}, the graph ends at {}", g.right());
            t.ui.key(&t.world, Key::Right);
        }
    }

    /// The numbers of every second must not keep the whole window moving.
    #[test]
    fn small_changes_need_one_picture() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.motion = true;
        while t.paint() {}
        t.world.cpu += 3.0;
        assert!(!t.paint(), "a small change is shown at once");
        t.world.cpu += 30.0;
        assert!(t.paint(), "a large one is shown as a movement");
    }

    /// Cleaning always asks first, and only for what may be cleaned.
    #[test]
    fn the_disk_is_cleaned_only_after_a_yes() {
        let mut t = Try::new(1000.0, 900.0);
        assert_eq!(t.click(Hit::Storage), Some(Command::LookAtDisk));
        t.ui.store = crate::storage::demo();
        t.paint();
        assert_eq!(t.click(Hit::CleanAll), None);
        let q = t.ui.question.clone().unwrap();
        assert_eq!(q.clean, ["build:a", "build:b", "temp", "npm", "web:chrome"]);
        t.click(Hit::No);
        assert_eq!(t.ui.question, None);
        t.click(Hit::Clean("bin".into()));
        assert_eq!(t.click(Hit::Yes), Some(Command::Clean(vec!["bin".into()])));
        // What is yours has no button that deletes it, and asking for it does nothing.
        for id in ["backups", "files", "apps", "rest"] {
            assert!(!t.ui.hits.iter().any(|(_, h)| *h == Hit::Clean(id.into())));
            t.ui.ask_clean(Some(id));
            assert_eq!(t.ui.question, None);
        }
        assert_eq!(t.click(Hit::Show("backups".into())), Some(Command::Show("backups".into())));
        // The triangle shows what is in it, and that can be shown in Explorer.
        t.click(Hit::Unfold("build:a".into()));
        let first = t.ui.store.places[0].parts[0].path.clone();
        t.ui.moved(&t.world, 0.0, 0.0);
        assert_eq!(t.click(Hit::Open(first.clone())), Some(Command::Open(first)));
        // An app that was picked before can't be quit from here.
        t.ui.picked = Some("offhand".into());
        assert_eq!(t.ui.key(&t.world, Key::Delete), None);
        assert_eq!(t.ui.question, None);
        t.click(Hit::View(View::Memory));
        assert!(!t.ui.storage && t.find(&Hit::Graph).is_some());
    }

    #[test]
    fn the_disk_fits_at_every_size() {
        for (w, h) in [(600.0, 440.0), (760.0, 600.0), (1000.0, 720.0), (1600.0, 1000.0)] {
            for full in [false, true] {
                let mut t = Try::new(w, h);
                t.click(Hit::Storage);
                if full {
                    t.ui.store = crate::storage::demo();
                    t.paint();
                    t.ui.key(&t.world, Key::First);
                    t.ui.key(&t.world, Key::Right);
                    t.paint();
                    t.ui.key(&t.world, Key::Last);
                    t.paint();
                    let (at, last) = (t.ui.scroll_to, t.ui.store.places.len() as f32 * ROW + 4.0 * PART);
                    t.ui.wheel(0.0);
                    t.paint();
                    assert!(last <= at + t.ui.list.h, "the picked one is out of sight at {w}");
                }
                for (r, hit) in &t.ui.hits {
                    assert!(r.x >= -0.5 && r.right() <= w + 0.5 && r.y >= -0.5 && r.bottom() <= h + 0.5, "{hit:?} is outside at {w} x {h}: {r:?}");
                }
                t.ui.motion = true;
                assert!(!t.ui.glides());
                for _ in 0..60 { t.paint(); }
                assert!(!t.paint(), "it never comes to rest");
            }
        }
    }

    /// An app can be picked by its part of the bar, and by its name below it.
    #[test]
    fn the_bar_picks_too() {
        let mut t = Try::new(980.0, 720.0);
        t.click(Hit::Part("claude".into()));
        assert_eq!(t.ui.picked.as_deref(), Some("claude"));
        t.click(Hit::Part("claude".into()));
        assert_eq!(t.ui.picked, None);
        t.click(Hit::Part("windows".into()));
        assert_eq!(t.ui.picked.as_deref(), Some("windows"));
        let top = t.ui.places["windows"];
        assert!(top + ROW <= t.ui.scroll_to + t.ui.list.h + 0.1, "it is out of sight");
        // While something that happened is shown, the picked app comes back with one click.
        t.ui.event = Some(t.world.events[0].at);
        t.paint();
        t.click(Hit::Part("windows".into()));
        assert_eq!((t.ui.picked.as_deref(), t.ui.event), (Some("windows"), None));
        // What stands for many apps is none.
        t.ui.picked = None;
        t.click(Hit::Part(REST.into()));
        assert_eq!(t.ui.picked, None);
    }

    /// Everything that is kept between pictures must give the same picture as starting afresh.
    #[test]
    fn what_is_kept_is_never_out_of_date() {
        let mut t = Try::new(980.0, 720.0);
        let events: Vec<i64> = t.world.events.iter().map(|e| e.at).collect();
        let check = |t: &mut Try, what: &str| {
            t.ui.left();
            t.paint();
            let kept = pixels(&t.picture, 980, 720);
            t.ui.shapes = None;
            t.canvas.layouts_forget();
            t.paint();
            let fresh = pixels(&t.picture, 980, 720);
            let different = kept.chunks(4).zip(fresh.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 1)).count();
            assert_eq!(different, 0, "after {what}");
        };
        check(&mut t, "the start");
        for at in events {
            t.click(Hit::Event(at));
            check(&mut t, "an event");
        }
        t.click(Hit::Now);
        check(&mut t, "coming back");
        for hit in [Hit::View(View::Processor), Hit::Span(600), Hit::Span(120), Hit::View(View::Memory), Hit::Info, Hit::Info] {
            t.click(hit.clone());
            check(&mut t, &format!("{hit:?}"));
        }
        t.ui.dark = true;
        check(&mut t, "dark");
    }

    #[test]
    fn it_comes_to_rest() {
        let mut t = Try::new(980.0, 720.0);
        t.ui.motion = true;
        t.ui.key(&t.world, Key::View(View::Processor));
        let mut frames = 0;
        while t.paint() {
            frames += 1;
            assert!(frames < 120, "it never stops moving");
        }
        assert!(frames > 2, "nothing moved softly");
        let _ = &t.kit;
    }

    #[test]
    fn an_empty_world_is_drawn_too() {
        let mut t = Try::new(980.0, 720.0);
        t.world = World::default();
        t.ui = Ui::default();
        t.paint();
        t.ui.key(&t.world, Key::Down);
        t.ui.key(&t.world, Key::Left);
        t.ui.press(&t.world, 100.0, 200.0);
        t.ui.moved(&t.world, 50.0, 200.0);
        t.paint();
        assert_eq!(t.ui.mood(&t.world).0, "Looking\u{2026}");
    }
}
