//! What the window shows and how it answers to the mouse and the keyboard. It knows nothing of
//! the window itself: it draws on a canvas and gives back what should be done.
//!
//! The look follows Apple's Human Interface Guidelines, as Macbar does: 13-point text, colour
//! only where it means something and never as the only sign, what matters most at the top, more
//! detail only when asked for (triangles, the inspector at the side), and a question before
//! anything that can't be undone.

use std::collections::{HashMap, HashSet};

use windows::Win32::Graphics::Direct2D::ID2D1PathGeometry;

use crate::gfx::*;
use crate::kinds::Safe;
use crate::model::{Event, Group, What, World};
use crate::words;

const SECOND: i64 = 10_000_000;
pub const BAR: f32 = 52.0;
const SIDE: f32 = 272.0;
const PAD: f32 = 20.0;
const ROW: f32 = 40.0;
const PART: f32 = 24.0;
const HEADS: f32 = 26.0;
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
    Span(usize),
    Search,
    ClearSearch,
    Info,
    Stop,
    Graph,
    Row(String),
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
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub id: String,
    pub title: String,
    pub text: String,
    pub yes: &'static str,
    pub keys: Vec<crate::sample::Key>,
}

struct Theme {
    window: Ink,
    side: Ink,
    ink: Ink,
    dim: Ink,
    line: Ink,
    field: Ink,
    button: Ink,
    hover: Ink,
    track: Ink,
    accent: Ink,
    picked: Ink,
    picked_behind: Ink,
    good: Ink,
    warn: Ink,
    red: Ink,
    rest: Ink,
    colours: [Ink; 9],
}

// macOS's system colours. The two inks are its label colours, the second one a little darker
// than Apple's so that small text keeps a contrast of 4.5 to 1.
const LIGHT: Theme = Theme {
    window: Ink::hex(0xFFFFFF),
    side: Ink::hex(0xF5F5F7),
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
    rest: Ink::hex(0xBCBCC2),
    colours: [Ink::hex(0x007AFF), Ink::hex(0xFF9500), Ink::hex(0xAF52DE), Ink::hex(0x30B0C7), Ink::hex(0xFF2D55), Ink::hex(0x34C759), Ink::hex(0x5856D6), Ink::hex(0xA2845E), Ink::hex(0xFFCC00)],
};

const DARK: Theme = Theme {
    window: Ink::hex(0x1E1E20),
    side: Ink::hex(0x28282B),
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
    red: Ink::hex(0xFF7F78),
    rest: Ink::hex(0x5C5C62),
    colours: [Ink::hex(0x0A84FF), Ink::hex(0xFF9F0A), Ink::hex(0xBF5AF2), Ink::hex(0x40C8E0), Ink::hex(0xFF375F), Ink::hex(0x30D158), Ink::hex(0x7D7AFF), Ink::hex(0xB59469), Ink::hex(0xFFD60A)],
};

const GREY: Ink = Ink::hex(0x8E8E93);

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
    key: (i64, View, usize, [i32; 4], Vec<String>),
    paths: Vec<(ID2D1PathGeometry, String)>,
}

pub struct Ui {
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
    /// Where the graph ends while looking back, so that it stands still under the pointer.
    held: i64,
    pub inspector: bool,
    pub keep: bool,
    pub question: Option<Question>,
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
    hits: Vec<(Rect, Hit)>,
    list: Rect,
    list_height: f32,
    graph: Rect,
    shapes: Option<Shapes>,
    shown: Vec<Line>,
    /// How often everything was drawn, and how often because the bar moved, the list moved, or an
    /// icon was still to come. Tests look at it.
    pub drawn: [u32; 4],
}

impl Default for Ui {
    fn default() -> Self {
        Ui {
            view: View::Memory, sort: View::Memory, span: 120, picked: None, event: None, open: HashSet::new(), search: String::new(), searching: false, all_marked: false, past: None, held: 0, inspector: true, keep: false, question: None, note: None,
            dark: false, active: true, motion: true, mouse: None, pressed: None, scroll: 0.0, scroll_to: 0.0, order: Vec::new(), ordered_by: None, large: HashSet::new(), top: Vec::new(), top_at: (0, View::Memory, 0), colours: HashMap::new(), places: HashMap::new(), shares: HashMap::new(), gliding: HashSet::new(), last_frame: 0.0,
            hits: Vec::new(), list: Rect::default(), list_height: 0.0, graph: Rect::default(), shapes: None, shown: Vec::new(), drawn: [0; 4],
        }
    }
}

/// One coloured part of the bar.
struct Share {
    id: String,
    name: String,
    value: f32,
}

impl Ui {
    fn theme(&self) -> &'static Theme {
        if self.dark { &DARK } else { &LIGHT }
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
            "windows" => GREY,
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
        let mut shares: Vec<Share> = self.top.iter().filter_map(|id| apps.iter().find(|l| l.id == *id)).map(|l| Share { id: l.id.clone(), name: l.name.clone(), value: value(l) }).collect();
        let windows = apps.iter().find(|l| l.id == "windows").map_or(0.0, value);
        let named: f32 = shares.iter().map(|s| s.value).sum();
        shares.push(Share { id: REST.into(), name: "Everything else".into(), value: (used - named - windows).max(0.0) });
        shares.push(Share { id: "windows".into(), name: "Windows".into(), value: windows });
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

    // ---- drawing ----

    /// Draws everything. `clock` is in seconds and `now` in Windows' time. Returns whether
    /// something is still moving.
    pub fn paint(&mut self, c: &mut Canvas, world: &World, w: f32, h: f32, clock: f64, now: i64) -> bool {
        let t = self.theme();
        let passed = (clock - self.last_frame).clamp(0.0, 0.1) as f32;
        self.last_frame = clock;
        self.hits.clear();
        // What it asks about has ended by itself.
        if self.question.as_ref().is_some_and(|q| !world.groups.iter().any(|g| g.id == q.id)) {
            self.question = None;
        }
        self.rank(world);
        c.fill(rect(0.0, 0.0, w, h), t.window);
        let side = if self.inspector && w >= 760.0 { SIDE } else { 0.0 };
        let mut moving = false;

        let main = rect(0.0, BAR, w - side, h - BAR);
        let mut y = main.y + 14.0;
        let inner = rect(PAD, y, main.w - 2.0 * PAD, 0.0);
        y = self.summary(c, world, inner, passed, &mut moving);
        self.drawn[0] += 1;
        self.drawn[1] += moving as u32;
        let bar_moves = std::mem::take(&mut moving);
        let tall = (h * 0.16).clamp(72.0, 150.0);
        self.graph = c.snap(rect(PAD, y, inner.w, tall));
        self.paint_graph(c, world, now);
        self.hits.push((self.graph, Hit::Graph));
        y += tall + 4.0;
        y = self.under_graph(c, world, rect(PAD, y, inner.w, 0.0));
        self.paint_list(c, world, rect(0.0, y, main.w, h - y), passed, &mut moving);
        self.drawn[2] += moving as u32;
        moving |= bar_moves;

        if side > 0.0 {
            self.paint_side(c, world, rect(w - side, BAR, side, h - BAR), now);
        }
        self.toolbar(c, world, w);
        if self.question.is_some() {
            self.paint_question(c, w, h);
        }
        self.drawn[3] += c.waiting as u32;
        moving || c.waiting
    }

