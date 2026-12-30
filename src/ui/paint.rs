//! How the window looks: cards that lie on it, and what moves in them.
//!
//! Everything that moves does so on a spring (`go`), so it can be turned around halfway without a
//! jump. When Windows is set to show no motion, everything is where it belongs at once.

use super::*;

mod store;

/// Between the cards and around them.
const GAP: f32 = 10.0;
/// From the edge of a card to what is in it.
const INSIDE: f32 = 16.0;
const CORNER: f32 = 14.0;
const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);
const BLACK: Ink = Ink(0.0, 0.0, 0.0, 1.0);

/// How something moves.
#[derive(Clone, Copy)]
pub(super) enum Feel {
    /// Slows down into its place.
    Calm,
    /// Quicker, and almost without a swing: for what has a wall right behind it.
    Snug,
    /// Swings a little past it, as a thing with weight does.
    Lively,
}

#[derive(Clone, Copy)]
pub(super) struct Spring {
    at: f32,
    speed: f32,
    /// The picture it was last needed in.
    seen: u32,
}

#[cfg(test)]
impl Spring {
    pub(super) fn at(&self) -> f32 {
        self.at
    }
}

/// The state of one line of the list, from 0 to 1.
struct Look {
    /// How much of the mark of the picked line lies under it.
    marked: f32,
    /// How far the pointer's shade has come.
    warm: f32,
    /// How far its triangle has turned.
    turned: f32,
}

pub fn draw_button(c: &mut Canvas, t: &Theme, r: Rect, name: &str, main: bool, can: bool, over: bool, held: bool) {
    let round = r.h / 2.0;
    if main && can {
        let ink = if held { t.accent.toward(BLACK, 0.18) } else if over { t.accent.toward(WHITE, 0.08) } else { t.accent };
        c.round_shaded(r, round, ink.toward(WHITE, 0.10), ink);
    } else {
        c.round(r, round, t.button.alpha(t.button.3 * if !can { 0.7 } else if held { 2.2 } else if over { 1.6 } else { 1.0 }));
    }
    let ink = if !can { t.ink.alpha(0.35) } else if main { WHITE } else { t.ink };
    c.text(name, r, if main { HEAD } else { BODY }, ink, Align::Middle);
}

impl Ui {
    // ---- what moves ----

    /// Where something is on its way to `to`. The first time it is there at once. `near` is what
    /// is too little to be seen.
    fn go(&mut self, key: &str, to: f32, feel: Feel, near: f32) -> f32 {
        if !self.motion {
            self.springs.remove(key);
            return to;
        }
        let (seen, passed) = (self.drawn[0], self.passed);
        let Some(s) = self.springs.get_mut(key) else {
            self.springs.insert(key.to_string(), Spring { at: to, speed: 0.0, seen });
            return to;
        };
        s.seen = seen;
        if s.at == to && s.speed == 0.0 {
            return to;
        }
        let (stiff, damp) = match feel {
            Feel::Calm => (520.0, 45.0),
            Feel::Snug => (560.0, 42.0),
            Feel::Lively => (560.0, 33.0),
        };
        let steps = (passed / 0.004).ceil().max(1.0);
        let step = passed / steps;
        for _ in 0..steps as usize {
            s.speed += ((to - s.at) * stiff - s.speed * damp) * step;
            s.at += s.speed * step;
        }
        if (s.at - to).abs() < near && s.speed.abs() < near * 30.0 {
            (s.at, s.speed) = (to, 0.0);
        } else {
            self.moves = true;
        }
        s.at
    }

    /// Lets something begin at `at`, or go on from there.
    fn begin(&mut self, key: &str, at: f32) {
        let seen = self.drawn[0];
        self.springs.entry(key.to_string()).and_modify(|s| s.at = at).or_insert(Spring { at, speed: 0.0, seen });
    }

    /// Comes softly while `on` and goes softly after. Costs nothing for what is off.
    fn warm(&mut self, key: &str, on: bool) -> f32 {
        if !self.springs.contains_key(key) {
            if !on {
                return 0.0;
            }
            self.begin(key, 0.0);
        }
        let v = self.go(key, on as u8 as f32, Feel::Calm, 0.01);
        if v == 0.0 && !on {
            self.springs.remove(key);
        }
        v.clamp(0.0, 1.0)
    }

    /// The graph stands still: while looking back, and behind a question.
    fn still(&self) -> bool {
        self.past.is_some() || self.question.is_some() || self.asked.is_some()
    }

    /// Whether the graph glides by itself now. Then it is drawn alone, over what was there: so
    /// never while something lies in front of it.
    pub fn glides(&self) -> bool {
        self.motion && !self.still() && !self.storage
    }

    // ---- the whole ----

    /// Draws everything. `clock` is in seconds and `now` in Windows' time. Returns whether
    /// something is still moving.
    pub fn paint(&mut self, c: &mut Canvas, world: &World, w: f32, h: f32, clock: f64, now: i64) -> bool {
        let t = self.theme();
        self.passed = (clock - self.last_frame).clamp(0.0, 0.1) as f32;
        self.last_frame = clock;
        self.moves = false;
        self.drawn[0] = self.drawn[0].wrapping_add(1);
        // What the pointer is on, by what was drawn last.
        let over = self.mouse.and_then(|(x, y)| self.hit(x, y));
        self.hits.clear();
        // What it asks about has ended by itself.
        if self.question.as_ref().is_some_and(|q| q.clean.is_empty() && !world.groups.iter().any(|g| g.id == q.id)) {
            self.question = None;
        }
        // The moment that is looked back at is no longer kept.
        if self.past.is_some_and(|at| world.points.front().is_none_or(|p| at < p.at)) {
            self.to_now();
        }
        self.pass(now);
        self.rank(world);
        self.fit(world);
        if self.rose != Some((self.view, self.span)) {
            // The first time, or something else to show: it grows out of the ground.
            self.begin("rise", if self.rose.is_some_and(|(v, _)| v == self.view) { 0.55 } else { 0.0 });
            self.rose = Some((self.view, self.span));
        }
        self.rise = self.go("rise", 1.0, Feel::Calm, 0.002);

        c.fill(rect(0.0, 0.0, w, h), t.window);
        let fits = w >= 760.0;
        let side = self.go("side", (self.inspector && fits) as u8 as f32, Feel::Calm, 0.002);
        let main = rect(GAP, BAR, w - 2.0 * GAP - (SIDE + GAP) * side, h - BAR - GAP);

        let (mut moving, mut bar_moves) = (false, false);
        if self.storage {
            self.graph = Rect::default();
            self.paint_store(c, main);
        } else {
            let bottom = self.paint_top(c, world, main, h, over, now, &mut bar_moves);
            self.drawn[1] = self.drawn[1].wrapping_add(bar_moves as u32);
            self.paint_list(c, world, rect(main.x, bottom + GAP, main.w, (main.bottom() - bottom - GAP).max(0.0)), &mut moving);
            self.drawn[2] = self.drawn[2].wrapping_add(moving as u32);
        }

        if side > 0.001 {
            self.paint_side(c, world, rect(w - (SIDE + GAP) * side, BAR, SIDE, h - BAR - GAP), now);
        }
        self.toolbar(c, world, w);
        self.paint_question(c, world, w, h);

        self.drawn[3] = self.drawn[3].wrapping_add(c.waiting as u32);
        let frame = self.drawn[0];
        self.springs.retain(|_, s| s.seen == frame);
        moving || bar_moves || self.moves || c.waiting
    }

    /// Most of the time the processor does little. Then the graph shows only the lower part of its
    /// range, so that there is something to see.
    fn fit(&mut self, world: &World) {
        let from = world.points.len().saturating_sub(self.span);
        let most = world.points.iter().skip(from).map(|p| p.cpu).fold(0.0, f32::max) * 1.15;
        let wanted = [25.0, 50.0, 100.0].into_iter().find(|r| most <= *r).unwrap_or(100.0);
        // Back down only when it clearly fits, or it would go up and down.
        if wanted > self.reach || most < wanted * 0.85 && wanted < self.reach || self.rose.is_none() {
            if self.view == View::Processor && self.rose.is_some() {
                // It seems to grow or shrink from what was there.
                let at = self.rise * wanted / self.reach;
                self.begin("rise", at);
            }
            self.reach = wanted;
        }
    }

    /// What reaches to the top of the graph.
    fn whole(&self, world: &World) -> f32 {
        if self.view == View::Memory { world.total.max(1) as f32 } else { self.reach }
    }

