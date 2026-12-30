//! The tab about the disk: what fills it, and what can go.

use super::*;
use crate::storage::{How, Place, Store};

/// The colours of the bar, after the green of what can be cleaned.
const HUES: [usize; 6] = [0, 2, 3, 6, 7, 8];

impl Ui {
    /// The places in the order they are shown.
    fn store_lines(&self) -> Vec<Place> {
        let wanted = self.search.trim().to_lowercase();
        self.store.places.iter().filter(|p| wanted.is_empty() || p.name.to_lowercase().contains(&wanted) || p.about.to_lowercase().contains(&wanted)).cloned().collect()
    }

    pub(super) fn paint_store(&mut self, c: &mut Canvas, main: Rect) {
        let bottom = self.store_top(c, main);
        self.store_list(c, rect(main.x, bottom + GAP, main.w, (main.bottom() - bottom - GAP).max(0.0)));
    }

    /// How full it is, and the button that cleans everything that is safe.
    fn store_top(&mut self, c: &mut Canvas, main: Rect) -> f32 {
        let t = self.theme();
        let r = rect(main.x + INSIDE, main.y + 12.0, main.w - 2.0 * INSIDE, 0.0);
        let s = std::mem::take(&mut self.store);
        let easy: u64 = s.easy().map(|p| p.bytes).sum();
        let mut parts: Vec<(String, u64, Ink)> = vec![("Can be cleaned".into(), easy, t.colours[5])];
        let mut big: Vec<&Place> = s.places.iter().filter(|p| p.id != "rest" && p.safe != Safe::Yes).collect();
        big.sort_by_key(|p| std::cmp::Reverse(p.bytes));
        parts.extend(big.iter().take(5).enumerate().map(|(i, p)| (p.name.clone(), p.bytes, t.colours[HUES[i]])));
        let other: u64 = big.iter().skip(5).map(|p| p.bytes).sum();
        if other > 0 {
            parts.push(("Everything else".into(), other, t.rest));
        }
        if let Some(p) = s.places.iter().find(|p| p.id == "rest") {
            parts.push((p.name.clone(), p.bytes, t.system));
        }
        // Where the names go decides how tall the card is.
        let mut names = Vec::new();
        let (mut x, mut row) = (0.0, 0.0);
        for (name, bytes, _) in &parts {
            let value = words::memory(*bytes);
            let long = c.width(name, SMALL);
            let wide = 13.0 + long + 5.0 + c.width(&value, SMALL) + 16.0;
            if x + wide - 16.0 > r.w && x > 0.0 {
                (x, row) = (0.0, row + 1.0);
            }
            names.push((x, row * 18.0, long, value));
            x += wide;
        }
        let bar = rect(r.x, r.y + 44.0, r.w, 14.0);
        let legend = bar.bottom() + 9.0;
        let line = legend + (row + 1.0) * 18.0 + 6.0;
        let end = line + 18.0 + 12.0;
        self.surface(c, Rect { h: end - main.y, ..main }, CORNER, 9.0);

        let large = format!("{} free", words::memory(s.free));
        let wide = c.width(&large, LARGE);
        c.text(&large, rect(r.x, r.y, wide + 4.0, 36.0), LARGE, t.ink, Align::Left);
        c.text(&format!("of {}", words::memory(s.total)), rect(r.x + wide + 9.0, r.y + 8.0, 90.0, 24.0), BODY, t.dim, Align::Left);
        let cleaning = s.places.iter().any(|p| p.cleaning);
        let name = if cleaning { "Cleaning\u{2026}".to_string() } else { format!("Clean {}\u{2026}", words::memory(easy)) };
        let long = c.width(&name, HEAD) + 36.0;
        if easy > 0 || cleaning {
            self.button(c, rect(r.right() - long, r.y + 3.0, long, 30.0), &name, Hit::CleanAll, true, !cleaning && !s.looking);
        }

        c.round(bar, 7.0, t.track);
        let mut x = bar.x;
        for (name, bytes, ink) in &parts {
            let share = *bytes as f32 / s.total.max(1) as f32;
            let wide = self.go(&format!("store {name}"), share, Feel::Calm, 0.0005).max(0.0) * bar.w;
            if wide >= 0.75 {
                c.clip(rect(x, bar.y, wide - if wide > 4.0 { 1.5 } else { 0.0 }, bar.h));
                c.round_shaded(bar, 7.0, ink.toward(WHITE, if self.dark { 0.10 } else { 0.18 }), *ink);
                c.unclip();
            }
            x += wide;
        }
        for ((name, _, ink), (x, y, long, value)) in parts.iter().zip(&names) {
            let (x, y) = (r.x + x, legend + y);
            c.circle(x + 4.0, y + 9.0, 4.0, *ink);
            c.text(name, rect(x + 13.0, y, long + 2.0, 18.0), SMALL, t.ink, Align::Left);
            c.text(value, rect(x + 18.0 + long, y, 80.0, 18.0), SMALL, t.dim, Align::Left);
        }
        let says = if s.looking { "Looking at your disk\u{2026}" } else if !s.said.is_empty() { &s.said } else if easy > 0 { "Green things come back by themselves when they are needed." } else { "There is nothing that needs cleaning." };
        c.text(says, rect(r.x, line, r.w, 18.0), SMALL, if s.said.is_empty() || s.looking { t.dim } else { t.ink }, Align::Left);
        self.store = s;
        end
    }