    fn hovered(&self, r: Rect) -> bool {
        self.mouse.is_some_and(|(x, y)| r.has(x, y))
    }

    fn toolbar(&mut self, c: &mut Canvas, world: &World, w: f32) {
        let t = self.theme();
        c.fill(rect(0.0, 0.0, w, BAR), t.side);
        c.fill(rect(0.0, BAR - 1.0, w, 1.0), t.line);
        let lights = rect(12.0, 14.0, 64.0, 24.0);
        let over = self.hovered(lights) && self.question.is_none();
        for (i, colour) in [Ink::hex(0xFF5F57), Ink::hex(0xFEBC2E), Ink::hex(0x28C840)].into_iter().enumerate() {
            let x = 22.0 + i as f32 * 20.0;
            let colour = if self.active || over { colour } else { t.ink.alpha(0.16) };
            let held = self.pressed == Some(Hit::Light(i as u8));
            c.circle(x, 26.0, 6.0, if held { colour.toward(Ink::hex(0), 0.25) } else { colour });
            if over {
                let sign = Ink(0.0, 0.0, 0.0, 0.55);
                match i {
                    0 => {
                        c.line((x - 2.6, 23.4), (x + 2.6, 28.6), 1.2, sign);
                        c.line((x + 2.6, 23.4), (x - 2.6, 28.6), 1.2, sign);
                    }
                    1 => c.line((x - 3.2, 26.0), (x + 3.2, 26.0), 1.4, sign),
                    _ => {
                        c.line((x - 3.0, 26.0), (x + 3.0, 26.0), 1.3, sign);
                        c.line((x, 23.0), (x, 29.0), 1.3, sign);
                    }
                }
            }
            self.hits.push((rect(x - 10.0, 14.0, 20.0, 24.0), Hit::Light(i as u8)));
        }
        let (mood, serious) = self.mood(world);
        let ink = if self.active { t.ink } else { t.dim };
        let search = rect(w - 16.0 - if w < 700.0 { 150.0 } else { 190.0 }, 12.0, if w < 700.0 { 150.0 } else { 190.0 }, 28.0);
        let info = rect(search.x - 40.0, 12.0, 32.0, 28.0);
        let stop = rect(info.x - 34.0, 12.0, 32.0, 28.0);
        let tabs = rect(stop.x - 184.0, 12.0, 170.0, 28.0);
        let room = tabs.x - 94.0;
        c.text("Activity", rect(88.0, 9.0, room, 18.0), HEAD, ink, Align::Left);
        c.text(mood, rect(88.0, 26.0, room, 15.0), SMALL, if serious { t.warn } else { t.dim }, Align::Left);

        self.choice(c, tabs, &[("Memory", self.view == View::Memory, Hit::View(View::Memory)), ("Processor", self.view == View::Processor, Hit::View(View::Processor))]);

        let can = self.closable(world).is_some();
        self.tool(c, stop, Hit::Stop, can, false);
        let (x, y) = (stop.x + 16.0, stop.y + 14.0);
        let sign = if can { t.ink } else { t.ink.alpha(0.28) };
        let (a, b) = (7.0, 2.9);
        c.strokes(&[(x - b, y - a), (x + b, y - a), (x + a, y - b), (x + a, y + b), (x + b, y + a), (x - b, y + a), (x - a, y + b), (x - a, y - b), (x - b, y - a)], 1.3, sign);
        c.strokes(&[(x - 2.6, y - 2.6), (x + 2.6, y + 2.6)], 1.3, sign);
        c.strokes(&[(x + 2.6, y - 2.6), (x - 2.6, y + 2.6)], 1.3, sign);
        let fits = w >= 760.0;
        self.tool(c, info, Hit::Info, fits, self.inspector && fits);
        let (x, y) = (info.x + 16.0, info.y + 14.0);
        let sign = if fits { t.ink } else { t.ink.alpha(0.28) };
        c.outline(rect(x - 8.0, y - 6.5, 16.0, 13.0), 3.0, 1.3, sign);
        c.line((x + 3.0, y - 6.0), (x + 3.0, y + 6.0), 1.3, sign);

        c.round(search, 7.0, t.field);
        if self.searching && self.active {
            c.outline(Rect { x: search.x - 2.0, y: search.y - 2.0, w: search.w + 4.0, h: search.h + 4.0 }, 9.0, 2.5, Ink::hex(0x0A84FF).alpha(0.65));
        }
        let (x, y) = (search.x + 14.0, search.y + 13.0);
        c.outline(rect(x - 5.0, y - 5.0, 9.5, 9.5), 4.75, 1.3, t.dim);
        c.strokes(&[(x + 3.4, y + 3.4), (x + 6.4, y + 6.4)], 1.4, t.dim);
        let words = rect(search.x + 27.0, search.y, search.w - 50.0, search.h);
        self.hits.push((search, Hit::Search));
        if self.search.is_empty() {
            c.text("Search", words, BODY, t.dim, Align::Left);
        } else {
            let long = c.width(&self.search, BODY).min(words.w);
            if self.all_marked {
                c.fill(rect(words.x - 1.0, words.y + 5.0, long + 2.0, 18.0), Ink::hex(0x0A84FF).alpha(0.35));
            }
            let text = self.search.clone();
            c.text(&text, words, BODY, t.ink, Align::Left);
            let (x, y) = (search.right() - 13.0, search.y + 14.0);
            c.circle(x, y, 6.5, t.dim);
            c.strokes(&[(x - 2.2, y - 2.2), (x + 2.2, y + 2.2)], 1.3, t.side);
            c.strokes(&[(x + 2.2, y - 2.2), (x - 2.2, y + 2.2)], 1.3, t.side);
            self.hits.push((rect(x - 10.0, y - 12.0, 22.0, 24.0), Hit::ClearSearch));
        }
        if self.searching && self.active && !self.all_marked {
            let x = words.x + if self.search.is_empty() { 0.0 } else { c.width(&self.search, BODY).min(words.w) + 0.5 };
            c.fill(rect(x, words.y + 6.0, 1.2, 16.0), Ink::hex(0x0A84FF));
        }
    }