    /// Lets the graph's time go on, or stand still. After that it catches up instead of jumping.
    fn pass(&mut self, now: i64) {
        if self.present == 0 {
            self.present = now;
        }
        if self.still() {
            self.lag = now - self.present;
        } else if self.lag != 0 {
            let left = (self.lag as f64 * (-self.passed as f64 * 10.0).exp()) as i64;
            if !self.motion || self.lag < SECOND / 30 || self.lag > 30 * SECOND {
                self.lag = 0;
            } else {
                self.lag = left;
                self.moves = true;
            }
        }
        self.present = now - self.lag;
    }

    fn hovered(&self, r: Rect) -> bool {
        self.question.is_none() && self.mouse.is_some_and(|(x, y)| r.has(x, y))
    }

    /// Something that lies on the window: its soft shadow, itself, and a fine edge.
    fn surface(&self, c: &Canvas, r: Rect, corner: f32, high: f32) {
        let t = self.theme();
        c.shadow(r, corner, high, if self.dark { 0.20 } else { 0.055 });
        // Two filled shapes make the same edge as a line around it, in less time.
        c.round(r, corner, t.card.toward(t.edge.alpha(1.0), t.edge.3));
        c.round(r.inset(1.0), corner - 1.0, t.card);
    }

    // ---- the bar at the top ----