    fn store_list(&mut self, c: &mut Canvas, card: Rect) {
        let t = self.theme();
        self.surface(c, card, CORNER, 9.0);
        let right = card.right() - INSIDE;
        let act = 74.0;
        let size = rect(right - act - 96.0, card.y, 84.0, HEADS);
        c.text("What", rect(card.x + INSIDE + 55.0, card.y, 100.0, HEADS), SMALL, t.dim, Align::Left);
        c.text("Size", size, SMALL_HEAD, t.ink, Align::Right);
        c.fill(rect(card.x + 1.0, card.y + HEADS, card.w - 2.0, 1.0), t.line);
        self.list = rect(card.x + 1.0, card.y + HEADS + 1.0, card.w - 2.0, (card.h - HEADS - 2.0).max(0.0));
        let list = self.list;
        let lines = self.store_lines();
        // Where each one is. What is in an open one comes out from under it.
        let mut tops = Vec::with_capacity(lines.len());
        let mut top = 6.0;
        for p in &lines {
            let open = self.go(&format!("unfold {}", p.id), self.store_open.contains(&p.id) as u8 as f32, Feel::Calm, 0.004).clamp(0.0, 1.0);
            tops.push((top, open));
            top += ROW + open * p.rows() as f32 * PART;
        }
        self.list_height = top + 6.0;
        let most = (self.list_height - list.h).max(0.0);
        self.scroll_to = self.scroll_to.clamp(0.0, most);
        let mut moving = false;
        ease(&mut self.scroll, self.scroll_to, self.passed * 1.6, self.motion, 0.3, &mut moving);
        self.scroll = self.scroll.min(most);
        self.moves |= moving;
        c.clip(list);
        let picked = self.store_picked.clone().and_then(|id| lines.iter().position(|p| p.id == id));
        let strong = self.active && !self.searching;
        let mark = picked.map(|i| {
            let y = tops[i].0;
            match self.store_marked.take() {
                Some((id, was)) if id != lines[i].id => {
                    let off = self.springs.get("store mark").map_or(0.0, |s| s.at);
                    self.begin("store mark", (was + off - y).clamp(-3.0 * ROW, 3.0 * ROW));
                }
                _ => {}
            }
            self.store_marked = Some((lines[i].id.clone(), y));
            y + self.go("store mark", 0.0, Feel::Calm, 0.2)
        });
        if mark.is_none() {
            self.store_marked = None;
        }
        if let Some(y) = mark {
            let m = rect(list.x + 7.0, list.y + y - self.scroll + 1.0, list.w - 14.0, ROW - 2.0);
            if strong { c.round_shaded(m, 10.0, t.picked.toward(WHITE, 0.08), t.picked) } else { c.round(m, 10.0, t.picked_behind) }
        }
        for (p, (top, open)) in lines.iter().zip(tops) {
            let place = rect(list.x, list.y + top - self.scroll, list.w, ROW);
            let x = place.x - 1.0 + INSIDE;
            if open > 0.0 {
                let below = rect(list.x, place.bottom(), list.w, open * p.rows() as f32 * PART);
                self.store_parts(c, p, below, x, size, open);
            }
            if place.bottom() < list.y || place.y > list.bottom() {
                continue;
            }
            let seen = rect(place.x, place.y.max(list.y), place.w, place.bottom().min(list.bottom()) - place.y.max(list.y));
            let marked = mark.filter(|_| strong).map_or(0.0, |y| (1.0 - (y - top).abs() / ROW).max(0.0));
            let warm = self.warm(&format!("place {}", p.id), self.hovered(seen));
            if warm > 0.0 {
                c.round(rect(place.x + 7.0, place.y + 1.0, place.w - 14.0, place.h - 2.0), 10.0, t.hover.alpha(t.hover.3 * warm * (1.0 - marked)));
            }
            self.hits.push((seen, Hit::Place(p.id.clone())));
            self.hits.push((Rect { w: INSIDE + 16.0, ..seen }, Hit::Unfold(p.id.clone())));
            let (ink, dim) = (t.ink.toward(WHITE, marked), t.dim.toward(WHITE.alpha(0.82), marked));
            let middle = place.y + ROW / 2.0;
            let (sin, cos) = (open * std::f32::consts::FRAC_PI_2).sin_cos();
            c.strokes(&[(-1.8, -3.6), (1.8, 0.0), (-1.8, 3.6)].map(|(a, b): (f32, f32)| (x + 5.0 + a * cos - b * sin, middle + a * sin + b * cos)), 1.5, dim);
            let x = x + 17.0;
            self.folder(c, p, rect(x, middle - 15.0, 30.0, 30.0));
            c.circle(x + 26.5, middle + 10.5, 7.0, t.card.toward(t.picked, marked));
            self.paint_safe(c, x + 26.5, middle + 10.5, 5.5, p.safe);
            let text = rect(x + 38.0, place.y, (size.x - x - 44.0).max(0.0), place.h);
            c.text(&p.name, Rect { y: place.y + 5.0, h: 17.0, ..text }, BODY, ink, Align::Left);
            // Why it is still there matters more than what it is.
            let (about, tone) = if p.note.is_empty() { (&p.about, dim) } else { (&p.note, t.warn.toward(WHITE, marked)) };
            c.text(about, Rect { y: place.y + 21.0, h: 15.0, ..text }, SMALL, tone, Align::Left);
            c.text(&words::memory(p.bytes), Rect { y: place.y, h: place.h, ..size }, HEAD, ink, Align::Right);
            let b = rect(right - act, middle - 12.0, act, 24.0);
            if p.cleaning {
                c.text("Cleaning\u{2026}", b, SMALL, dim, Align::Middle);
            } else if let Some((name, hit)) = act_of(p).filter(|_| b.y >= list.y && b.bottom() <= list.bottom()) {
                let over = self.hovered(b);
                let held = self.pressed.as_ref() == Some(&hit);
                let back = t.button.alpha(t.button.3 * if held { 2.2 } else if over { 1.6 } else { 1.0 });
                c.round(b, 12.0, back.toward(WHITE.alpha(if held { 0.4 } else if over { 0.3 } else { 0.2 }), marked));
                c.text(name, b, BODY, ink, Align::Middle);
                self.hits.push((b, hit));
            }
        }
        if lines.is_empty() {
            let text = if self.store.places.is_empty() { "Looking at your disk\u{2026}" } else { "Nothing matches your search" };
            c.text(text, rect(list.x, list.y + 24.0, list.w, 24.0), BODY, t.dim, Align::Middle);
        }
        let below = ((most - self.scroll) / 24.0).clamp(0.0, 1.0);
        if below > 0.0 {
            c.round_shaded(rect(list.x, list.bottom() - 28.0, list.w, 28.0), CORNER - 1.0, t.card.alpha(0.0), t.card.alpha(below));
        }
        c.unclip();
    }