    /// A button of the toolbar: no edge until the pointer is on it, as on a Mac.
    fn tool(&mut self, c: &Canvas, r: Rect, hit: Hit, can: bool, on: bool) {
        let t = self.theme();
        if can && self.pressed.as_ref() == Some(&hit) {
            c.round(r, 6.0, t.button.alpha(t.button.3 * 1.8));
        } else if on || (can && self.hovered(r)) {
            c.round(r, 6.0, t.button);
        }
        if can {
            self.hits.push((r, hit));
        }
    }

    /// A row of choices of which one is on.
    fn choice(&mut self, c: &mut Canvas, r: Rect, items: &[(&str, bool, Hit)]) {
        let t = self.theme();
        c.round(r, 7.0, t.field);
        let each = r.w / items.len() as f32;
        for (i, (name, on, hit)) in items.iter().enumerate() {
            let place = rect(r.x + i as f32 * each, r.y, each, r.h);
            if *on {
                let front = if self.dark { Ink::hex(0x636368) } else { Ink::hex(0xFFFFFF) };
                c.round(Rect { y: place.y + 2.8, ..place.inset(2.0) }, 5.5, Ink(0.0, 0.0, 0.0, 0.10));
                c.round(place.inset(2.0), 5.5, front);
            }
            let font = if r.h < 26.0 { if *on { SMALL_HEAD } else { SMALL } } else if *on { HEAD } else { BODY };
            c.text(name, place, font, t.ink, Align::Middle);
            self.hits.push((place, hit.clone()));
        }
    }

    fn summary(&mut self, c: &mut Canvas, world: &World, r: Rect, passed: f32, moving: &mut bool) -> f32 {
        let t = self.theme();
        let (shares, whole) = self.shares(world);
        let used: f32 = shares.iter().map(|s| s.value).sum();
        let (large, after) = match self.view {
            View::Memory => (format!("{} free", words::memory((whole - used).max(0.0) as u64)), format!("of {}", words::memory(whole as u64))),
            View::Processor => (format!("{} in use", words::percent(used)), String::new()),
        };
        let spans = rect(r.right() - 168.0, r.y + 4.0, 168.0, 24.0);
        let wide = c.width(&large, LARGE);
        c.text(&large, rect(r.x, r.y, wide + 4.0, 32.0), LARGE, t.ink, Align::Left);
        let mut x = r.x + wide + 10.0;
        if !after.is_empty() {
            c.text(&after, rect(x, r.y + 5.0, 90.0, 24.0), BODY, t.dim, Align::Left);
            x += c.width(&after, BODY) + 14.0;
        }
        if let Some(at) = self.past {
            let label = format!("at {}", words::clock(at));
            c.text(&label, rect(x, r.y + 5.0, 80.0, 24.0), HEAD, t.ink, Align::Left);
            x += c.width(&label, HEAD) + 12.0;
            let button = rect(x, r.y + 5.0, 96.0, 22.0);
            if button.right() < spans.x - 6.0 {
                self.button(c, button, "Back to now", Hit::Now, true, true);
            }
        }
        let choices: Vec<(&str, bool, Hit)> = SPANS.iter().map(|(n, name)| (*name, self.span == *n, Hit::Span(*n))).collect();
        self.choice(c, spans, &choices);

        // The bar. Its parts grow and shrink softly.
        let bar = rect(r.x, r.y + 42.0, r.w, 20.0);
        c.round(bar, 6.0, t.track);
        let mut x = bar.x;
        for s in &shares {
            let want = (s.value / whole).clamp(0.0, 1.0);
            let share = self.shares.entry(s.id.clone()).or_insert(want);
            // The small changes of every second just happen. Only a real change is shown as one.
            let near = if (*share - want).abs() * bar.w < 5.0 && !self.gliding.contains(&s.id) { 1.0 } else { 0.0008 };
            ease(share, want, passed, self.motion, near, moving);
            if *share == want { self.gliding.remove(&s.id); } else { self.gliding.insert(s.id.clone()); }
            let wide = *share * bar.w;
            if wide >= 0.75 {
                let gap = if wide > 3.0 { 1.0 } else { 0.0 };
                // Each part is cut out of the whole rounded bar, so only its ends are round.
                c.clip(rect(x, bar.y, wide - gap, bar.h));
                c.round(bar, 6.0, self.colour(&s.id));
                c.unclip();
            }
            x += wide;
        }
        self.shares.retain(|id, _| shares.iter().any(|s| s.id == *id));
        self.gliding.retain(|id| shares.iter().any(|s| s.id == *id));

        // Which colour is what, over as many lines as it needs.
        let (mut x, mut y) = (r.x, bar.bottom() + 8.0);
        for s in &shares {
            let value = self.amount(s.value);
            let (name, number) = (c.width(&s.name, SMALL), c.width(&value, SMALL));
            let wide = 14.0 + name + 5.0 + number + 16.0;
            if x + wide - 16.0 > r.right() && x > r.x {
                x = r.x;
                y += 18.0;
            }
            c.round(rect(x, y + 4.0, 9.0, 9.0), 2.5, self.colour(&s.id));
            c.text(&s.name, rect(x + 14.0, y, name + 2.0, 17.0), SMALL, t.ink, Align::Left);
            c.text(&value, rect(x + 19.0 + name, y, number + 2.0, 17.0), SMALL, t.dim, Align::Left);
            x += wide;
        }
        y + 26.0
    }