    fn toolbar(&mut self, c: &mut Canvas, world: &World, w: f32) {
        let t = self.theme();
        let lights = rect(12.0, 14.0, 64.0, 24.0);
        let over = self.hovered(lights);
        for (i, colour) in [Ink::hex(0xFF5F57), Ink::hex(0xFEBC2E), Ink::hex(0x28C840)].into_iter().enumerate() {
            let x = 22.0 + i as f32 * 20.0;
            let colour = if self.active || over { colour } else { t.ink.alpha(0.16) };
            let held = self.pressed == Some(Hit::Light(i as u8));
            c.circle(x, 26.0, 6.0, if held { colour.toward(BLACK, 0.25) } else { colour });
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
        // As wide as the card below, together with the two buttons.
        let long = (w - 504.0).clamp(96.0, SIDE - 78.0);
        let search = rect(w - GAP - long, 12.0, long, 28.0);
        let info = rect(search.x - 44.0, 12.0, 34.0, 28.0);
        let stop = rect(info.x - 34.0, 12.0, 34.0, 28.0);
        let wide = if w < 700.0 { 204.0 } else { 246.0 };
        let tabs = rect(stop.x - wide - 10.0, 12.0, wide, 28.0);
        let room = tabs.x - 94.0;
        c.text("Activity", rect(88.0, 9.0, room, 18.0), HEAD, ink, Align::Left);
        c.circle(91.5, 34.0, 3.0, if serious { t.warn } else { t.colours[5] });
        c.text(mood, rect(99.0, 26.0, room - 11.0, 15.0), SMALL, if serious { t.warn } else { t.dim }, Align::Left);

        self.choice(c, "tabs", tabs, &[("Memory", !self.storage && self.view == View::Memory, Hit::View(View::Memory)), ("Processor", !self.storage && self.view == View::Processor, Hit::View(View::Processor)), ("Storage", self.storage, Hit::Storage)]);

        self.surface(c, rect(stop.x, 12.0, 68.0, 28.0), 14.0, 4.0);
        let can = self.closable(world).is_some();
        self.tool(c, stop, Hit::Stop, can, false);
        let (x, y) = (stop.x + 17.5, stop.y + 14.0);
        let sign = if can { t.ink } else { t.ink.alpha(0.28) };
        let (a, b) = (6.6, 2.75);
        c.strokes(&[(x - b, y - a), (x + b, y - a), (x + a, y - b), (x + a, y + b), (x + b, y + a), (x - b, y + a), (x - a, y + b), (x - a, y - b), (x - b, y - a)], 1.3, sign);
        c.strokes(&[(x - 2.4, y - 2.4), (x + 2.4, y + 2.4)], 1.3, sign);
        c.strokes(&[(x + 2.4, y - 2.4), (x - 2.4, y + 2.4)], 1.3, sign);
        let fits = w >= 760.0;
        self.tool(c, info, Hit::Info, fits, self.inspector && fits);
        let (x, y) = (info.x + 16.5, info.y + 14.0);
        let sign = if !fits { t.ink.alpha(0.28) } else if self.inspector { t.link } else { t.ink };
        c.outline(rect(x - 8.0, y - 6.5, 16.0, 13.0), 3.5, 1.3, sign);
        c.line((x + 3.0, y - 6.0), (x + 3.0, y + 6.0), 1.3, sign);

        self.surface(c, search, 14.0, 4.0);
        let glow = self.warm("search", self.searching && self.active);
        if glow > 0.0 {
            let far = 2.0 + 4.0 * (1.0 - glow);
            c.outline(Rect { x: search.x - far, y: search.y - far, w: search.w + 2.0 * far, h: search.h + 2.0 * far }, 14.0 + far, 2.5, Ink::hex(0x0A84FF).alpha(0.65 * glow));
        }
        let (x, y) = (search.x + 16.0, search.y + 13.0);
        c.outline(rect(x - 5.0, y - 5.0, 9.5, 9.5), 4.75, 1.3, t.dim);
        c.strokes(&[(x + 3.4, y + 3.4), (x + 6.4, y + 6.4)], 1.4, t.dim);
        let words = rect(search.x + 29.0, search.y, search.w - 54.0, search.h);
        self.hits.push((search, Hit::Search));
        if self.search.is_empty() {
            c.text("Search", words, BODY, t.dim, Align::Left);
        } else {
            let long = c.width(&self.search, BODY).min(words.w);
            if self.all_marked {
                c.round(rect(words.x - 1.0, words.y + 5.0, long + 2.0, 18.0), 3.0, Ink::hex(0x0A84FF).alpha(0.35));
            }
            let text = self.search.clone();
            c.text(&text, words, BODY, t.ink, Align::Left);
            let (x, y) = (search.right() - 14.0, search.y + 14.0);
            c.circle(x, y, 6.5, t.dim);
            c.strokes(&[(x - 2.2, y - 2.2), (x + 2.2, y + 2.2)], 1.3, t.card);
            c.strokes(&[(x + 2.2, y - 2.2), (x - 2.2, y + 2.2)], 1.3, t.card);
            self.hits.push((rect(x - 10.0, y - 12.0, 22.0, 24.0), Hit::ClearSearch));
        }
        if self.searching && self.active && !self.all_marked {
            let x = words.x + if self.search.is_empty() { 0.0 } else { c.width(&self.search, BODY).min(words.w) + 0.5 };
            c.fill(rect(x, words.y + 6.0, 1.2, 16.0), Ink::hex(0x0A84FF));
        }
    }

    /// A button of the toolbar: it only shows its shape when the pointer is on it, as on a Mac.
    fn tool(&mut self, c: &Canvas, r: Rect, hit: Hit, can: bool, on: bool) {
        let t = self.theme();
        let held = can && self.pressed.as_ref() == Some(&hit);
        let warm = self.warm(if hit == Hit::Stop { "tool stop" } else { "tool side" }, can && self.hovered(r));
        let strong = (if on { 0.7 } else { 0.0f32 }).max(warm) + if held { 0.8 } else { 0.0 };
        if strong > 0.0 {
            c.round(r.inset(3.0), 11.0, t.button.alpha(t.button.3 * strong));
        }
        if can {
            self.hits.push((r, hit));
        }
    }

    /// A row of choices of which one is on. What marks it slides to the next one.
    fn choice(&mut self, c: &mut Canvas, key: &str, r: Rect, items: &[(&str, bool, Hit)]) {
        let t = self.theme();
        c.round(r, r.h / 2.0, t.field);
        let each = (r.w - 4.0) / items.len() as f32;
        let on = items.iter().position(|(_, on, _)| *on).unwrap_or(0) as f32;
        let at = self.go(key, on, Feel::Snug, 0.004).clamp(-0.02, items.len() as f32 - 0.98);
        let thumb = rect(r.x + 2.0 + at * each, r.y + 2.0, each, r.h - 4.0);
        c.shadow(thumb, thumb.h / 2.0, 4.0, 0.07);
        c.round(thumb, thumb.h / 2.0, t.thumb);
        for (i, (name, on, hit)) in items.iter().enumerate() {
            let place = rect(r.x + 2.0 + i as f32 * each, r.y, each, r.h);
            let font = if r.h < 26.0 { if *on { SMALL_HEAD } else { SMALL } } else if *on { HEAD } else { BODY };
            c.text(name, place, font, t.ink, Align::Middle);
            self.hits.push((place, hit.clone()));
        }
    }

    // ---- the upper card: how much there is, who has it, and how that went ----

    /// Returns where it ends.
    #[allow(clippy::too_many_arguments)]
    fn paint_top(&mut self, c: &mut Canvas, world: &World, main: Rect, h: f32, over: Option<Hit>, now: i64, moving: &mut bool) -> f32 {
        let t = self.theme();
        let (shares, whole) = self.shares(world);
        let r = rect(main.x + INSIDE, main.y + 12.0, main.w - 2.0 * INSIDE, 0.0);

        // Which colour is what, over as many lines as it needs. It decides how tall the card is.
        let mut names: Vec<(Rect, f32, String)> = Vec::new();
        let (mut x, mut row) = (0.0, 0.0);
        for s in &shares {
            let value = if s.closed { "closed".into() } else { self.amount(s.value) };
            let name = c.width(&s.name, SMALL);
            let wide = 13.0 + name + 5.0 + c.width(&value, SMALL) + 16.0;
            if x + wide - 16.0 > r.w && x > 0.0 {
                (x, row) = (0.0, row + 1.0);
            }
            names.push((rect(x, row * 18.0, wide - 8.0, 18.0), name, value));
            x += wide;
        }
        // The latest things that happened, as many as fit on one line. A low window has no room.
        let mut chips: Vec<(f32, &Event, String)> = Vec::new();
        let mut room = r.w;
        for e in world.events.iter().rev().take(if h < 520.0 { 0 } else { 6 }) {
            let time = words::clock(e.at);
            let wide = c.width(&time, SMALL) + c.width(&e.short, SMALL) + 40.0;
            if wide > room {
                break;
            }
            room -= wide + 6.0;
            chips.push((wide, e, time));
        }
        let tall = (h * 0.18).clamp(64.0, 170.0);
        let bar = rect(r.x, r.y + 44.0, r.w, 14.0);
        let legend = bar.bottom() + 9.0;
        let graph = legend + (row + 1.0) * 18.0 + 8.0;
        let under = graph + tall + 4.0;
        let end = under + 16.0 + if chips.is_empty() { 10.0 } else { 7.0 + 24.0 + 13.0 };
        self.surface(c, Rect { h: end - main.y, ..main }, CORNER, 9.0);

        // The number that matters.
        let used: f32 = shares.iter().map(|s| s.value).sum();
        let (large, after) = match self.view {
            View::Memory => (format!("{} free", words::memory((whole - used).max(0.0) as u64)), format!("of {}", words::memory(whole as u64))),
            View::Processor => (format!("{} in use", words::percent(used)), String::new()),
        };
        let spans = rect(r.right() - 174.0, r.y + 5.0, 174.0, 24.0);
        let wide = c.width(&large, LARGE);
        c.text(&large, rect(r.x, r.y, wide + 4.0, 36.0), LARGE, t.ink, Align::Left);
        let mut x = r.x + wide + 9.0;
        // On the way back to now a narrow window needs the room.
        if !after.is_empty() && (self.past.is_none() || r.w >= 560.0) {
            c.text(&after, rect(x, r.y + 8.0, 90.0, 24.0), BODY, t.dim, Align::Left);
            x += c.width(&after, BODY) + 14.0;
        }
        if let Some(at) = self.past {
            let label = format!("at {}", words::clock(at));
            let long = c.width(&label, HEAD);
            if x + long < spans.x - 6.0 {
                c.text(&label, rect(x, r.y + 8.0, long + 2.0, 24.0), HEAD, t.ink, Align::Left);
            }
            x += long + 12.0;
            let button = rect(x, r.y + 7.0, 100.0, 24.0);
            if button.right() < spans.x - 6.0 {
                self.button(c, button, "Back to now", Hit::Now, true, true);
            }
        }
        let choices: Vec<(&str, bool, Hit)> = SPANS.iter().map(|(n, name)| (*name, self.span == *n, Hit::Span(*n))).collect();
        self.choice(c, "spans", spans, &choices);

        // One app stands out if it is picked or the pointer is on it. The others step back.
        let picked = self.picked.clone().filter(|_| self.event.is_none());
        let shown = |id: &String| shares.iter().any(|s| s.id == *id);
        let front = match over {
            Some(Hit::Part(id)) if self.question.is_none() => Some(id),
            _ => picked,
        }
        .filter(shown);
        for s in &shares {
            let to = if front.as_ref().is_none_or(|f| *f == s.id) { 1.0 } else { 0.0 };
            let v = self.go(&format!("lit {}", s.id), to, Feel::Calm, 0.01);
            self.lit.insert(s.id.clone(), v.clamp(0.0, 1.0));
        }
        self.lit.retain(|id, _| shares.iter().any(|s| s.id == *id));

        // The bar. Its parts grow and shrink softly.
        c.round(bar, 7.0, t.track);
        let mut x = bar.x;
        for s in &shares {
            let want = (s.value / whole).clamp(0.0, 1.0);
            let start = if self.motion { 0.0 } else { want };
            let share = self.shares.entry(s.id.clone()).or_insert(start);
            // The small changes of every second just happen. Only a real change is shown as one.
            let near = if (*share - want).abs() * bar.w < 5.0 && !self.gliding.contains(&s.id) { 1.0 } else { 0.0008 };
            ease(share, want, self.passed, self.motion, near, moving);
            let wide = *share * bar.w;
            if self.shares[&s.id] == want { self.gliding.remove(&s.id); } else { self.gliding.insert(s.id.clone()); }
            if wide >= 0.75 {
                let gap = if wide > 4.0 { 1.5 } else { 0.0 };
                // Each part is cut out of the whole rounded bar, so only its ends are round.
                c.clip(rect(x, bar.y, wide - gap, bar.h));
                let ink = self.band(&s.id);
                c.round_shaded(bar, 7.0, ink.toward(WHITE, if self.dark { 0.10 } else { 0.18 }), ink);
                c.unclip();
                self.hits.push((rect(x, bar.y - 3.0, wide, bar.h + 6.0), Hit::Part(s.id.clone())));
            }
            x += wide;
        }
        self.shares.retain(|id, _| shares.iter().any(|s| s.id == *id));
        self.gliding.retain(|id| shares.iter().any(|s| s.id == *id));

        for (s, (place, name, value)) in shares.iter().zip(&names) {
            let (x, y) = (r.x + place.x, legend + place.y);
            let strong = 0.65 + 0.35 * self.lit[&s.id];
            c.circle(x + 4.0, y + 9.0, 4.0, self.colour(&s.id).alpha(strong));
            let font = if front.as_deref() == Some(&s.id) { t.ink } else { t.ink.alpha(t.ink.3 * strong.max(0.78)) };
            c.text(&s.name, rect(x + 13.0, y, name + 2.0, 18.0), SMALL, font, Align::Left);
            c.text(value, rect(x + 18.0 + name, y, place.w, 18.0), SMALL, t.dim, Align::Left);
            self.hits.push((rect(x - 4.0, y, place.w, 18.0), Hit::Part(s.id.clone())));
        }

        self.graph = c.snap(rect(r.x, graph, r.w, tall));
        self.paint_graph(c, world, now);
        self.hits.push((self.graph, Hit::Graph));

        let from = SPANS.iter().find(|(n, _)| *n == self.span).map_or("", |(_, name)| name);
        let line = rect(r.x, under, r.w, 16.0);
        c.text(&format!("{from} ago"), line, SMALL, t.dim, Align::Left);
        c.text(if self.past.is_some() { "" } else { "Now" }, line, SMALL, t.dim, Align::Right);
        if self.past.is_some() {
            c.text("Drag along the graph to look back", line, SMALL, t.dim, Align::Middle);
        } else if self.hovered(self.graph) {
            c.text("Click to look back", line, SMALL, t.dim, Align::Middle);
        }

        let (mut x, y) = (r.x, under + 23.0);
        for (wide, e, time) in chips.into_iter().rev() {
            let chip = rect(x, y, wide, 24.0);
            let on = self.event == Some(e.at);
            let warm = self.warm(&format!("chip {}", e.at), self.hovered(chip));
            c.round(chip, 12.0, if on { t.picked } else { t.button.alpha(t.button.3 * (0.8 + 0.8 * warm)) });
            let (first, second) = if on { (WHITE.alpha(0.85), WHITE) } else { (t.dim, if e.kind == What::Low { t.red } else { t.ink }) };
            let dot = match e.kind {
                _ if on => WHITE,
                What::Low => t.red,
                What::Flash => t.warn,
                _ => t.dim,
            };
            c.circle(x + 12.0, y + 12.0, 2.5, dot);
            let long = c.width(&time, SMALL);
            c.text(&time, rect(x + 20.0, y, long + 2.0, 24.0), SMALL, first, Align::Left);
            c.text(&e.short, rect(x + 27.0 + long, y, wide - long - 30.0, 24.0), SMALL, second, Align::Left);
            self.hits.push((chip, Hit::Event(e.at)));
            x += wide + 6.0;
        }
        end
    }

    /// The colour of an app in the bar and the graph: paler while another one stands out. The greys
    /// are pale already, and how full it is must stay plain to see.
    fn band(&self, id: &str) -> Ink {
        let (t, ink) = (self.theme(), self.colour(id));
        let most = if id == "windows" || id == REST { 0.22 } else { 0.45 };
        ink.toward(t.card, most * (1.0 - self.lit.get(id).copied().unwrap_or(1.0)))
    }

    // ---- the graph ----

    /// The newest point that is drawn, and by how many points the picture is moved to the right.
    /// The newest one comes in from there, so that the line glides instead of jumping.
    pub(super) fn edge(&self, world: &World) -> (usize, f32) {
        let newest = world.points.len().saturating_sub(1);
        // The newest one is the last, also if the clock was set back since the others.
        let end = if !self.still() && self.lag == 0 { newest } else { world.points.partition_point(|p| p.at <= self.present).saturating_sub(1) };
        if !self.motion {
            return (end, 0.0);
        }
        let at = world.points.get(end).map_or(self.present, |p| p.at);
        let late = 1.0 - ((self.present - at) as f32 / SECOND as f32).clamp(0.0, 1.0);
        // How a soft line leaves a point depends on the next one. So it waits outside until that is known.
        let late = late + self.is_soft() as u8 as f32;
        // The moment that is looked at doesn't wait outside.
        (end, self.past.map_or(late, |at| late.min(end.saturating_sub(world.index_at(at)) as f32)))
    }

    fn apart(&self) -> f32 {
        self.graph.w / (self.span - 1) as f32
    }

    /// Whether the points are far enough apart for a curve to be seen.
    fn is_soft(&self) -> bool {
        self.apart() >= 2.5
    }

    /// The graph alone: this is what is drawn again and again while it glides.
    pub fn paint_graph(&mut self, c: &mut Canvas, world: &World, now: i64) {
        let t = self.theme();
        let r = self.graph;
        if r.w < 10.0 {
            return;
        }
        if !self.still() {
            self.present = now - self.lag;
        }
        // First the card it lies on: what is drawn over itself must begin with nothing.
        self.paint_ground(c, r);
        c.clip(r);
        let step = self.apart();
        let (end, late) = self.edge(world);
        if world.points.len() > 1 {
            let key = (world.points.get(end).map_or(0, |p| p.at), self.view, self.span, [r.x, r.y, r.w, r.h, self.reach].map(|v| (v * 8.0) as i32), self.top.clone());
            if self.shapes.as_ref().is_none_or(|s| s.key != key) {
                self.shapes = Some(Shapes { bands: self.make_bands(c, world, end, step), key });
                self.drawing = None;
            }
            // Nothing in it changes until the next point comes: then a picture of it is enough. It
            // reaches as far to the left as it is moved to the right.
            let settled = self.motion && self.rise == 1.0 && self.lit.values().all(|v| *v == 0.0 || *v == 1.0);
            let wide = c.snap(rect(r.x - 2.0 * step - 1.0, r.y, r.w + 2.0 * step + 1.0, r.h));
            if settled {
                let mut lit: Vec<String> = self.lit.iter().filter(|(_, v)| **v == 1.0).map(|(id, _)| id.clone()).collect();
                lit.sort();
                if self.drawing.as_ref().is_none_or(|d| d.canvas != c.number || d.dark != self.dark || d.lit != lit) {
                    let made = c.picture(wide, |c| {
                        self.paint_ground(c, wide);
                        self.paint_bands(c);
                    });
                    self.drawing = made.map(|picture| Still { canvas: c.number, dark: self.dark, lit, picture });
                }
            }
            match self.drawing.as_ref().filter(|_| settled) {
                Some(d) => c.show(&d.picture, Rect { x: wide.x + late * step, ..wide }),
                None => {
                    c.place(late * step, r.bottom() * (1.0 - self.rise), self.rise);
                    self.paint_bands(c);
                    c.shift(0.0, 0.0);
                }
            }
        }
        if self.view == View::Processor {
            c.text(&words::percent(self.reach), rect(r.x + 9.0, r.y + 4.0, 60.0, 15.0), SMALL, t.dim, Align::Left);
        }
        let x_of = |at: i64| {
            let i = world.points.partition_point(|p| p.at < at) as f32;
            r.right() - (end as f32 - i) * step + late * step
        };
        for e in &world.events {
            let x = x_of(e.at);
            if x >= r.x && x <= r.right() {
                let on = self.event == Some(e.at);
                let ink = if e.kind == What::Low { t.red } else { t.ink };
                c.fill(rect(x - 0.5, r.y, 1.0, r.h), ink.alpha(if on { 0.6 } else { 0.22 }));
                // While it is the shown moment, what was measured stands there.
                if !on {
                    c.circle(x, r.y + 9.0, 4.5, t.card);
                    c.circle(x, r.y + 9.0, 3.0, ink);
                }
            }
        }
        let past = self.past.map(|at| (x_of(at), at));
        let hover = self.mouse.filter(|(x, y)| past.is_none() && self.question.is_none() && r.has(*x, *y)).and_then(|(x, _)| Some((x, self.moment(world, x)?)));
        if let Some((x, at)) = past.or(hover) {
            c.fill(rect(x - if past.is_some() { 1.0 } else { 0.5 }, r.y, if past.is_some() { 2.0 } else { 1.0 }, r.h), t.ink.alpha(if past.is_some() { 0.85 } else { 0.45 }));
            if let Some(p) = world.points.get(world.index_at(at)) {
                self.bubble(c, world, r, x, p);
            }
        }
        c.unclip();
        c.corners(r, 9.0, 3.0, t.card);
    }

    /// What the bands stand on, with lines at a quarter, a half and three quarters.
    fn paint_ground(&self, c: &Canvas, r: Rect) {
        let t = self.theme();
        c.fill(r, t.card);
        c.fill(r, t.track);
        for part in 1..4 {
            c.fill(rect(r.x, (r.y + r.h * part as f32 / 4.0).round(), r.w, 1.0), t.ink.alpha(if part == 2 { 0.09 } else { 0.05 }));
        }
    }

    fn paint_bands(&self, c: &Canvas) {
        let (t, r) = (self.theme(), self.graph);
        for (id, area, edge) in self.shapes.iter().flat_map(|s| &s.bands) {
            let ink = self.band(id);
            c.fill_path_shaded(area, ink.toward(WHITE, if self.dark { 0.06 } else { 0.16 }), ink, (r.y, r.bottom()));
            c.stroke(edge, 1.2, t.card);
        }
    }

    /// What was measured at a moment, beside the line that marks it.
    fn bubble(&self, c: &mut Canvas, world: &World, r: Rect, x: f32, p: &crate::model::Point) {
        let t = self.theme();
        let (share, what) = match self.view {
            View::Memory => (1.0 - p.free / world.total.max(1) as f32, format!("{} free", words::memory(p.free as u64))),
            View::Processor => (p.cpu / self.reach, format!("{} in use", words::percent(p.cpu))),
        };
        let y = (r.bottom() - share.clamp(0.0, 1.0) * r.h * self.rise).clamp(r.y + 6.0, r.bottom() - 6.0);
        c.circle(x, y, 5.0, t.sheet);
        c.circle(x, y, 3.2, t.link);
        let time = words::clock(p.at);
        let wide = c.width(&what, SMALL_HEAD).max(c.width(&time, SMALL)) + 20.0;
        let left = if x + 12.0 + wide > r.right() - 6.0 { x - 12.0 - wide } else { x + 12.0 };
        let b = rect(left, (y - 46.0).clamp(r.y + 6.0, r.bottom() - 44.0), wide, 38.0);
        c.shadow(b, 9.0, 6.0, 0.09);
        c.round(b, 9.0, t.sheet);
        c.outline(b, 9.0, 1.0, t.edge);
        c.text(&what, rect(b.x + 10.0, b.y + 4.0, wide, 16.0), SMALL_HEAD, t.ink, Align::Left);
        c.text(&time, rect(b.x + 10.0, b.y + 18.0, wide, 16.0), SMALL, t.dim, Align::Left);
    }

    /// The shapes from the highest to the lowest. Each one reaches down to the ground and is covered
    /// by the next, so nothing shines through between two of them.
    fn make_bands(&self, c: &Canvas, world: &World, end: usize, step: f32) -> Vec<(String, ID2D1PathGeometry, ID2D1PathGeometry)> {
        let r = self.graph;
        // Not more points than there are pixels.
        let every = (0.75 / step).ceil().max(1.0) as usize;
        let from = end.saturating_sub(self.span + every + 2);
        let picks: Vec<usize> = (from..=end).rev().step_by(every).collect::<Vec<_>>().into_iter().rev().collect();
        if picks.len() < 2 {
            return Vec::new();
        }
        let whole = self.whole(world);
        let mut high = vec![0.0f32; picks.len()];
        let mut bands = Vec::new();
        let soft = self.is_soft();
        for id in ["windows", REST].into_iter().chain(self.top.iter().rev().map(String::as_str)) {
            let track = world.tracks.get(id);
            let mut any = false;
            let mut points: Vec<(f32, f32)> = Vec::with_capacity(picks.len() + 2);
            for (high, i) in high.iter_mut().zip(&picks) {
                let value = if id == REST {
                    let named: f32 = self.top.iter().map(String::as_str).chain(["windows"]).filter_map(|id| world.tracks.get(id)).map(|t| self.at(t, *i)).sum();
                    let used = if self.view == View::Memory { world.total as f32 - world.points[*i].free } else { world.points[*i].cpu };
                    (used - named).max(0.0)
                } else {
                    track.map_or(0.0, |t| self.at(t, *i))
                };
                any |= value > 0.0;
                *high = (*high + value / whole).min(1.0);
                points.push((r.right() - (end - i) as f32 * step, r.bottom() - *high * r.h));
            }
            if !any {
                continue;
            }
            let made = if soft {
                c.curve(&points, Some(r.bottom())).zip(c.curve(&points, None))
            } else {
                let edge = c.path(&points, false);
                let (first, last) = (points[0].0, points[points.len() - 1].0);
                points.extend([(last, r.bottom()), (first, r.bottom())]);
                c.path(&points, true).zip(edge)
            };
            bands.extend(made.map(|(area, edge)| (id.to_string(), area, edge)));
        }
        bands.reverse();
        bands
    }

    fn at(&self, track: &crate::model::Track, i: usize) -> f32 {
        if self.view == View::Memory { &track.memory } else { &track.cpu }.get(i).copied().unwrap_or(0.0)
    }

    // ---- the list ----

    fn paint_list(&mut self, c: &mut Canvas, world: &World, card: Rect, moving: &mut bool) {
        let t = self.theme();
        self.surface(c, card, CORNER, 9.0);
        let right = card.right() - INSIDE;
        let (memory, processor) = (rect(right - 78.0, card.y, 78.0, HEADS), rect(right - 160.0, card.y, 76.0, HEADS));
        let graphs = card.w >= 600.0;
        let wide = (card.w * 0.14).clamp(90.0, 200.0);
        let spark = rect(processor.x - wide - 12.0, card.y, wide, HEADS);
        let names = if graphs { spark.x } else { processor.x };
        c.text("App", rect(card.x + INSIDE + 54.0, card.y, 100.0, HEADS), SMALL, t.dim, Align::Left);
        if graphs {
            c.text(if self.view == View::Memory { "Memory over time" } else { "Processor over time" }, Rect { w: spark.w + 12.0, ..spark }, SMALL, t.dim, Align::Left);
        }
        for (place, name, sort) in [(processor, "Processor", View::Processor), (memory, "Memory", View::Memory)] {
            let on = self.sort == sort;
            c.text(name, Rect { w: place.w - 12.0, ..place }, if on { SMALL_HEAD } else { SMALL }, if on { t.ink } else { t.dim }, Align::Right);
            if on {
                let (x, y) = (place.right() - 5.0, place.y + HEADS / 2.0);
                c.strokes(&[(x - 3.0, y - 1.5), (x, y + 1.5), (x + 3.0, y - 1.5)], 1.2, t.ink);
            }
            self.hits.push((place, Hit::Sort(sort)));
        }
        c.fill(rect(card.x + 1.0, card.y + HEADS, card.w - 2.0, 1.0), t.line);
        self.list = rect(card.x + 1.0, card.y + HEADS + 1.0, card.w - 2.0, (card.h - HEADS - 2.0).max(0.0));
        let list = self.list;
        let lines = self.lines(world);
        let height = |l: &Line| if l.part { PART } else { ROW };
        self.list_height = lines.iter().map(height).sum::<f32>() + 12.0;
        let most = (self.list_height - list.h).max(0.0);
        self.scroll_to = self.scroll_to.clamp(0.0, most);
        ease(&mut self.scroll, self.scroll_to, self.passed * 1.6, self.motion, 0.3, moving);

        c.clip(list);
        // Where the mark was before the list changed, to let it slide from there.
        let before = self.marked.as_ref().and_then(|id| self.places.get(id).copied());
        let first = self.places.is_empty();
        let mut top = 6.0;
        let mut later = Vec::new();
        for l in &lines {
            let h = height(l);
            // A line that is new comes up where it belongs. One that was there slides to its new place.
            if !self.places.contains_key(&l.id) {
                self.places.insert(l.id.clone(), if first || !self.motion { top } else { top - 8.0 });
                if !first && self.motion {
                    self.begin(&format!("new {}", l.id), 0.0);
                }
            }
            let y = self.places.get_mut(&l.id).unwrap();
            if (*y - top).abs() > list.h {
                *y = top;
            }
            ease(y, top, self.passed, self.motion, 0.3, moving);
            later.push((rect(list.x, list.y + *y - self.scroll, list.w, h), l));
            top += h;
        }
        self.places.retain(|id, _| lines.iter().any(|l| l.id == *id));

        // The mark of the picked line lies under all of them and slides from one to the next.
        let picked = self.picked.clone().filter(|id| self.event.is_none() && lines.iter().any(|l| l.id == *id));
        let place = picked.as_ref().and_then(|id| later.iter().find(|(_, l)| l.id == *id)).map(|(r, _)| *r);
        if picked != self.marked {
            if let (Some(now), Some(was)) = (picked.as_ref().and_then(|id| self.places.get(id)).copied(), before) {
                let off = self.springs.get("mark").map_or(0.0, |s| s.at);
                // From far away it only comes the last bit.
                self.begin("mark", (was + off - now).clamp(-3.0 * ROW, 3.0 * ROW));
            }
            self.marked = picked;
        }
        let off = self.go("mark", 0.0, Feel::Calm, 0.2);
        let shown = self.warm("marked", place.is_some());
        let strong = self.active && !self.searching;
        let mark = place.map(|r| rect(r.x + 7.0, r.y + off + 1.0, r.w - 14.0, r.h - 2.0));
        if let Some(m) = mark {
            if strong {
                c.round_shaded(m, 10.0, t.picked.toward(WHITE, 0.08).alpha(shown), t.picked.alpha(shown));
            } else {
                c.round(m, 10.0, t.picked_behind.alpha(t.picked_behind.3 * shown));
            }
        }

        for (place, l) in later {
            if place.bottom() < list.y || place.y > list.bottom() {
                continue;
            }
            // Only what can be seen can be clicked.
            let seen = rect(place.x, place.y.max(list.y), place.w, place.bottom().min(list.bottom()) - place.y.max(list.y));
            let come = format!("new {}", l.id);
            let coming = if self.springs.contains_key(&come) { self.go(&come, 1.0, Feel::Calm, 0.01) } else { 1.0 };
            let look = if l.part {
                Look { marked: 0.0, warm: 0.0, turned: 0.0 }
            } else {
                Look {
                    marked: mark.filter(|_| strong).map_or(0.0, |m| (1.0 - (m.y - 1.0 - place.y).abs() / place.h).max(0.0) * shown),
                    warm: self.warm(&format!("row {}", l.id), self.hovered(seen)),
                    turned: self.go(&format!("turn {}", l.id), (self.open.contains(&l.id) && self.past.is_none() || l.id == SMALLS && self.open.contains(SMALLS)) as u8 as f32, Feel::Lively, 0.01),
                }
            };
            c.strength(coming);
            self.paint_line(c, world, place, l, look, names, graphs.then_some(spark), processor, memory);
            c.strength(1.0);
            if !l.part {
                self.hits.push((seen, Hit::Row(l.id.clone())));
                self.hits.push((Rect { w: INSIDE + 16.0 + l.depth as f32 * 18.0, ..seen }, Hit::Arrow(l.id.clone())));
            }
        }
        if lines.is_empty() {
            let text = if world.groups.is_empty() { "Looking at this PC\u{2026}" } else { "Nothing matches your search" };
            c.text(text, rect(list.x, list.y + 24.0, list.w, 24.0), BODY, t.dim, Align::Middle);
        }
        // There is more in this direction: the lines fade out.
        let below = ((most - self.scroll) / 24.0).clamp(0.0, 1.0);
        if below > 0.0 {
            // Its corners are the card's, or it would stand out of them.
            c.round_shaded(rect(list.x, list.bottom() - 28.0, list.w, 28.0), CORNER - 1.0, t.card.alpha(0.0), t.card.alpha(below));
        }
        let bar = self.warm("scroll", most > 1.0 && self.hovered(list));
        if bar > 0.0 && most > 1.0 {
            let long = (list.h * list.h / self.list_height).max(28.0);
            let y = list.y + 3.0 + (list.h - 10.0 - long) * (self.scroll / most).clamp(0.0, 1.0);
            c.round(rect(list.right() - 8.0, y, 5.0, long), 2.5, t.ink.alpha(0.28 * bar));
        }
        c.unclip();
        self.shown = lines;
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_line(&self, c: &mut Canvas, world: &World, place: Rect, l: &Line, look: Look, names: f32, spark: Option<Rect>, processor: Rect, memory: Rect) {
        let t = self.theme();
        if look.warm > 0.0 {
            c.round(rect(place.x + 7.0, place.y + 1.0, place.w - 14.0, place.h - 2.0), 10.0, t.hover.alpha(t.hover.3 * look.warm * (1.0 - look.marked)));
        }
        let (ink, dim) = (t.ink.toward(WHITE, look.marked), t.dim.toward(WHITE.alpha(0.82), look.marked));
        let x = place.x - 1.0 + INSIDE + l.depth as f32 * 18.0;
        let number = |c: &mut Canvas, place_x: Rect, text: String, ink: Ink, font: Font| c.text(&text, Rect { y: place.y, h: place.h, w: place_x.w - 12.0, ..place_x }, font, ink, Align::Right);
        if l.part {
            let wide = c.width(&l.name, SMALL).min((names - x - 66.0).max(20.0));
            c.text(&l.name, rect(x + 36.0, place.y, wide + 2.0, place.h), SMALL, ink, Align::Left);
            c.text(&l.about, rect(x + 46.0 + wide, place.y, (names - x - 58.0 - wide).max(0.0), place.h), SMALL, dim, Align::Left);
            number(c, processor, words::percent(l.cpu), dim, SMALL);
            number(c, memory, words::memory(l.memory as u64), dim, SMALL);
            return;
        }
        let middle = place.y + place.h / 2.0;
        if self.past.is_none() || l.id == SMALLS {
            let (sin, cos) = (look.turned * std::f32::consts::FRAC_PI_2).sin_cos();
            let points = [(-1.8, -3.6), (1.8, 0.0), (-1.8, 3.6)].map(|(a, b): (f32, f32)| (x + 5.0 + a * cos - b * sin, middle + a * sin + b * cos));
            c.strokes(&points, 1.5, dim);
        }
        self.tile(c, world, &l.id, &l.name, rect(x + 17.0, middle - 15.0, 30.0, 30.0));
        // On the corner of its icon: whether it can be closed. Nothing can be in the past.
        if self.past.is_none() && let Some(g) = world.groups.iter().find(|g| g.id == l.id) {
            let (bx, by) = (x + 43.5, middle + 10.5);
            c.circle(bx, by, 7.0, t.card.toward(t.picked, look.marked));
            self.paint_safe(c, bx, by, 5.5, g.safe);
        }
        let text = rect(x + 54.0, place.y, (names - x - 64.0).max(0.0), place.h);
        c.text(&l.name, Rect { y: place.y + 5.0, h: 17.0, ..text }, BODY, ink, Align::Left);
        c.text(&l.about, Rect { y: place.y + 21.0, h: 15.0, ..text }, SMALL, dim, Align::Left);
        if let Some(s) = spark && let Some(track) = world.tracks.get(&l.id) {
            let ink = match self.colours.get(&l.id) {
                Some(k) => t.colours[*k],
                None => t.dim.alpha(0.42),
            };
            let whole = if self.view == View::Memory { world.total as f32 / 4.0 } else { 50.0 };
            self.wave(c, world, track, rect(s.x, place.y + 9.0, s.w, place.h - 18.0), whole, ink.toward(WHITE.alpha(0.95), look.marked));
        }
        let by_memory = self.sort == View::Memory;
        number(c, processor, words::percent(l.cpu), if by_memory { dim } else { ink }, if by_memory { BODY } else { HEAD });
        number(c, memory, words::memory(l.memory as u64), if by_memory { ink } else { dim }, if by_memory { HEAD } else { BODY });
    }

    /// What one app used over the shown time: a line, and a breath of its colour under it.
    /// `whole` is what reaches to the top.
    fn wave(&self, c: &Canvas, world: &World, track: &crate::model::Track, r: Rect, whole: f32, ink: Ink) {
        let end = if self.still() { self.edge(world).0 } else { world.points.len().saturating_sub(1) };
        let parts = 32usize;
        let mut points = Vec::with_capacity(parts + 1);
        for k in 0..=parts {
            let back = (parts - k) * (self.span - 1) / parts;
            // Before anything was measured there is nothing to say. A zero would look like a start.
            if back > end {
                continue;
            }
            let value = (0..(self.span / parts).max(1)).filter_map(|n| (back + n <= end).then(|| self.at(track, end - back - n))).fold(0.0, f32::max);
            // Small values still show as a line above the ground.
            let high = if value > 0.0 { (value / whole).min(1.0).sqrt().max(0.05) } else { 0.0 };
            points.push((r.x + r.w * k as f32 / parts as f32, r.bottom() - 1.0 - high * (r.h - 2.0)));
        }
        if let Some(area) = c.curve(&points, Some(r.bottom())) {
            c.fill_path_shaded(&area, ink.alpha(ink.3 * 0.30), ink.alpha(0.0), (r.y, r.bottom()));
        }
        if let Some(line) = c.curve(&points, None) {
            c.stroke(&line, 1.6, ink);
        }
    }

    /// Whether something can be closed: green, yellow or red. Each has a sign of its own, so the
    /// colour isn't the only way to tell them apart.
    fn paint_safe(&self, c: &Canvas, x: f32, y: f32, radius: f32, safe: Safe) {
        let u = radius / 8.0;
        let bold = (1.7 * u).max(1.15);
        let (ink, sign) = match safe {
            Safe::Yes => (Ink::hex(0x2FB350), WHITE),
            Safe::Careful => (Ink::hex(0xFFC71F), Ink::hex(0x3A2A00)),
            Safe::Never => (Ink::hex(0xEC4438), WHITE),
        };
        c.circle(x, y, radius, ink);
        match safe {
            Safe::Yes => c.strokes(&[(x - 3.4 * u, y + 0.3 * u), (x - 0.9 * u, y + 2.8 * u), (x + 3.6 * u, y - 2.6 * u)], bold, sign),
            Safe::Careful => {
                c.strokes(&[(x, y - 3.8 * u), (x, y + 0.8 * u)], bold, sign);
                c.circle(x, y + 3.8 * u, 0.65 * bold, sign);
            }
            Safe::Never => c.strokes(&[(x - 3.4 * u, y), (x + 3.4 * u, y)], bold, sign),
        }
    }

    /// An app's own icon, or a tile in the same shape for what has none.
    fn tile(&self, c: &mut Canvas, world: &World, id: &str, name: &str, r: Rect) {
        let t = self.theme();
        let round = r.w * 0.24;
        let (x, y, u) = (r.x + r.w / 2.0, r.y + r.h / 2.0, r.w / 24.0);
        let plain = |c: &Canvas, ink: Ink| c.round_shaded(r.inset(u), round, ink.toward(WHITE, 0.18), ink);
        if id == SMALLS {
            plain(c, Ink::hex(0xA6A6AE));
            for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
                c.circle(x + dx * u, y + dy * u, 2.0 * u, WHITE);
            }
        } else if id == "windows" {
            plain(c, Ink::hex(0x8E8E93));
            for (dx, dy) in [(-5.2, -5.2), (0.6, -5.2), (-5.2, 0.6), (0.6, 0.6)] {
                c.round(rect(x + dx * u, y + dy * u, 4.6 * u, 4.6 * u), 0.8 * u, WHITE);
            }
        } else if id.starts_with("work:") {
            plain(c, Ink::hex(0x34343A));
            c.strokes(&[(x - 5.0 * u, y - 4.0 * u), (x - 1.0 * u, y), (x - 5.0 * u, y + 4.0 * u)], 1.8 * u, WHITE);
            c.strokes(&[(x + 0.5 * u, y + 4.0 * u), (x + 5.0 * u, y + 4.0 * u)], 1.8 * u, WHITE);
        } else if !world.find(id).is_some_and(|g| c.icon(&g.icon, r.inset(u), 1.0)) {
            // In the colour it has in the graph, a little darker so that the letter can be read.
            plain(c, self.colours.get(id).map_or(Ink::hex(0x85858C), |k| t.colours[*k].toward(Ink::hex(0x303038), 0.22)));
            let first: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            c.text(&first, r, if r.w > 34.0 { TITLE } else { HEAD }, WHITE, Align::Middle);
        }
    }

    fn button(&mut self, c: &mut Canvas, r: Rect, name: &str, hit: Hit, main: bool, can: bool) {
        let t = self.theme();
        let held = can && self.pressed.as_ref() == Some(&hit);
        // Behind a question the pointer is on nothing, on its own buttons it is.
        let over = can && self.mouse.is_some_and(|(x, y)| r.has(x, y)) && (self.question.is_none() || matches!(hit, Hit::Yes | Hit::No));
        draw_button(c, t, r, name, main, can, over, held);
        if can {
            self.hits.push((r, hit));
        }
    }

    // ---- the card at the side ----

    fn paint_side(&mut self, c: &mut Canvas, world: &World, r: Rect, now: i64) {
        self.surface(c, r, CORNER, 9.0);
        // What it tells about changes: the new words come up softly.
        let about = match self.event {
            _ if self.storage => format!("place {}", self.store_picked.as_deref().unwrap_or_default()),
            Some(at) => format!("event {at}"),
            None => self.picked.clone().unwrap_or_default(),
        };
        if self.told.as_ref() != Some(&about) {
            if self.told.is_some() {
                self.begin("told", 0.4);
            }
            self.told = Some(about);
        }
        let told = self.go("told", 1.0, Feel::Calm, 0.01);
        c.strength(told);
        let r = Rect { y: r.y + 6.0 * (1.0 - told), ..r };
        if self.storage { self.paint_place(c, r) } else { self.paint_about(c, world, r, now) }
        c.strength(1.0);
    }

    fn paint_about(&mut self, c: &mut Canvas, world: &World, r: Rect, now: i64) {
        let t = self.theme();
        let (x, w) = (r.x + INSIDE, r.w - 2.0 * INSIDE);
        let mut y = r.y + INSIDE;
        let part = |c: &mut Canvas, y: &mut f32, name: &str, text: &str| {
            c.text(name, rect(x, *y, w, 15.0), SMALL, t.dim, Align::Left);
            *y += 17.0 + c.paragraph(text, x, *y + 16.0, w, BODY, t.ink) + 10.0;
        };
        if let Some(e) = self.event.and_then(|at| world.events.iter().find(|e| e.at == at)).cloned() {
            y += c.paragraph(&e.title, x, y, w, TITLE, t.ink) + 6.0;
            y += c.paragraph(&e.what, x, y, w, BODY, t.ink) + 14.0;
            part(c, &mut y, "When", &capital(&words::when(e.at, now)));
            if !e.by.is_empty() {
                part(c, &mut y, "Started by", &e.by);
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
            c.text("This PC", rect(x, y, w, 22.0), TITLE, t.ink, Align::Left);
            y += 34.0;
            // Now, or at the moment that is looked back at.
            let then = self.index(world).and_then(|i| world.points.get(i));
            let used = world.total.saturating_sub(then.map_or(world.free, |p| p.free as u64));
            let cpu = then.map_or(world.cpu, |p| p.cpu);
            let programs = then.map_or_else(|| words::count(world.groups.iter().map(|g| g.members.len()).sum(), "program"), |p| format!("at {}", words::clock(p.at)));
            let share = used as f32 / world.total.max(1) as f32;
            let half = w / 2.0;
            for (i, (name, share, says, under)) in [
                ("Memory", share, words::percent(share * 100.0), format!("{} used", words::memory(used))),
                ("Processor", cpu / 100.0, words::percent(cpu), programs),
            ]
            .into_iter()
            .enumerate()
            {
                let middle = x + half * (i as f32 + 0.5);
                let ink = if share > 0.86 { t.warn } else { t.colours[[0, 5][i]] };
                match self.springs.get_mut(name) {
                    // The small changes of every second just happen, or everything would move all the time.
                    Some(s) if s.speed == 0.0 && (s.at - share).abs() < 0.07 => s.at = share,
                    None if self.motion => self.begin(name, 0.0),
                    _ => {}
                }
                let at = self.go(name, share, Feel::Calm, 0.002);
                c.outline(rect(middle - 39.0, y, 78.0, 78.0), 39.0, 8.0, t.track);
                c.arc(middle, y + 39.0, 35.0, at.clamp(0.0, 1.0), 8.0, ink);
                c.text(&says, rect(middle - 39.0, y, 78.0, 78.0), TITLE, t.ink, Align::Middle);
                c.text(name, rect(middle - half / 2.0, y + 86.0, half, 17.0), HEAD, t.ink, Align::Middle);
                c.text(&under, rect(middle - half / 2.0, y + 103.0, half, 15.0), SMALL, t.dim, Align::Middle);
            }
            y += 134.0;
            y += c.paragraph("Click an app to see what it is and what started it. Its badge says whether you can close it:", x, y, w, BODY, t.dim) + 8.0;
            for (safe, says) in [(Safe::Yes, "Safe to close"), (Safe::Careful, "You can, but something stops or is lost"), (Safe::Never, "Leave it running")] {
                self.paint_safe(c, x + 6.0, y + 9.0, 5.5, safe);
                c.text(says, rect(x + 20.0, y, w - 20.0, 18.0), SMALL, t.ink, Align::Left);
                y += 20.0;
            }
            y += 12.0;
            self.paint_keep(c, rect(x, y, w, r.bottom() - y));
            return;
        };
        let live = world.groups.iter().any(|n| n.id == g.id);
        let g = g.clone();
        self.tile(c, world, &g.id, &g.name, rect(x - 1.8, y - 1.0, 44.0, 44.0));
        c.text(&g.name, rect(x + 51.0, y + 2.0, w - 51.0, 22.0), TITLE, t.ink, Align::Left);
        c.text(if live { &g.about } else { "Closed" }, rect(x + 51.0, y + 23.0, w - 51.0, 16.0), SMALL, t.dim, Align::Left);
        y += 54.0;
        y += c.paragraph(&g.what, x, y, w, BODY, t.ink) + 12.0;
        // What isn't there uses nothing and can't be closed.
        let there = live || self.past.is_some();

        let (memory, cpu) = match self.index(world) {
            Some(i) => world.tracks.get(&g.id).map_or((0.0, 0.0), |t| (t.memory.get(i).copied().unwrap_or(0.0), t.cpu.get(i).copied().unwrap_or(0.0))),
            None if live => (g.memory as f32, g.cpu),
            None => (0.0, 0.0),
        };
        let each = (w - 12.0) / 3.0;
        for (i, (name, value)) in [("Memory", words::memory(memory as u64)), ("Processor", words::percent(cpu)), ("Programs", g.members.len().to_string())].into_iter().enumerate().filter(|_| there) {
            let b = rect(x + i as f32 * (each + 6.0), y, each, 46.0);
            c.round(b, 10.0, t.field);
            c.text(&value, rect(b.x + 9.0, b.y + 6.0, b.w - 12.0, 18.0), HEAD, t.ink, Align::Left);
            c.text(name, rect(b.x + 9.0, b.y + 24.0, b.w - 12.0, 15.0), SMALL, t.dim, Align::Left);
        }
        y += if there { 58.0 } else { 0.0 };
        // Its own graph, as high as the most it used in the shown time. Only where there is room for all.
        let end = if self.still() { self.edge(world).0 + 1 } else { world.points.len() };
        let from = end.saturating_sub(self.span);
        let most = world.tracks.get(&g.id).map_or(0.0, |track| (from..end).map(|i| self.at(track, i)).fold(0.0, f32::max));
        if r.h > 560.0 && most > 0.0 && let Some(track) = world.tracks.get(&g.id) {
            let b = rect(x, y, w, 62.0);
            c.round(b, 10.0, t.field);
            let ink = self.colours.get(&g.id).map_or(t.dim, |k| t.colours[*k]);
            // The root in `wave` makes small things visible in the list. Here it only shapes the line.
            self.wave(c, world, track, rect(b.x + 8.0, b.y + 20.0, b.w - 16.0, b.h - 27.0), (most * 1.05).max(if self.view == View::Memory { 1048576.0 } else { 2.0 }), ink);
            c.text(&format!("Up to {} in {}", self.amount(most), SPANS.iter().find(|(n, _)| *n == self.span).map_or("", |(_, n)| n)), rect(b.x + 9.0, b.y + 4.0, b.w - 18.0, 15.0), SMALL, t.dim, Align::Left);
            y += 74.0;
        }
        part(c, &mut y, "Started by", &g.by);
        if !there {
            return;
        }
        let (word, ink) = match g.safe {
            Safe::Yes => ("Yes", t.good),
            Safe::Careful => ("Yes, at a cost", t.warn),
            Safe::Never => ("No", t.red),
        };
        c.text("Safe to close?", rect(x, y, w, 15.0), SMALL, t.dim, Align::Left);
        y += 18.0;
        self.paint_safe(c, x + 8.0, y + 9.0, 8.0, g.safe);
        c.text(word, rect(x + 22.0, y, w - 22.0, 18.0), HEAD, ink, Align::Left);
        y += 23.0 + c.paragraph(&g.why, x, y + 23.0, w, BODY, t.ink) + 12.0;

        let can = self.closable(world).is_some_and(|c| c.id == g.id);
        // At the bottom, or below the text if there is not enough room.
        let y_buttons = (r.bottom() - 14.0 - 30.0).max(y);
        let half = (w - 8.0) / 2.0;
        self.button(c, rect(x, y_buttons, half, 30.0), "Quit", Hit::Quit, false, can);
        self.button(c, rect(x + half + 8.0, y_buttons, half, 30.0), "Force Quit\u{2026}", Hit::Force, false, can);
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
        let text = "Goes on while this window is closed. Warns you when memory runs out, and asks before it quits something that wastes memory or the processor.";
        let y = r.y + 16.0;
        c.fill(rect(r.x, r.y, r.w, 1.0), t.line);
        c.text("Keep watching", rect(r.x, y, r.w - 50.0, 22.0), HEAD, t.ink, Align::Left);
        let switch = rect(r.right() - 38.0, y, 38.0, 22.0);
        let on = self.go("keep", self.keep as u8 as f32, Feel::Lively, 0.004);
        c.round(switch, 11.0, t.ink.alpha(if self.dark { 0.25 } else { 0.16 }).toward(t.accent, on.clamp(0.0, 1.0)));
        let knob = (switch.x + 11.0 + 16.0 * on, y + 11.0);
        c.circle(knob.0, knob.1 + 1.0, 9.0, Ink(0.0, 0.0, 0.0, 0.14));
        c.circle(knob.0, knob.1, 9.0, WHITE);
        let below = y + 27.0 + c.paragraph(text, r.x, y + 27.0, r.w, SMALL, t.dim) + 14.0;
        self.paint_choices(c, rect(r.x, below, r.w, r.bottom() - 12.0 - below));
        self.hits.push((Rect { y: y - 4.0, h: 30.0, ..r }, Hit::Keep));
    }

    /// What you chose in the small messages, each with a cross that takes it back.
    fn paint_choices(&mut self, c: &mut Canvas, r: Rect) {
        const TALL: f32 = 22.0;
        let t = self.theme();
        if self.choices.is_empty() || !self.keep || r.h < 18.0 + TALL {
            return;
        }
        // Only as many as fit. The others come when one of these is taken back.
        let fit = (((r.h - 18.0) / TALL) as usize).min(self.choices.len());
        let mut y = r.y + 18.0;
        c.text("Your choices", rect(r.x, r.y, r.w, 15.0), SMALL, t.dim, Align::Left);
        for (key, name, always) in self.choices.iter().take(fit).cloned().collect::<Vec<_>>() {
            let cross = rect(r.right() - 20.0, y + 1.0, 20.0, 20.0);
            let word = if always { "quits it" } else { "doesn\u{2019}t ask" };
            let wide = c.width(word, SMALL).ceil() + 2.0;
            c.text(&name, rect(r.x, y, r.w - 34.0 - wide, TALL), BODY, t.ink, Align::Left);
            c.text(word, rect(cross.x - 6.0 - wide, y, wide, TALL), SMALL, t.dim, Align::Right);
            if self.hovered(cross) {
                c.round(cross, 10.0, t.button);
            }
            let (x, m) = (cross.x + 10.0, cross.y + 10.0);
            c.line((x - 3.2, m - 3.2), (x + 3.2, m + 3.2), 1.4, t.dim);
            c.line((x - 3.2, m + 3.2), (x + 3.2, m - 3.2), 1.4, t.dim);
            self.hits.push((cross, Hit::Forget(key)));
            y += TALL;
        }
    }

    // ---- the question ----

    /// Comes to the front with a little swing, and goes away again after it was answered.
    fn paint_question(&mut self, c: &mut Canvas, world: &World, w: f32, h: f32) {
        let t = self.theme();
        let open = self.question.is_some();
        if open {
            if self.asked.is_none() {
                self.asked_at = Some(Instant::now());
                if self.motion {
                    self.begin("sheet", 0.0);
                }
            }
            self.asked = self.question.clone();
        }
        let Some(q) = self.asked.clone() else { return };
        let at = self.go("sheet", open as u8 as f32, if open { Feel::Lively } else { Feel::Calm }, 0.004);
        if !open && at <= 0.004 {
            self.asked = None;
            // One more picture, now without it.
            self.moves = self.motion;
            return;
        }
        let there = at.clamp(0.0, 1.0);
        // Also while it goes: a click must not reach what can hardly be seen yet.
        if open || there > 0.1 {
            self.hits.push((rect(0.0, 0.0, w, h), Hit::Shade));
        }
        c.fill(rect(0.0, 0.0, w, h), Ink(0.0, 0.0, 0.0, there * if self.dark { 0.48 } else { 0.24 }));
        let (wide, edge) = (280.0, 20.0);
        let inner = wide - 2.0 * edge;
        let (title, text) = (c.paragraph_height(&q.title, inner, HEAD), c.paragraph_height(&q.text, inner, BODY));
        let tall = 20.0 + 56.0 + 12.0 + title + 6.0 + text + 18.0 + 32.0 + 16.0;
        let r = rect(((w - wide) / 2.0).round(), ((h - tall) * 0.42).round(), wide, tall);
        c.strength(there);
        c.zoom(r.x + wide / 2.0, r.y + tall / 2.0, 0.9 + 0.1 * at);
        c.shadow(r, 20.0, 30.0, 0.05);
        c.round(r, 20.0, t.sheet);
        c.outline(r, 20.0, 1.0, t.edge);
        let name = world.find(&q.id).map_or(String::new(), |g| g.name.clone());
        let tile = rect(r.x + wide / 2.0 - 28.0, r.y + 20.0, 56.0, 56.0);
        if q.clean.is_empty() { self.tile(c, world, &q.id, &name, tile) } else { self.paint_clean_tile(c, &q, tile) }
        let (x, mut y) = (r.x + edge, r.y + 88.0);
        y += c.paragraph_at(&q.title, x, y, inner, HEAD, t.ink, Align::Middle) + 6.0;
        y += c.paragraph_at(&q.text, x, y, inner, BODY, t.dim, Align::Middle) + 18.0;
        let half = (inner - 8.0) / 2.0;
        let before = self.hits.len();
        // The safe answer is the one that Return gives.
        self.button(c, rect(x, y, half, 32.0), q.yes, Hit::Yes, false, true);
        self.button(c, rect(x + half + 8.0, y, half, 32.0), "Cancel", Hit::No, true, true);
        if !open {
            // It is answered already.
            self.hits.truncate(before);
        }
        c.zoom(0.0, 0.0, 1.0);
        c.strength(1.0);
    }
}