    /// What is in a place: its largest parts, each with a bar beside its size. A click shows it in Explorer.
    fn store_parts(&mut self, c: &mut Canvas, p: &Place, r: Rect, x: f32, size: Rect, open: f32) {
        let (t, list) = (self.theme(), self.list);
        let top = r.y.max(list.y);
        let clip = rect(r.x, top, r.w, (r.bottom().min(list.bottom()) - top).max(0.0));
        if clip.h <= 0.0 {
            return;
        }
        c.clip(clip);
        c.strength(open);
        let most = p.parts.first().map_or(1, |p| p.bytes).max(1) as f32;
        let names = x + 55.0;
        for i in 0..p.rows() {
            let line = rect(r.x, r.y + i as f32 * PART, r.w, PART);
            if line.bottom() < clip.y || line.y > clip.bottom() {
                continue;
            }
            let bar = rect(size.x - 74.0, line.y + PART / 2.0 - 2.0, 70.0, 4.0);
            let words_at = |w: f32| rect(names, line.y, (w - names).max(0.0), PART);
            let Some(part) = p.parts.get(i) else {
                let (says, bytes) = if p.parts.is_empty() { (if self.store.looking || p.id == "rest" { "Looking inside\u{2026}" } else { "Explorer shows what is in it" }.to_string(), None) } else { (format!("{} more", p.more.0), Some(p.more.1)) };
                c.text(&says, words_at(bar.x - 8.0), SMALL, t.dim, Align::Left);
                if let Some(bytes) = bytes {
                    c.text(&words::memory(bytes), Rect { y: line.y, h: PART, ..size }, SMALL, t.dim, Align::Right);
                }
                continue;
            };
            let seen = rect(line.x, line.y.max(clip.y), line.w, line.bottom().min(clip.bottom()) - line.y.max(clip.y));
            let over = self.hovered(seen);
            if over {
                c.round(rect(names - 8.0, line.y + 1.0, r.right() - names - 6.0, PART - 2.0), 7.0, t.hover);
                c.text("Show", rect(size.right() + 12.0, line.y, 74.0, PART), SMALL, t.link, Align::Middle);
            }
            c.text(&part.name, words_at(bar.x - 8.0), SMALL, t.ink, Align::Left);
            c.round(bar, 2.0, t.track);
            c.round(Rect { w: (bar.w * part.bytes as f32 / most).max(4.0), ..bar }, 2.0, t.colours[3]);
            c.text(&words::memory(part.bytes), Rect { y: line.y, h: PART, ..size }, SMALL, t.dim, Align::Right);
            self.hits.push((seen, Hit::Open(part.path.clone())));
        }
        c.strength(1.0);
        c.unclip();
    }