    /// The graph alone: this is what is drawn again and again while it glides.
    pub fn paint_graph(&mut self, c: &mut Canvas, world: &World, now: i64) {
        let t = self.theme();
        let r = self.graph;
        if r.w < 10.0 {
            return;
        }
        c.fill(r, t.window);
        c.fill(r, t.track);
        c.clip(r);
        let step = r.w / (self.span - 1) as f32;
        let last = world.points.back().map_or(0, |p| p.at);
        // While looking back the graph stands still. Otherwise the newest point comes in from
        // the right during the second after it was measured.
        let (end, late) = match self.past {
            Some(_) => (world.points.partition_point(|p| p.at <= self.held).saturating_sub(1), 0.0),
            None if self.motion => (world.points.len().saturating_sub(1), 1.0 - ((now - last) as f32 / SECOND as f32).clamp(0.0, 1.0)),
            None => (world.points.len().saturating_sub(1), 0.0),
        };
        if world.points.len() > 1 {
            let key = (world.points.get(end).map_or(0, |p| p.at), self.view, self.span, [r.x, r.y, r.w, r.h].map(|v| (v * 8.0) as i32), self.top.clone());
            if self.shapes.as_ref().is_none_or(|s| s.key != key) {
                self.shapes = Some(Shapes { paths: self.make_shapes(c, world, end, step), key });
            }
            c.shift(late * step, 0.0);
            for (path, id) in &self.shapes.as_ref().unwrap().paths {
                c.fill_path(path, self.colour(id));
            }
            c.shift(0.0, 0.0);
        }
        // A quarter, a half, three quarters.
        for part in 1..4 {
            c.fill(rect(r.x, (r.y + r.h * part as f32 / 4.0).round(), r.w, 1.0), t.window.alpha(if part == 2 { 0.35 } else { 0.18 }));
        }
        let x_of = |at: i64| {
            let i = world.points.partition_point(|p| p.at < at) as f32;
            r.right() - (end as f32 - i) * step + late * step
        };
        for e in &world.events {
            let x = x_of(e.at);
            if x >= r.x && x <= r.right() {
                let on = self.event == Some(e.at);
                let ink = match e.kind {
                    What::Low => t.red,
                    _ => t.ink,
                };
                c.fill(rect(x - 0.5, r.y, 1.0, r.h), ink.alpha(if on { 0.6 } else { 0.25 }));
                c.circle(x, r.y + 6.0, if on { 4.5 } else { 3.5 }, t.window);
                c.circle(x, r.y + 6.0, if on { 3.5 } else { 2.5 }, ink);
            }
        }
        if let Some(at) = self.past {
            c.fill(rect(x_of(at) - 1.0, r.y, 2.0, r.h), t.ink);
        } else if self.question.is_none() && let Some((mx, _)) = self.mouse.filter(|(x, y)| r.has(*x, *y)) {
            c.fill(rect(mx - 0.5, r.y, 1.0, r.h), t.ink.alpha(0.5));
        }
        c.unclip();
        c.outline(r, 0.0, 1.0, t.line);
    }

    fn make_shapes(&self, c: &Canvas, world: &World, end: usize, step: f32) -> Vec<(ID2D1PathGeometry, String)> {
        let r = self.graph;
        // Not more points than there are pixels.
        let every = (0.75 / step).ceil().max(1.0) as usize;
        let from = end.saturating_sub(self.span + every);
        let picks: Vec<usize> = (from..=end).rev().step_by(every).collect::<Vec<_>>().into_iter().rev().collect();
        if picks.len() < 2 {
            return Vec::new();
        }
        let whole = if self.view == View::Memory { world.total.max(1) as f32 } else { 100.0 };
        let mut low = vec![0.0f32; picks.len()];
        let mut paths = Vec::new();
        let order: Vec<&str> = ["windows", REST].into_iter().chain(self.top.iter().rev().map(String::as_str)).collect();
        for id in order {
            let mut points: Vec<(f32, f32)> = Vec::with_capacity(picks.len() * 2);
            let track = world.tracks.get(id);
            let mut any = false;
            let mut high = low.clone();
            for (k, i) in picks.iter().enumerate() {
                let value = if id == REST {
                    let named: f32 = self.top.iter().map(String::as_str).chain(["windows"]).filter_map(|id| world.tracks.get(id)).map(|t| self.at(t, *i)).sum();
                    let used = if self.view == View::Memory { world.total as f32 - world.points[*i].free } else { world.points[*i].cpu };
                    (used - named).max(0.0)
                } else {
                    track.map_or(0.0, |t| self.at(t, *i))
                };
                any |= value > 0.0;
                high[k] = (low[k] + value / whole).min(1.0);
                points.push((r.right() - (end - i) as f32 * step, r.bottom() - high[k] * r.h));
            }
            for (k, i) in picks.iter().enumerate().rev() {
                points.push((r.right() - (end - i) as f32 * step, r.bottom() - low[k] * r.h));
            }
            low = high;
            if any && let Some(path) = c.path(&points, true) {
                paths.push((path, id.to_string()));
            }
        }
        paths
    }

    fn at(&self, track: &crate::model::Track, i: usize) -> f32 {
        if self.view == View::Memory { &track.memory } else { &track.cpu }.get(i).copied().unwrap_or(0.0)
    }

    fn under_graph(&mut self, c: &mut Canvas, world: &World, r: Rect) -> f32 {
        let t = self.theme();
        let from = SPANS.iter().find(|(n, _)| *n == self.span).map_or("", |(_, name)| name);
        let line = rect(r.x, r.y, r.w, 16.0);
        let hover = if self.past.is_none() && self.question.is_none() { self.mouse.filter(|(x, y)| self.graph.has(*x, *y)) } else { None };
        let there = hover.and_then(|(x, _)| self.moment(world, x)).map(|at| world.index_at(at));
        c.text(&format!("{from} ago"), line, SMALL, t.dim, Align::Left);
        c.text(if self.past.is_some() { "" } else { "Now" }, line, SMALL, t.dim, Align::Right);
        if let Some(p) = there.and_then(|i| world.points.get(i)) {
            let what = if self.view == View::Memory { format!("{} free", words::memory(p.free as u64)) } else { format!("{} in use", words::percent(p.cpu)) };
            c.text(&format!("{}: {what}. Click to look back.", words::clock(p.at)), line, SMALL, t.ink, Align::Middle);
        } else if self.past.is_some() {
            c.text("Drag along the graph to look back", line, SMALL, t.dim, Align::Middle);
        }
        let mut y = r.y + 20.0;
        // The latest things that happened, as many as fit on one line.
        let mut chips: Vec<(f32, &Event, String)> = Vec::new();
        let mut room = r.w;
        for e in world.events.iter().rev().take(6) {
            let time = words::clock(e.at);
            let wide = c.width(&time, SMALL) + c.width(&e.short, SMALL) + 27.0;
            if wide > room {
                break;
            }
            room -= wide + 8.0;
            chips.push((wide, e, time));
        }
        if !chips.is_empty() {
            let mut x = r.x;
            for (wide, e, time) in chips.into_iter().rev() {
                let chip = rect(x, y, wide, 24.0);
                let on = self.event == Some(e.at);
                let over = self.hovered(chip) && self.question.is_none();
                c.round(chip, 6.0, if on { t.picked } else if over { t.button.alpha(t.button.3 * 1.6) } else { t.button });
                let (first, second) = if on { (Ink(1.0, 1.0, 1.0, 0.85), Ink(1.0, 1.0, 1.0, 1.0)) } else { (t.dim, if e.kind == What::Low { t.red } else { t.ink }) };
                let long = c.width(&time, SMALL);
                c.text(&time, rect(x + 10.0, y, long + 2.0, 24.0), SMALL, first, Align::Left);
                c.text(&e.short, rect(x + 17.0 + long, y, wide - long - 20.0, 24.0), SMALL, second, Align::Left);
                self.hits.push((chip, Hit::Event(e.at)));
                x += wide + 8.0;
            }
            y += 30.0;
        }
        y + 4.0
    }