    /// A folder in the colour of what can be done with it, or a bin.
    fn folder(&self, c: &Canvas, p: &Place, r: Rect) {
        let t = self.theme();
        let ink = match (p.how, p.id.as_str()) {
            (How::Apps, _) => t.colours[2],
            (_, "rest") => Ink::hex(0x8E8E93),
            (How::Show, _) => t.colours[0],
            (How::Bin, _) => Ink::hex(0x7C7C84),
            _ => t.colours[3],
        }
        .toward(Ink::hex(0x303038), 0.12);
        let u = r.w / 24.0;
        c.round_shaded(r.inset(u), r.w * 0.24, ink.toward(WHITE, 0.18), ink);
        let at = |x: f32, y: f32| (r.x + x * u, r.y + y * u);
        if p.how == How::Bin {
            c.strokes(&[at(7.0, 8.0), at(17.0, 8.0)], 1.6 * u, WHITE);
            c.strokes(&[at(10.0, 6.0), at(14.0, 6.0)], 1.6 * u, WHITE);
            c.strokes(&[at(8.2, 8.0), at(9.0, 17.6), at(15.0, 17.6), at(15.8, 8.0)], 1.6 * u, WHITE);
        } else {
            c.strokes(&[at(6.4, 16.8), at(6.4, 7.4), at(10.2, 7.4), at(11.8, 9.2), at(17.6, 9.2), at(17.6, 16.8), at(6.4, 16.8)], 1.5 * u, WHITE);
        }
    }