    fn paint_list(&mut self, c: &mut Canvas, world: &World, r: Rect, passed: f32, moving: &mut bool) {
        let t = self.theme();
        let right = r.right() - PAD;
        let (memory, processor) = (rect(right - 78.0, r.y, 78.0, HEADS), rect(right - 160.0, r.y, 76.0, HEADS));
        let graphs = r.w >= 620.0;
        let spark = rect(processor.x - 96.0, r.y, 84.0, HEADS);
        let names = if graphs { spark.x } else { processor.x };
        c.fill(rect(r.x, r.y, r.w, 1.0), t.line);
        c.fill(rect(r.x, r.y + HEADS, r.w, 1.0), t.line);
        c.text("App", rect(PAD + 50.0, r.y, 100.0, HEADS), SMALL, t.dim, Align::Left);
        if graphs {
            c.text(if self.view == View::Memory { "Memory over time" } else { "Processor over time" }, Rect { x: spark.x - 12.0, w: spark.w + 20.0, ..spark }, SMALL, t.dim, Align::Left);
        }
        for (place, name, sort) in [(processor, "Processor", View::Processor), (memory, "Memory", View::Memory)] {
            let on = self.sort == sort;
            c.text(name, Rect { w: place.w - 12.0, ..place }, if on { SMALL_HEAD } else { SMALL }, if on { t.ink } else { t.dim }, Align::Right);
            if on {
                let (x, y) = (place.right() - 5.0, place.y + 13.0);
                c.strokes(&[(x - 3.0, y - 1.5), (x, y + 1.5), (x + 3.0, y - 1.5)], 1.2, t.ink);
            }
            self.hits.push((place, Hit::Sort(sort)));
        }
        self.list = rect(r.x, r.y + HEADS + 1.0, r.w, (r.h - HEADS - 1.0).max(0.0));
        let list = self.list;
        let lines = self.lines(world);
        let height = |l: &Line| if l.part { PART } else { ROW };
        self.list_height = lines.iter().map(height).sum::<f32>() + 12.0;
        let most = (self.list_height - list.h).max(0.0);
        self.scroll_to = self.scroll_to.clamp(0.0, most);
        ease(&mut self.scroll, self.scroll_to, passed * 1.6, self.motion, 0.3, moving);

        c.clip(list);
        let mut top = 6.0;
        let mut later = Vec::new();
        for l in &lines {
            let h = height(l);
            // A line that is new appears where it belongs. One that was there slides to its new place.
            let y = self.places.entry(l.id.clone()).or_insert(top);
            if (*y - top).abs() > list.h {
                *y = top;
            }
            ease(y, top, passed, self.motion, 0.3, moving);
            later.push((rect(list.x, list.y + *y - self.scroll, list.w, h), l));
            top += h;
        }
        self.places.retain(|id, _| lines.iter().any(|l| l.id == *id));
        for (place, l) in later {
            if place.bottom() < list.y || place.y > list.bottom() {
                continue;
            }
            self.paint_line(c, world, place, l, names, graphs.then_some(spark), processor, memory);
            // Only what can be seen can be clicked.
            let seen = rect(place.x, place.y.max(list.y), place.w, place.bottom().min(list.bottom()) - place.y.max(list.y));
            if !l.part {
                self.hits.push((seen, Hit::Row(l.id.clone())));
                self.hits.push((Rect { w: PAD + 14.0 + l.depth as f32 * 18.0, ..seen }, Hit::Arrow(l.id.clone())));
            }
        }
        if lines.is_empty() {
            let text = if world.groups.is_empty() { "Looking at this PC\u{2026}" } else { "Nothing matches your search" };
            c.text(text, rect(list.x, list.y + 24.0, list.w, 24.0), BODY, t.dim, Align::Middle);
        }
        if most > 1.0 && self.hovered(list) {
            let long = (list.h * list.h / self.list_height).max(28.0);
            let y = list.y + 3.0 + (list.h - 6.0 - long) * (self.scroll / most).clamp(0.0, 1.0);
            c.round(rect(list.right() - 10.0, y, 6.0, long), 3.0, t.ink.alpha(0.28));
        }
        c.unclip();
        self.shown = lines;
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_line(&self, c: &mut Canvas, world: &World, place: Rect, l: &Line, names: f32, spark: Option<Rect>, processor: Rect, memory: Rect) {
        let t = self.theme();
        let picked = !l.part && self.event.is_none() && self.picked.as_deref() == Some(&l.id);
        let strong = picked && self.active && !self.searching;
        if picked {
            c.round(rect(place.x + 10.0, place.y + 1.0, place.w - 20.0, place.h - 2.0), 6.0, if strong { t.picked } else { t.picked_behind });
        } else if !l.part && self.question.is_none() && self.hovered(place) && self.list.has(self.mouse.unwrap().0, self.mouse.unwrap().1) {
            c.round(rect(place.x + 10.0, place.y + 1.0, place.w - 20.0, place.h - 2.0), 6.0, t.hover);
        }
        let (ink, dim) = if strong { (Ink(1.0, 1.0, 1.0, 1.0), Ink(1.0, 1.0, 1.0, 0.82)) } else { (t.ink, t.dim) };
        let x = PAD + l.depth as f32 * 18.0;
        let number = |c: &mut Canvas, place_x: Rect, text: String, ink: Ink, font: Font| c.text(&text, Rect { y: place.y, h: place.h, w: place_x.w - 12.0, ..place_x }, font, ink, Align::Right);
        if l.part {
            let wide = c.width(&l.name, SMALL).min((names - x - 62.0).max(20.0));
            c.text(&l.name, rect(x + 32.0, place.y, wide + 2.0, place.h), SMALL, ink, Align::Left);
            c.text(&l.about, rect(x + 42.0 + wide, place.y, (names - x - 54.0 - wide).max(0.0), place.h), SMALL, dim, Align::Left);
            number(c, processor, words::percent(l.cpu), dim, SMALL);
            number(c, memory, words::memory(l.memory as u64), dim, SMALL);
            return;
        }
        let middle = place.y + place.h / 2.0;
        if self.past.is_none() || l.id == SMALLS {
            let (ax, open) = (x + 5.0, self.open.contains(&l.id));
            let points = if open { [(ax - 3.6, middle - 1.8), (ax, middle + 1.8), (ax + 3.6, middle - 1.8)] } else { [(ax - 1.8, middle - 3.6), (ax + 1.8, middle), (ax - 1.8, middle + 3.6)] };
            c.strokes(&points, 1.5, dim);
        }
        let tile = rect(x + 18.0, middle - 12.0, 24.0, 24.0);
        self.tile(c, world, &l.id, &l.name, tile);
        let text = rect(x + 50.0, place.y, (names - x - 58.0).max(0.0), place.h);
        c.text(&l.name, Rect { y: place.y + 4.0, h: 17.0, ..text }, if strong { HEAD } else { BODY }, ink, Align::Left);
        c.text(&l.about, Rect { y: place.y + 20.0, h: 15.0, ..text }, SMALL, dim, Align::Left);
        if let Some(s) = spark && let Some(track) = world.tracks.get(&l.id) {
            self.spark(c, world, track, rect(s.x, place.y + 9.0, s.w, place.h - 18.0), if strong { Ink(1.0, 1.0, 1.0, 0.85) } else { self.colour(&l.id) });
        }
        let by_memory = self.sort == View::Memory;
        number(c, processor, words::percent(l.cpu), if by_memory { dim } else { ink }, if by_memory { BODY } else { HEAD });
        number(c, memory, words::memory(l.memory as u64), if by_memory { ink } else { dim }, if by_memory { HEAD } else { BODY });
    }

    /// What one app used over the shown time, on the same scale for all of them.
    fn spark(&self, c: &Canvas, world: &World, track: &crate::model::Track, r: Rect, ink: Ink) {
        let end = match self.past {
            Some(_) => world.points.partition_point(|p| p.at <= self.held).saturating_sub(1),
            None => world.points.len().saturating_sub(1),
        };
        let parts = 42usize;
        let whole = if self.view == View::Memory { world.total as f32 / 4.0 } else { 50.0 };
        let mut points = vec![(r.x, r.bottom())];
        for k in 0..=parts {
            let back = (parts - k) * self.span / parts;
            let value = if back > end { 0.0 } else { (0..(self.span / parts).max(1)).filter_map(|n| (back + n <= end).then(|| self.at(track, end - back - n))).fold(0.0, f32::max) };
            // Small values still show as a thin line.
            let high = if value > 0.0 { (value / whole).min(1.0).sqrt().max(0.05) } else { 0.0 };
            points.push((r.x + r.w * k as f32 / parts as f32, r.bottom() - high * r.h));
        }
        points.push((r.right(), r.bottom()));
        c.fill(rect(r.x, r.bottom(), r.w, 1.0), ink.alpha(0.25));
        if let Some(path) = c.path(&points, true) {
            c.fill_path(&path, ink);
        }
    }

    /// An app's own icon, or a tile in the same shape for what has none.
    fn tile(&self, c: &mut Canvas, world: &World, id: &str, name: &str, r: Rect) {
        let t = self.theme();
        let white = Ink(1.0, 1.0, 1.0, 1.0);
        let round = r.w * 0.24;
        let (x, y, u) = (r.x + r.w / 2.0, r.y + r.h / 2.0, r.w / 24.0);
        let plain = |c: &Canvas, ink: Ink| c.round(r.inset(u), round, ink);
        if id == SMALLS {
            plain(c, t.rest);
            for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
                c.circle(x + dx * u, y + dy * u, 2.0 * u, white);
            }
        } else if id == "windows" {
            plain(c, GREY);
            for (dx, dy) in [(-5.2, -5.2), (0.6, -5.2), (-5.2, 0.6), (0.6, 0.6)] {
                c.round(rect(x + dx * u, y + dy * u, 4.6 * u, 4.6 * u), 0.8 * u, white);
            }
        } else if id.starts_with("work:") {
            plain(c, Ink::hex(0x3A3A3E));
            c.strokes(&[(x - 5.0 * u, y - 4.0 * u), (x - 1.0 * u, y), (x - 5.0 * u, y + 4.0 * u)], 1.8 * u, white);
            c.strokes(&[(x + 0.5 * u, y + 4.0 * u), (x + 5.0 * u, y + 4.0 * u)], 1.8 * u, white);
        } else if !world.find(id).is_some_and(|g| c.icon(&g.icon, r, 1.0)) {
            // Which grey or colour it gets doesn't change: it follows from the name.
            let sum = name.bytes().fold(0usize, |s, b| s.wrapping_mul(31).wrapping_add(b as usize));
            plain(c, t.colours[sum % 8].toward(Ink::hex(0x707078), 0.45));
            let first: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            c.text(&first, r, if r.w > 30.0 { TITLE } else { HEAD }, white, Align::Middle);
        }
    }