    pub(super) fn paint_place(&mut self, c: &mut Canvas, r: Rect) {
        let t = self.theme();
        let (x, w) = (r.x + INSIDE, r.w - 2.0 * INSIDE);
        let mut y = r.y + INSIDE;
        let Some(p) = self.store_picked.as_ref().and_then(|id| self.store.places.iter().find(|p| p.id == *id)).cloned() else {
            c.text("Storage", rect(x, y, w, 22.0), TITLE, t.ink, Align::Left);
            y += 30.0;
            y += c.paragraph("What fills your disk. The badge says what you can do about it:", x, y, w, BODY, t.dim) + 8.0;
            for (safe, says) in [(Safe::Yes, "Clean it: programs make it again"), (Safe::Careful, "Your choice: it has a cost"), (Safe::Never, "Yours or needed: only shown")] {
                self.paint_safe(c, x + 6.0, y + 9.0, 5.5, safe);
                c.text(says, rect(x + 20.0, y, w - 20.0, 18.0), SMALL, t.ink, Align::Left);
                y += 20.0;
            }
            c.paragraph("Nothing is deleted before you say so. What is cleaned doesn\u{2019}t go to the Recycle Bin, or it would still fill the disk.", x, y + 12.0, w, SMALL, t.dim);
            return;
        };
        self.folder(c, &p, rect(x - 1.8, y - 1.0, 44.0, 44.0));
        c.text(&p.name, rect(x + 51.0, y + 2.0, w - 51.0, 22.0), TITLE, t.ink, Align::Left);
        c.text(&p.about, rect(x + 51.0, y + 23.0, w - 51.0, 16.0), SMALL, t.dim, Align::Left);
        y += 54.0;
        y += c.paragraph(&p.what, x, y, w, BODY, t.ink) + 12.0;
        let each = (w - 6.0) / 2.0;
        let files = if p.files > 0 { p.files.to_string() } else { "\u{2013}".into() };
        for (i, (name, value)) in [("Size", words::memory(p.bytes)), ("Files", files)].into_iter().enumerate() {
            let b = rect(x + i as f32 * (each + 6.0), y, each, 46.0);
            c.round(b, 10.0, t.field);
            c.text(&value, rect(b.x + 9.0, b.y + 6.0, b.w - 12.0, 18.0), HEAD, t.ink, Align::Left);
            c.text(name, rect(b.x + 9.0, b.y + 24.0, b.w - 12.0, 15.0), SMALL, t.dim, Align::Left);
        }
        y += 58.0;
        if let Some(root) = p.roots.first() {
            c.text("Where", rect(x, y, w, 15.0), SMALL, t.dim, Align::Left);
            y += 17.0 + c.paragraph(&root.display().to_string(), x, y + 16.0, w, SMALL, t.ink) + 10.0;
        }
        let (word, ink) = match p.safe {
            Safe::Yes => ("Yes", t.good),
            Safe::Careful => ("Yes, at a cost", t.warn),
            Safe::Never => ("No", t.red),
        };
        c.text("Safe to clean?", rect(x, y, w, 15.0), SMALL, t.dim, Align::Left);
        y += 18.0;
        self.paint_safe(c, x + 8.0, y + 9.0, 8.0, p.safe);
        c.text(word, rect(x + 22.0, y, w - 22.0, 18.0), HEAD, ink, Align::Left);
        if !p.note.is_empty() {
            y += 6.0 + c.paragraph(&p.note, x, y + 23.0, w, HEAD, t.warn);
        }
        y += 23.0 + c.paragraph(&p.why, x, y + 23.0, w, BODY, t.ink) + 12.0;
        let y = (r.bottom() - 14.0 - 30.0).max(y);
        let half = (w - 8.0) / 2.0;
        let show = !p.roots.is_empty() && p.how != How::Apps;
        if p.cleans() {
            self.button(c, rect(x, y, if show { half } else { w }, 30.0), "Clean\u{2026}", Hit::Clean(p.id.clone()), false, !p.cleaning);
            if show {
                self.button(c, rect(x + half + 8.0, y, half, 30.0), "Show", Hit::Show(p.id.clone()), false, true);
            }
        } else if let Some((name, hit)) = act_of(&p) {
            self.button(c, rect(x, y, w, 30.0), if name == "Show" { "Show in Explorer" } else { "Open Settings" }, hit, false, true);
        }
    }
}

/// The button of a line.
fn act_of(p: &Place) -> Option<(&'static str, Hit)> {
    match p.how {
        How::Nothing => None,
        How::Show => Some(("Show", Hit::Show(p.id.clone()))),
        How::Apps => Some(("Open", Hit::Show(p.id.clone()))),
        _ => Some(("Clean\u{2026}", Hit::Clean(p.id.clone()))),
    }
}

impl Ui {
    /// Asks before anything is deleted.
    pub(in crate::ui) fn ask_clean(&mut self, id: Option<&str>) {
        let s: &Store = &self.store;
        if s.looking && id.is_none() || s.places.iter().any(|p| p.cleaning) {
            return;
        }
        let which: Vec<&Place> = match id {
            Some(id) => s.places.iter().filter(|p| p.id == id && p.cleans() && p.safe != Safe::Never).collect(),
            None => s.easy().collect(),
        };
        let Some(first) = which.first() else { return };
        let size = words::memory(which.iter().map(|p| p.bytes).sum());
        let (title, text) = if id.is_some() {
            (format!("Clean \u{201C}{}\u{201D}?", first.name), format!("This deletes {size} for good. {}", first.why))
        } else {
            (format!("Clean {size}?"), format!("This deletes what is green, for good: {}. Programs make it again when they need it.", words::count(which.len(), "thing")))
        };
        self.question = Some(Question { id: first.id.clone(), title, text, yes: "Clean", keys: Vec::new(), clean: which.iter().map(|p| p.id.clone()).collect() });
    }

    pub(super) fn paint_clean_tile(&self, c: &Canvas, q: &Question, r: Rect) {
        if let Some(p) = self.store.places.iter().find(|p| q.clean.first() == Some(&p.id)) {
            self.folder(c, p, r);
        }
    }
}