    fn button(&mut self, c: &mut Canvas, r: Rect, name: &str, hit: Hit, main: bool, can: bool) {
        let t = self.theme();
        let held = can && self.pressed.as_ref() == Some(&hit);
        let over = can && self.hovered(r);
        let fill = if main { if held { t.accent.toward(Ink::hex(0), 0.2) } else if over { t.accent.toward(Ink::hex(0xFFFFFF), 0.10) } else { t.accent } } else { t.button.alpha(t.button.3 * if held { 2.2 } else if over { 1.6 } else { 1.0 }) };
        c.round(r, 6.0, if can { fill } else { t.button });
        let ink = if !can { t.ink.alpha(0.35) } else if main { Ink(1.0, 1.0, 1.0, 1.0) } else { t.ink };
        c.text(name, r, if main { HEAD } else { BODY }, ink, Align::Middle);
        if can {
            self.hits.push((r, hit));
        }
    }

    fn paint_side(&mut self, c: &mut Canvas, world: &World, r: Rect, now: i64) {
        let t = self.theme();
        c.fill(r, t.side);
        c.fill(rect(r.x, r.y, 1.0, r.h), t.line);
        let (x, w) = (r.x + 16.0, r.w - 32.0);
        let mut y = r.y + 16.0;
        let part = |c: &mut Canvas, y: &mut f32, name: &str, text: &str, ink: Ink| {
            c.text(name, rect(x, *y, w, 15.0), SMALL, t.dim, Align::Left);
            *y += 17.0 + c.paragraph(text, x, *y + 16.0, w, BODY, ink) + 10.0;
        };
        if let Some(e) = self.event.and_then(|at| world.events.iter().find(|e| e.at == at)).cloned() {
            y += c.paragraph(&e.title, x, y, w, TITLE, t.ink) + 6.0;
            y += c.paragraph(&e.what, x, y, w, BODY, t.ink) + 14.0;
            part(c, &mut y, "When", &capital(&words::when(e.at, now)), t.ink);
            if !e.by.is_empty() {
                part(c, &mut y, "Started by", &e.by, t.ink);
            }
            return;
        }
        let picked = self.picked.clone();
        let Some(g) = picked.as_deref().and_then(|id| world.find(id)) else {
            if picked.as_deref() == Some(SMALLS) {
                y += c.paragraph("Small programs", x, y, w, TITLE, t.ink) + 6.0;
                c.paragraph("Helpers of Windows, your devices and your apps. Alone they don\u{2019}t matter much. Click the triangle to see each one.", x, y, w, BODY, t.ink);
                return;
            }
            y += c.paragraph("This PC", x, y, w, TITLE, t.ink) + 6.0;
            y += c.paragraph("Click an app to see what it is, what started it and whether you can close it.", x, y, w, BODY, t.ink) + 14.0;
            part(c, &mut y, "Memory", &format!("{} of {} in use", words::memory(world.total.saturating_sub(world.free)), words::memory(world.total)), t.ink);
            part(c, &mut y, "Processor", &format!("{} in use", words::percent(world.cpu)), t.ink);
            part(c, &mut y, "Programs running", &world.groups.iter().map(|g| g.members.len()).sum::<usize>().to_string(), t.ink);
            self.paint_keep(c, rect(x, y, w, r.bottom() - y));
            return;
        };
        let live = world.groups.iter().any(|n| n.id == g.id);
        let g = g.clone();
        self.tile(c, world, &g.id, &g.name, rect(x - 1.0, y, 38.0, 38.0));
        c.text(&g.name, rect(x + 46.0, y + 1.0, w - 46.0, 21.0), TITLE, t.ink, Align::Left);
        c.text(if live { &g.about } else { "Closed" }, rect(x + 46.0, y + 21.0, w - 46.0, 16.0), SMALL, t.dim, Align::Left);
        y += 50.0;
        y += c.paragraph(&g.what, x, y, w, BODY, t.ink) + 14.0;

        let (memory, cpu) = match self.index(world) {
            Some(i) => world.tracks.get(&g.id).map_or((0.0, 0.0), |t| (t.memory.get(i).copied().unwrap_or(0.0), t.cpu.get(i).copied().unwrap_or(0.0))),
            None if live => (g.memory as f32, g.cpu),
            None => (0.0, 0.0),
        };
        for (name, value) in [("Memory", words::memory(memory as u64)), ("Processor", words::percent(cpu)), ("Programs", g.members.len().to_string())] {
            c.text(name, rect(x, y, w, 20.0), BODY, t.dim, Align::Left);
            c.text(&value, rect(x, y, w, 20.0), BODY, t.ink, Align::Right);
            c.fill(rect(x, y + 22.0, w, 1.0), t.line);
            y += 26.0;
        }
        y += 8.0;
        part(c, &mut y, "Started by", &g.by, t.ink);
        let (word, ink) = match g.safe {
            Safe::Yes => ("Yes.", t.good),
            Safe::Careful => ("Yes, at a cost.", t.warn),
            Safe::Never => ("No.", t.red),
        };
        c.text("Safe to close?", rect(x, y, w, 15.0), SMALL, t.dim, Align::Left);
        c.text(word, rect(x, y + 16.0, w, 18.0), HEAD, ink, Align::Left);
        y += 34.0 + c.paragraph(&g.why, x, y + 34.0, w, BODY, t.ink) + 12.0;

        let can = self.closable(world).is_some_and(|c| c.id == g.id);
        let foot = r.bottom() - 16.0 - 28.0;
        // At the bottom, or below the text if there is not enough room.
        let y_buttons = foot.max(y);
        let half = (w - 8.0) / 2.0;
        self.button(c, rect(x, y_buttons, half, 28.0), "Quit", Hit::Quit, false, can);
        self.button(c, rect(x + half + 8.0, y_buttons, half, 28.0), "Force Quit\u{2026}", Hit::Force, false, can);
        if let Some((id, text)) = self.note.clone()
            && id == g.id
        {
            let tall = c.paragraph_height(&text, w, SMALL);
            if y_buttons - tall - 8.0 >= y - 8.0 {
                c.paragraph(&text, x, y_buttons - tall - 8.0, w, SMALL, t.dim);
            }
        }
    }

    /// The switch for watching on, where nothing else is shown.
    fn paint_keep(&mut self, c: &mut Canvas, r: Rect) {
        let t = self.theme();
        let text = "Fills the graph while this window is closed and warns you when memory runs out. It uses very little.";
        let tall = 26.0 + c.paragraph_height(text, r.w, SMALL);
        let y = (r.bottom() - 16.0 - tall).max(r.y + 6.0);
        c.fill(rect(r.x, y - 12.0, r.w, 1.0), t.line);
        c.text("Keep watching", rect(r.x, y, r.w - 50.0, 20.0), HEAD, t.ink, Align::Left);
        let switch = rect(r.right() - 36.0, y, 36.0, 20.0);
        c.round(switch, 10.0, if self.keep { t.accent } else { t.ink.alpha(if self.dark { 0.25 } else { 0.18 }) });
        c.circle(if self.keep { switch.right() - 10.0 } else { switch.x + 10.0 }, y + 10.0, 8.0, Ink(1.0, 1.0, 1.0, 1.0));
        c.paragraph(text, r.x, y + 26.0, r.w, SMALL, t.dim);
        self.hits.push((Rect { y: y - 4.0, h: 28.0, ..r }, Hit::Keep));
    }

    fn paint_question(&mut self, c: &mut Canvas, w: f32, h: f32) {
        let t = self.theme();
        let Some(q) = self.question.clone() else { return };
        self.hits.push((rect(0.0, 0.0, w, h), Hit::Shade));
        c.fill(rect(0.0, 0.0, w, h), Ink(0.0, 0.0, 0.0, if self.dark { 0.45 } else { 0.22 }));
        let wide = 300.0;
        let (title, text) = (c.paragraph_height(&q.title, wide - 40.0, HEAD), c.paragraph_height(&q.text, wide - 40.0, BODY));
        let tall = 20.0 + title + 6.0 + text + 18.0 + 28.0 + 20.0;
        let r = rect(((w - wide) / 2.0).round(), ((h - tall) * 0.4).round(), wide, tall);
        for i in (1..=14).rev() {
            let far = i as f32 * 1.5;
            c.round(Rect { x: r.x - far, y: r.y - far + 6.0, w: r.w + 2.0 * far, h: r.h + 2.0 * far }, 12.0 + far, Ink(0.0, 0.0, 0.0, 0.016));
        }
        c.round(r, 12.0, if self.dark { Ink::hex(0x2F2F33) } else { Ink::hex(0xFFFFFF) });
        c.outline(r, 12.0, 1.0, t.line);
        let mut y = r.y + 20.0;
        y += c.paragraph(&q.title, r.x + 20.0, y, wide - 40.0, HEAD, t.ink) + 6.0;
        y += c.paragraph(&q.text, r.x + 20.0, y, wide - 40.0, BODY, t.ink) + 18.0;
        let half = (wide - 48.0) / 2.0;
        // The safe answer is the one that Return gives.
        self.button(c, rect(r.x + 20.0, y, half, 28.0), q.yes, Hit::Yes, false, true);
        self.button(c, rect(r.x + 28.0 + half, y, half, 28.0), "Cancel", Hit::No, true, true);
    }

    // ---- answering ----

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let found = self.hits.iter().rev().find(|(r, _)| r.has(x, y)).map(|(_, h)| h.clone());
        // From the moment a question is asked only its answers count, even before it is drawn.
        if self.question.is_some() && !matches!(found, Some(Hit::Yes | Hit::No)) {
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
        let end = match self.past {
            Some(_) => world.points.partition_point(|p| p.at <= self.held).saturating_sub(1),
            None => world.points.len().checked_sub(1)?,
        };
        let step = self.graph.w / (self.span - 1) as f32;
        let back = ((self.graph.right() - x) / step).round().max(0.0) as usize;
        world.points.get(end.saturating_sub(back)).map(|p| p.at)
    }

    fn look_back(&mut self, world: &World, x: f32) {
        if self.past.is_none() {
            self.held = world.points.back().map_or(0, |p| p.at);
        }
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

    /// The window goes out of sight. A question must not wait there for hours.
    pub fn hide(&mut self) {
        self.question = None;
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
            Hit::View(view) => {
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
            Hit::Yes => return self.question.take().map(|q| Command::End(q.id, q.keys)),
            Hit::No => self.question = None,
            Hit::Keep => {
                self.keep = !self.keep;
                return Some(Command::Keep(self.keep));
            }
            Hit::Graph | Hit::Search | Hit::Row(_) | Hit::Shade => {}
        }
        None
    }

    pub fn show_event(&mut self, world: &World, at: i64) {
        if self.past.is_none() {
            self.held = world.points.back().map_or(0, |p| p.at);
        }
        // One that is further back than the graph shows: show more.
        let back = world.points.len() - world.index_at(at);
        if back > self.span {
            self.span = SPANS.iter().map(|(n, _)| *n).find(|n| *n >= back).unwrap_or(1800);
        }
        self.past = Some(at);
        self.event = Some(at);
    }

    /// The picked app, if it may be closed.
    fn closable<'a>(&self, world: &'a World) -> Option<&'a Group> {
        let id = self.picked.as_deref().filter(|_| self.past.is_none() && self.event.is_none())?;
        // Not one that a search has put out of sight.
        world.groups.iter().find(|g| g.id == id).filter(|g| g.safe != Safe::Never && self.shown.iter().any(|l| l.id == g.id))
    }

    fn quit(&mut self, world: &World) -> Option<Command> {
        let g = self.closable(world)?;
        if g.windows.is_empty() {
            // There is no window to ask, so it would end at once: that needs a question.
            self.question = Some(Question { id: g.id.clone(), title: format!("Quit \u{201C}{}\u{201D}?", g.name), text: format!("It has no window that could ask you to save, so it ends at once. {}", g.why), yes: "Quit", keys: g.members.iter().map(|m| m.key).collect() });
            return None;
        }
        Some(Command::Ask(g.id.clone()))
    }

    fn ask_force(&mut self, world: &World) {
        if let Some(g) = self.closable(world) {
            self.question = Some(Question { id: g.id.clone(), title: format!("Force \u{201C}{}\u{201D} to quit?", g.name), text: "It ends at once. Anything you haven\u{2019}t saved in it is lost.".into(), yes: "Force Quit", keys: g.members.iter().map(|m| m.key).collect() });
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
        match key {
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
                        Some(p) => self.past = Some(p.at),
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
        // Keep it in sight.
        let top: f32 = 6.0 + self.shown[..rows[to]].iter().map(|l| if l.part { PART } else { ROW }).sum::<f32>();
        if top - 6.0 < self.scroll_to {
            self.scroll_to = top - 6.0;
        } else if top + ROW + 6.0 > self.scroll_to + self.list.h {
            self.scroll_to = top + ROW + 6.0 - self.list.h;
        }
    }

    /// Whether the graph glides by itself now.
    pub fn glides(&self) -> bool {
        self.motion && self.past.is_none()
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
            let mut t = Try { ui: Ui { motion: false, ..Default::default() }, world: demo::world(), canvas, picture, kit, size: (w, h), clock: 0.0 };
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
            for back in [t.window, t.side, over(t.field, t.side), over(t.button, t.window), over(t.hover, t.window)] {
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

    /// Everything that is kept between pictures must give the same picture as starting afresh.
    #[test]
    fn what_is_kept_is_never_out_of_date() {
        let mut t = Try::new(980.0, 720.0);
        let events: Vec<i64> = t.world.events.iter().map(|e| e.at).collect();
        let mut check = |t: &mut Try, what: &str| {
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
