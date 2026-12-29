//! One Files window: what it shows, where, and what is chosen. No window code here.
use crate::{canvas::*, motion::*, pc, theme::Theme};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Instant, SystemTime},
};
use windows::Win32::{Foundation::RECT, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

const HEADER: i32 = 56;
const SIDE: i32 = 190;
const FOOT: i32 = 32;
const CELL_W: i32 = 112;
const CELL_H: i32 = 108;
/// A drive in This PC
const CARD_W: i32 = 330;
const CARD_H: i32 = 112;
const HEAD: i32 = 34;
pub const ICON: i32 = 56;
/// How long one folder takes to replace another.
const TURN: f32 = 0.42;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub folder: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// Its content is still in the cloud: a preview would download it.
    pub online_only: bool,
    /// How full a drive is, from 0 to 1, and two lines about it.
    pub full: Option<f32>,
    pub about: String,
    /// A sign on the folder
    pub mark: &'static str,
}

/// How the things in a folder are ordered. Folders always come first.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Order {
    #[default]
    Name,
    Newest,
    Kind,
    Largest,
}

pub const ORDERS: [(&str, Order); 4] = [("Name", Order::Name), ("Newest first", Order::Newest), ("Type", Order::Kind), ("Largest first", Order::Largest)];

/// They arrive ordered by name, and what is equal stays that way.
pub fn put_in_order(entries: &mut [Entry], by: Order) {
    let kind = |e: &Entry| e.path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    let groups = |a: &Entry, b: &Entry| b.folder.cmp(&a.folder);
    match by {
        Order::Name => {}
        Order::Newest => entries.sort_by(|a, b| groups(a, b).then_with(|| b.modified.cmp(&a.modified))),
        Order::Kind => entries.sort_by(|a, b| groups(a, b).then_with(|| kind(a).cmp(&kind(b)))),
        Order::Largest => entries.sort_by(|a, b| groups(a, b).then_with(|| b.size.cmp(&a.size))),
    }
}

pub struct Place {
    pub name: String,
    pub path: PathBuf,
    pub icon: &'static str,
    pub color: Color,
    /// How full a drive is, from 0 to 1.
    pub full: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    Back,
    Forward,
    Up,
    Crumb(usize),
    Place(usize),
    Item(usize),
    Minimize,
    Maximize,
    Close,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    Open,
    Back,
    Forward,
    Up,
}

/// A drop of light opens the next folder, or closes over the one we leave.
struct Turn {
    base: Vec<u32>,
    sheet: Vec<u32>,
    area: RECT,
    center: (f32, f32),
    opening: bool,
    began: Instant,
}

pub struct Files {
    pub path: PathBuf,
    pub entries: Option<Result<Vec<Entry>, String>>, // None while reading
    pub filter: String,
    pub shown: Vec<usize>,
    pub picked: Option<usize>,
    pub scroll: f32,
    scroll_to: f32,
    pub back: Vec<PathBuf>,
    pub forward: Vec<PathBuf>,
    /// Where we are heading and which place on screen it opens from.
    pub going: Option<(PathBuf, Way, Option<RECT>)>,
    pub glow: Glow<Part>,
    pub parts: Vec<(Part, RECT)>,
    pub canvas: Canvas,
    pub icons: HashMap<PathBuf, Option<Image>>,
    turn: Option<Turn>,
    pub maximized: bool,
    pub ready: bool, // its window has been shown
    pub lively: bool,
    /// Previews arrived since it was last drawn.
    pub stale: bool,
    pub pressed: Option<Part>,
    /// The new name being typed for the chosen item.
    pub rename: Option<String>,
    /// What went wrong with the last change.
    pub note: Option<String>,
    /// Choose this one when it shows up.
    pub expect: Option<String>,
    /// Where it was on screen before it was put away.
    pub kept: RECT,
}

impl Files {
    pub fn new(path: PathBuf, canvas: Canvas) -> Self {
        Self {
            path,
            entries: None,
            filter: String::new(),
            shown: vec![],
            picked: None,
            scroll: 0.0,
            scroll_to: 0.0,
            back: vec![],
            forward: vec![],
            going: None,
            glow: Glow::default(),
            parts: vec![],
            canvas,
            icons: HashMap::new(),
            turn: None,
            maximized: false,
            ready: false,
            lively: false,
            stale: false,
            pressed: None,
            rename: None,
            note: None,
            expect: None,
            kept: RECT::default(),
        }
    }

    pub fn list(&self) -> &[Entry] {
        match &self.entries {
            Some(Ok(e)) => e,
            _ => &[],
        }
    }

    pub fn title(&self) -> String {
        if let Some(name) = pc::name(&self.path) {
            return name.into();
        }
        self.path.file_name().map_or_else(|| self.path.display().to_string(), |n| n.to_string_lossy().into_owned())
    }

    pub fn apply_filter(&mut self) {
        let words = self.filter.trim().to_lowercase();
        self.shown = self.list().iter().enumerate().filter(|(_, e)| e.name.to_lowercase().contains(&words)).map(|(i, _)| i).collect();
        self.picked = if words.is_empty() || self.shown.is_empty() { None } else { Some(0) };
        (self.scroll, self.scroll_to) = (0.0, 0.0);
    }

    pub fn chosen(&self) -> Option<&Entry> {
        self.list().get(*self.shown.get(self.picked?)?)
    }

    pub fn content(&self) -> RECT {
        let c = &self.canvas;
        RECT { left: c.px(SIDE).min(c.width - 1), top: c.px(HEADER).min(c.height - 1), right: c.width, bottom: (c.height - c.px(FOOT)).max(c.px(HEADER)).min(c.height) }
    }

    fn columns(&self) -> i32 {
        let r = self.content();
        ((r.right - r.left - self.canvas.px(24)) / self.canvas.px(CELL_W)).max(1)
    }

    /// This PC shows its drives as large cards, and the folders below them.
    fn home(&self) -> bool {
        pc::is(&self.path, pc::THIS_PC)
    }

    fn drives(&self) -> usize {
        if self.home() { self.shown.iter().filter(|&&i| self.list()[i].full.is_some()).count() } else { 0 }
    }

    /// The cards side by side, and where the folders begin.
    fn cards(&self) -> (i32, i32) {
        let (c, r, n) = (&self.canvas, self.content(), self.drives() as i32);
        let side = ((r.right - r.left - c.px(24)) / c.px(CARD_W)).max(1);
        let rows = (n + side - 1) / side;
        (side, if n > 0 { c.px(HEAD + 8) + rows * c.px(CARD_H) } else { 0 })
    }

    fn cell(&self, i: usize) -> RECT {
        if !self.home() {
            return self.grid_cell(i);
        }
        let (c, r, n, (side, below)) = (&self.canvas, self.content(), self.drives(), self.cards());
        if i >= n {
            let down = below + c.px(HEAD - 4);
            let cell = self.grid_cell(i - n);
            return RECT { top: cell.top + down, bottom: cell.bottom + down, ..cell };
        }
        let wide = (r.right - r.left - c.px(24)) / side;
        let (left, top) = (r.left + c.px(12) + i as i32 % side * wide, r.top + c.px(HEAD) + i as i32 / side * c.px(CARD_H) - self.scroll as i32);
        RECT { left, top, right: left + wide, bottom: top + c.px(CARD_H) }
    }

    fn grid_cell(&self, i: usize) -> RECT {
        let (c, r, columns) = (&self.canvas, self.content(), self.columns());
        let (w, h) = (c.px(CELL_W), c.px(CELL_H));
        // Spare room goes between the columns.
        let gap = ((r.right - r.left - c.px(24)) - columns * w).max(0) / columns;
        let left = r.left + c.px(12) + (i as i32 % columns) * (w + gap) + gap / 2;
        let top = r.top + c.px(8) + (i as i32 / columns) * h - self.scroll as i32;
        RECT { left, top, right: left + w, bottom: top + h }
    }

    fn most_scroll(&self) -> f32 {
        let r = self.content();
        if self.home() {
            let last = self.shown.len().checked_sub(1).map_or(0, |i| self.cell(i).bottom + self.scroll as i32 + self.canvas.px(8));
            return (last - r.bottom).max(0) as f32;
        }
        let rows = (self.shown.len() as i32 + self.columns() - 1) / self.columns();
        (rows * self.canvas.px(CELL_H) + self.canvas.px(16) - (r.bottom - r.top)).max(0) as f32
    }

    pub fn scroll_by(&mut self, by: f32) {
        self.scroll_to = (self.scroll_to + by).clamp(0.0, self.most_scroll());
    }

    /// Move the choice with the arrow keys.
    pub fn step_choice(&mut self, across: i32, down: i32) {
        if self.shown.is_empty() {
            return;
        }
        let last = self.shown.len() as i64 - 1;
        let at = match self.picked {
            None => 0,
            Some(i) if self.home() => self.beside(i, across, down) as i64,
            Some(i) => {
                let to = i as i64 + across as i64 + down as i64 * self.columns() as i64;
                if to < 0 || (to > last && down == 1 && i as i64 / self.columns() as i64 == last / self.columns() as i64) { i as i64 } else { to.min(last) }
            }
        };
        self.picked = Some(at as usize);
        let (r, cell) = (self.content(), self.cell(at as usize));
        let (top, bottom) = (cell.top as f32 + self.scroll - r.top as f32, cell.bottom as f32 + self.scroll - r.bottom as f32);
        self.scroll_to = self.scroll_to.clamp(bottom.max(0.0), top.max(0.0).max(bottom)).min(self.most_scroll());
    }

    /// Cards and folders have different sizes: go to what lies nearest in that direction.
    fn beside(&self, i: usize, across: i32, down: i32) -> usize {
        let last = self.shown.len() - 1;
        let mut at = (i as i64 + across as i64).clamp(0, last as i64) as usize;
        for _ in 0..down.unsigned_abs().min(40) {
            let from = self.cell(at);
            let next = (0..=last).map(|k| (k, self.cell(k))).filter(|(_, r)| (r.top - from.top) * down.signum() > 0).min_by_key(|(_, r)| ((r.top - from.top).abs(), (r.left + r.right - from.left - from.right).abs()));
            match next {
                Some((k, _)) => at = k,
                None => break,
            }
        }
        at
    }

    pub fn holds(&self, path: &Path) -> bool {
        path.parent() == Some(self.path.as_path()) || self.list().iter().any(|e| e.path == path)
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Part> {
        if self.turn.is_some() {
            return None;
        }
        self.parts.iter().find(|(_, r)| inside(*r, x, y)).map(|p| p.0)
    }

    /// The part's place inside the window, for something to unfold from.
    pub fn place_of(&self, part: Part) -> Option<RECT> {
        let r = self.parts.iter().find(|p| p.0 == part)?.1;
        Some(match part {
            Part::Item(i) if self.shown.get(i).is_some_and(|&n| self.list()[n].full.is_some()) => r,
            Part::Item(_) => {
                let (mid, half) = ((r.left + r.right) / 2, self.canvas.px(ICON) / 2);
                RECT { left: mid - half, top: r.top + self.canvas.px(10), right: mid + half, bottom: r.top + self.canvas.px(10) + 2 * half }
            }
            _ => r,
        })
    }

    /// The answer for the folder we were heading to has arrived.
    pub fn arrive(&mut self, path: PathBuf, entries: Result<Vec<Entry>, String>, t: Theme, places: &[Place], may_move: bool) {
        let going = self.going.take();
        let whole = RECT { left: 0, top: 0, right: self.canvas.width, bottom: self.canvas.height };
        let area = self.content();
        self.turn = None;
        let before = (self.ready && may_move && going.is_some()).then(|| {
            self.draw(t, places);
            self.canvas.copy(area)
        });
        let from = std::mem::replace(&mut self.path, path);
        if let Some((_, way, _)) = going {
            match way {
                Way::Open | Way::Up => {
                    self.back.push(from.clone());
                    self.forward.clear();
                }
                Way::Back => {
                    self.back.pop();
                    self.forward.push(from.clone());
                }
                Way::Forward => {
                    self.forward.pop();
                    self.back.push(from.clone());
                }
            }
        }
        self.entries = Some(entries);
        self.filter.clear();
        (self.rename, self.note) = (None, None);
        self.icons.clear();
        self.glow = Glow::default();
        self.apply_filter();
        // Going up or back: show where we came from.
        let closing = pc::up(&from).as_ref() == Some(&self.path);
        if closing {
            self.picked = self.shown.iter().position(|&i| self.list()[i].path == from);
            if self.picked.is_some() {
                self.step_choice(0, 0);
                self.scroll = self.scroll_to;
            }
        }
        self.draw(t, places);
        let Some(before) = before else { return };
        let small = if closing { self.picked.and_then(|i| self.place_of(Part::Item(i))) } else { going.and_then(|g| g.2) };
        let center = small.map_or(((area.right - area.left) as f32 / 2.0, (area.bottom - area.top) as f32 / 2.0), |r| ((r.left + r.right) as f32 / 2.0 - area.left as f32, (r.top + r.bottom) as f32 / 2.0 - area.top as f32));
        let after = self.canvas.copy(area);
        let sheet = if closing {
            before
        } else {
            self.canvas.paste(area, &before);
            after
        };
        self.turn = Some(Turn { base: self.canvas.copy(whole), sheet, area, center, opening: !closing, began: Instant::now() });
    }

    /// The same folder read again. True when something changed.
    pub fn reload(&mut self, entries: Result<Vec<Entry>, String>) -> bool {
        if self.entries.as_ref() == Some(&entries) {
            return false;
        }
        let (chosen, scroll) = (self.chosen().map(|e| e.path.clone()), self.scroll_to);
        self.entries = Some(entries);
        self.icons.clear();
        self.apply_filter();
        self.picked = chosen.and_then(|p| self.shown.iter().position(|&i| self.list()[i].path == p));
        self.rename = None;
        self.scroll_by(scroll);
        self.scroll = self.scroll_to;
        if let Some(i) = self.expect.take().and_then(|name| self.shown.iter().position(|&i| self.list()[i].name == name)) {
            self.picked = Some(i);
            self.step_choice(0, 0);
        }
        true
    }

    pub fn resized(&mut self, canvas: Canvas) {
        self.canvas = canvas;
        self.turn = None;
        self.scroll_by(0.0);
        self.scroll = self.scroll_to;
    }

    fn turn_frame(&mut self, t: Theme) {
        let Some(turn) = &self.turn else { return };
        let length = seconds(TURN);
        let at = (turn.began.elapsed().as_secs_f32() / length).min(1.0);
        let (area, stride) = (turn.area, self.canvas.width as usize);
        let size = (area.right - area.left, area.bottom - area.top);
        let rim = self.canvas.px(110) as f32;
        let k = if turn.opening { at * at * (2.2 - 1.2 * at) } else { (1.0 - at) * (1.0 - at) };
        let lens = Lens { center: turn.center, radius: Lens::full(turn.center, size, rim) * k, rim };
        let pixels = self.canvas.pixels();
        pixels.copy_from_slice(&turn.base);
        lens.draw(&turn.sheet, size, &mut pixels[area.top as usize * stride + area.left as usize..], stride, |a| t.heat((a * 2.0 - 1.0).abs()) | 0xff000000);
    }

    /// The next moment. True when it moved.
    pub fn step(&mut self, dt: f32, t: Theme, places: &[Place]) -> bool {
        if let Some(turn) = &self.turn {
            let length = seconds(TURN);
            let at = turn.began.elapsed().as_secs_f32() / length;
            if at < 1.0 {
                self.turn_frame(t);
                return true;
            }
            self.turn = None;
            self.draw(t, places);
            return true;
        }
        let glowing = self.glow.step(dt);
        let mut scroll = self.scroll;
        let scrolling = approach(&mut scroll, self.scroll_to, dt, 18.0, 0.5);
        let moved = scroll != self.scroll;
        self.scroll = scroll;
        if glowing || scrolling || moved {
            self.draw(t, places);
        }
        glowing || scrolling
    }

    /// Entries on screen whose picture is still missing.
    pub fn missing(&self) -> Vec<(PathBuf, bool)> {
        let on_screen = self.parts.iter().filter_map(|(p, _)| if let Part::Item(i) = p { self.list().get(self.shown[*i]) } else { None });
        on_screen.filter(|e| !e.folder && !self.icons.contains_key(&e.path)).map(|e| (e.path.clone(), e.online_only)).collect()
    }

    pub fn draw(&mut self, t: Theme, places: &[Place]) {
        // While a folder unfolds only its sheet is drawn again, for previews that arrive.
        let turn = self.turn.take();
        let mut parts = Vec::new();
        let area = self.content();
        // Paint on a canvas taken out of `self`, and leave its measures behind for the layout.
        let mut c = std::mem::replace(&mut self.canvas, Canvas::new(1, 1, 96).expect("a tiny picture"));
        (self.canvas.width, self.canvas.height, self.canvas.dpi) = (c.width, c.height, c.dpi);
        self.paint(&mut c, t, places, area, &mut parts);
        self.canvas = c;
        self.parts = parts;
        if let Some(mut turn) = turn {
            if turn.opening {
                turn.sheet = self.canvas.copy(turn.area);
            }
            self.turn = Some(turn);
            self.turn_frame(t);
        }
    }

    fn paint(&self, c: &mut Canvas, t: Theme, places: &[Place], area: RECT, parts: &mut Vec<(Part, RECT)>) {
        let (w, h) = (c.width, c.height);
        c.clear(Some(t.back));

        // Items first; the frame around them covers what scrolled out.
        if self.home() {
            let (n, below) = (self.drives(), self.cards().1);
            for (text, on, y) in [("Drives", n > 0, 0), ("Folders and places", self.shown.len() > n, below)] {
                if on {
                    let top = area.top + y + c.px(4) - self.scroll as i32;
                    c.text(text, RECT { left: area.left + c.px(22), top, right: w, bottom: top + c.px(28) }, Font::Bold, t.quiet, DT_LEFT);
                }
            }
        }
        for i in 0..self.shown.len() {
            let r = self.cell(i);
            if r.bottom <= area.top {
                continue;
            }
            if r.top >= area.bottom {
                break;
            }
            self.item(c, t, i, r);
            parts.push((Part::Item(i), RECT { top: r.top.max(area.top), bottom: r.bottom.min(area.bottom), ..r }));
        }
        let note = match &self.entries {
            None if pc::is(&self.path, pc::NETWORK) => "Looking for other computers…".to_string(),
            None => "Reading the folder…".to_string(),
            Some(Err(e)) => e.clone(),
            Some(Ok(e)) if e.is_empty() => match pc::name(&self.path) {
                Some("Network") => "No other computers here, or Windows is not allowed to look for them".into(),
                Some(name) => format!("The {name} is empty"),
                None => "This folder is empty".into(),
            },
            _ if self.shown.is_empty() => format!("Nothing here is called “{}”", self.filter.trim()),
            _ => String::new(),
        };
        if !note.is_empty() {
            c.text(&note, area, Font::Text, t.quiet, DT_CENTER);
        }

        // The header
        c.round(RECT { left: 0, top: 0, right: w, bottom: area.top }, 0, t.back, 255);
        c.round(RECT { left: 0, top: 0, right: area.left, bottom: h }, 0, t.side, 255);
        c.round(RECT { left: area.left, top: area.bottom, right: w, bottom: h }, 0, t.back, 255);
        let button = |i: i32| RECT { left: area.left + c.px(12) + i * c.px(36), top: c.px(11), right: area.left + c.px(12) + i * c.px(36) + c.px(34), bottom: c.px(45) };
        let nav = [(Part::Back, "\u{e72b}", !self.back.is_empty()), (Part::Forward, "\u{e72a}", !self.forward.is_empty()), (Part::Up, "\u{e74a}", pc::up(&self.path).is_some())];
        let places_for = [button(0), button(1), button(2)];
        for ((part, icon, on), r) in nav.into_iter().zip(places_for) {
            c.round(r, c.px(8), t.over, if on { (self.glow.level(part) * 24.0) as u32 } else { 0 });
            c.text(icon, r, Font::Icon, if on { t.text } else { mix(t.back, t.quiet, 110) }, DT_CENTER);
            if on {
                parts.push((part, r));
            }
        }
        let top = |c: &Canvas| (c.px(11), c.px(45));
        for (i, (part, icon)) in [(Part::Close, "\u{e8bb}"), (Part::Maximize, if self.maximized { "\u{e923}" } else { "\u{e922}" }), (Part::Minimize, "\u{e921}")].into_iter().enumerate() {
            let right = w - c.px(10) - i as i32 * c.px(38);
            let r = RECT { left: right - c.px(34), top: top(c).0, right, bottom: top(c).1 };
            let glow = self.glow.level(part);
            let (color, strength) = if part == Part::Close { (0xd13438, 255.0) } else { (t.over, 24.0) };
            c.round(r, c.px(8), color, (glow * strength) as u32);
            c.text(icon, r, Font::SmallIcon, if part == Part::Close && glow > 0.5 { 0xffffff } else { t.text }, DT_CENTER);
            parts.push((part, r));
        }
        self.crumbs(c, t, area.left + c.px(128), w - c.px(130), parts);

        // Places
        // A thread of light between the places and the folder
        c.shade(RECT { left: area.left - c.px(1), top: 0, right: area.left + c.px(1), bottom: h }, |_, y| (t.heat(y / h as f32), 0.55));
        c.text("Files", RECT { left: c.px(20), top: 0, right: area.left, bottom: c.px(HEADER) }, Font::Large, t.text, DT_LEFT);
        let mut y = c.px(HEADER);
        for (i, p) in places.iter().enumerate() {
            let height = c.px(if p.full.is_some() { 48 } else { 36 });
            if i > 0 && p.full.is_some() && places[i - 1].full.is_none() {
                y += c.px(12);
            }
            let r = RECT { left: c.px(8), top: y, right: area.left - c.px(8), bottom: y + height };
            if r.bottom > h {
                break;
            }
            let here = p.path == self.path;
            if here {
                c.plate(r, c.px(12), &t, t.field, 1.0, 0.7);
            } else {
                c.round(r, c.px(4), t.over, (self.glow.level(Part::Place(i)) * 16.0) as u32);
            }
            let line = RECT { bottom: r.top + c.px(36), ..r };
            c.text(p.icon, RECT { left: r.left + c.px(12), ..line }, Font::Icon, p.color, DT_LEFT);
            c.text(&p.name, RECT { left: r.left + c.px(40), ..line }, if here { Font::Bold } else { Font::Text }, t.text, DT_LEFT);
            if let Some(full) = p.full {
                let bar = RECT { left: r.left + c.px(40), top: r.top + c.px(36), right: r.right - c.px(14), bottom: r.top + c.px(40) };
                c.round(bar, c.px(2), t.over, 30);
                let used = ((bar.right - bar.left) as f32 * full) as i32;
                c.round(RECT { right: bar.left + used.max(c.px(4)), ..bar }, c.px(2), if full > 0.9 { 0xff3b5c } else { t.accent }, 255);
            }
            parts.push((Part::Place(i), r));
            y += height;
        }

        let n = self.shown.len();
        let mut foot = format!("{n} item{}", if n == 1 { "" } else { "s" });
        if let Some(e) = self.chosen() {
            foot = if let Some(line) = e.about.lines().next().filter(|_| e.full.is_some()) { format!("{}  ·  {line}", e.name) } else if e.folder { format!("{}  ·  folder", e.name) } else { format!("{}  ·  {}", e.name, size_text(e.size)) };
        }
        if let Some(e) = self.chosen().filter(|_| pc::is(&self.path, pc::BIN)) {
            foot = format!("{foot}  ·  from {}", e.about);
        }
        if !self.filter.is_empty() {
            foot = format!("Showing names with “{}”  ·  Esc clears  ·  {foot}", self.filter);
        }
        if self.rename.is_some() {
            foot = "Type the new name  ·  Enter renames  ·  Esc leaves it".into();
        }
        if let Some(note) = &self.note {
            foot = note.clone();
        }
        c.text(&foot, RECT { left: area.left + c.px(20), top: area.bottom, right: w - c.px(20), bottom: h }, Font::Small, t.quiet, DT_LEFT);
        let most = self.most_scroll();
        if most > 0.0 {
            let view = (area.bottom - area.top) as f32;
            let size = (view * view / (view + most)).max(c.px(28) as f32);
            let at = area.top + (self.scroll / most * (view - size)) as i32;
            c.round(RECT { left: w - c.px(7), top: at, right: w - c.px(3), bottom: at + size as i32 }, c.px(2), t.over, 70);
        }
    }

    fn crumbs(&self, c: &mut Canvas, t: Theme, left: i32, right: i32, parts: &mut Vec<(Part, RECT)>) {
        let steps = steps(&self.path);
        let gap = c.px(18);
        let width: Vec<i32> = steps.iter().map(|(name, _)| c.text_width(name, Font::Bold).min(c.px(220)) + c.px(14)).collect();
        // Leave out the first ones when the path is too long; the last always shows.
        let mut first = 0;
        while first + 1 < steps.len() && width[first..].iter().sum::<i32>() + gap * (steps.len() - first) as i32 > right - left {
            first += 1;
        }
        let mut x = left;
        for i in first..steps.len() {
            let r = RECT { left: x, top: c.px(13), right: (x + width[i]).min(right), bottom: c.px(43) };
            if r.right <= r.left {
                break;
            }
            let last = i + 1 == steps.len();
            c.round(r, c.px(6), t.over, (self.glow.level(Part::Crumb(i)) * 20.0) as u32);
            c.text(&steps[i].0, r, if last { Font::Bold } else { Font::Text }, if last { t.text } else { t.quiet }, DT_CENTER);
            if !last {
                parts.push((Part::Crumb(i), r));
                c.text("\u{e76c}", RECT { left: r.right, right: r.right + gap, ..r }, Font::SmallIcon, t.quiet, DT_CENTER);
            }
            x = r.right + gap;
        }
    }

    fn item(&self, c: &mut Canvas, t: Theme, i: usize, r: RECT) {
        let e = &self.list()[self.shown[i]];
        let glow = self.glow.level(Part::Item(i));
        let picked = self.picked == Some(i);
        let tile = RECT { left: r.left + c.px(3), top: r.top + c.px(2), right: r.right - c.px(3), bottom: r.bottom - c.px(2) };
        if e.full.is_some() {
            // A drive has a card of its own.
        } else if picked {
            c.plate(tile, c.px(14), &t, mix(t.field, t.accent, 40), 1.0, 0.9);
        } else if glow > 0.0 {
            c.plate(tile, c.px(14), &t, t.field, glow, 0.35 * glow);
        }
        if let Some(full) = e.full {
            return self.drive(c, t, e, full, r, if picked { 1.0 } else { glow });
        }
        let size = c.px(ICON) as f32;
        let (x, y) = ((r.left + r.right) as f32 / 2.0, (r.top + c.px(10)) as f32 + size / 2.0);
        if pc::name(&e.path).is_some() {
            c.emblem(&e.path, x, y, size, if picked { 1.0 } else { glow }, e.size > 0, &t);
        } else if e.folder {
            c.folder(x, y, size, if picked { 1.0 } else { glow }, &t);
            if !e.mark.is_empty() {
                let (half, down) = (c.px(14), c.px(8));
                c.text(e.mark, RECT { left: x as i32 - half, top: y as i32 + down - half, right: x as i32 + half, bottom: y as i32 + down + half }, Font::Icon, 0xffffff, DT_CENTER);
            }
        } else if let Some(Some(image)) = self.icons.get(&e.path) {
            let real = (image.width.max(image.height) as f32).min(size);
            c.image(image, x, y - glow * c.px(2) as f32, real, 1.0);
        } else {
            let (half, tall) = (c.px(17), c.px(22));
            c.round(RECT { left: x as i32 - half, top: y as i32 - tall, right: x as i32 + half, bottom: y as i32 + tall }, c.px(5), t.over, 26);
        }
        let name = RECT { left: r.left + c.px(8), top: r.top + c.px(ICON + 16), right: r.right - c.px(8), bottom: r.bottom - c.px(8) };
        if let Some(new) = self.rename.as_ref().filter(|_| picked) {
            let field = RECT { left: r.left + c.px(2), top: name.top, right: r.right - c.px(2), bottom: name.bottom };
            c.round(field, c.px(2), t.text, 255);
            let wide = c.text_width(new, Font::Small);
            let align = if wide > field.right - field.left - c.px(10) { DT_RIGHT } else { DT_CENTER };
            return c.text(&format!("{new}|"), RECT { left: field.left + c.px(4), right: field.right - c.px(4), ..field }, Font::Small, t.back, align);
        }
        c.text(&e.name, name, Font::Small, t.text, DT_CENTER);
    }
}

impl Files {
    /// A drive: how full it is as a ring, and what is left in words.
    fn drive(&self, c: &mut Canvas, t: Theme, e: &Entry, full: f32, r: RECT, lit: f32) {
        let card = RECT { left: r.left + c.px(6), top: r.top + c.px(5), right: r.right - c.px(6), bottom: r.bottom - c.px(7) };
        c.plate(card, c.px(18), &t, mix(t.field, t.accent, (lit * 36.0) as u32), 1.0, 0.15 + 0.75 * lit);
        let mid = ((card.left + c.px(52)) as f32, (card.top + card.bottom) as f32 / 2.0);
        let (radius, thick) = (c.px(31) as f32, c.px(7) as f32);
        let tight = full > 0.9;
        c.ring(mid, radius, thick, 0.0, 1.0, |_| t.over, 0.10);
        c.ring(mid, radius, thick, 0.0, full.max(0.01), |a| if tight { mix(0xff3b5c, 0xffb03a, (a * 60.0) as u32) } else { t.heat(a) }, 1.0);
        let half = c.px(28);
        c.text(&format!("{:.0}%", full * 100.0), RECT { left: mid.0 as i32 - half, top: mid.1 as i32 - half, right: mid.0 as i32 + half, bottom: mid.1 as i32 + half }, Font::Bold, t.text, DT_CENTER);
        let left = card.left + c.px(102);
        let line = |c: &Canvas, y: i32| RECT { left, top: card.top + c.px(y), right: card.right - c.px(14), bottom: card.top + c.px(y + 24) };
        let mut about = e.about.lines();
        c.text(&e.name, line(c, 13), Font::Bold, t.text, DT_LEFT);
        c.text(about.next().unwrap_or(""), line(c, 38), Font::Text, if tight { 0xff8a9c } else { t.text }, DT_LEFT);
        c.text(about.next().unwrap_or(""), line(c, 62), Font::Small, t.quiet, DT_LEFT);
    }
}

/// What the pointer does there: size the window, move it, or press something.
pub fn zone(x: i32, y: i32, c: &Canvas, maximized: bool, on: Option<Part>, header: i32) -> u32 {
    let near = if maximized { 0 } else { c.px(6) };
    let side = |a: i32, size: i32| if a < near { 0 } else if a >= size - near { 2 } else { 1 };
    match (side(x, c.width), side(y, c.height)) {
        (0, 0) => HTTOPLEFT,
        (1, 0) => HTTOP,
        (2, 0) => HTTOPRIGHT,
        (0, 1) => HTLEFT,
        (2, 1) => HTRIGHT,
        (0, 2) => HTBOTTOMLEFT,
        (1, 2) => HTBOTTOM,
        (2, 2) => HTBOTTOMRIGHT,
        _ if y < header && on.is_none() => HTCAPTION,
        _ => HTCLIENT,
    }
}

/// "D:\Work\Plans" as names with the folder each one opens.
pub fn steps(path: &Path) -> Vec<(String, PathBuf)> {
    let mut steps: Vec<(String, PathBuf)> = std::iter::successors(Some(path.to_path_buf()), |p| pc::up(p))
        .map(|p| (pc::name(&p).map(String::from).or_else(|| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| p.display().to_string().trim_end_matches('\\').to_string()), p))
        .collect();
    steps.reverse();
    steps
}

pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} byte{}", if bytes == 1 { "" } else { "s" });
    }
    let mut n = bytes as f64 / 1024.0;
    let mut unit = 0;
    while n >= 1000.0 && unit < 3 {
        n /= 1024.0;
        unit += 1;
    }
    if n < 10.0 { format!("{n:.1} {}", UNITS[unit]) } else { format!("{n:.0} {}", UNITS[unit]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_first_in_every_order() {
        let make = |name: &str, folder, size, age| Entry { name: name.into(), path: name.into(), folder, size, modified: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 - age as u64)), ..Default::default() };
        let all = [make("work", true, 0, 9), make("a.txt", false, 5, 3), make("b.jpg", false, 90, 1), make("c.txt", false, 50, 2)];
        for (by, right) in [(Order::Name, "work a.txt b.jpg c.txt"), (Order::Newest, "work b.jpg c.txt a.txt"), (Order::Kind, "work b.jpg a.txt c.txt"), (Order::Largest, "work b.jpg c.txt a.txt")] {
            let mut entries = all.to_vec();
            put_in_order(&mut entries, by);
            assert_eq!(entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(" "), right, "{by:?}");
        }
    }
    use crate::theme::theme;

    fn entry(name: &str, folder: bool) -> Entry {
        Entry { name: name.into(), path: Path::new("C:\\a").join(name), folder, ..Default::default() }
    }

    fn files(n: usize) -> Files {
        let mut f = Files::new("C:\\a".into(), Canvas::new(900, 560, 96).unwrap());
        f.arrive("C:\\a".into(), Ok((0..n).map(|i| entry(&format!("item {i}"), i % 3 == 0)).collect()), theme(0), &[], true);
        f.ready = true;
        f
    }

    fn settle(f: &mut Files) {
        f.turn = None;
        for _ in 0..500 {
            if !f.step(0.016, theme(1), &[]) {
                return;
            }
        }
        panic!("never comes to rest");
    }

    #[test]
    fn arrows_keep_the_choice_on_screen() {
        let mut f = files(100);
        for (x, y) in [(1, 0), (0, 1), (0, 1), (0, 8), (-1, 0), (0, -3), (0, 90), (1, 0), (0, 1), (-1, 0), (0, -90)] {
            f.step_choice(x, y);
            settle(&mut f);
            f.draw(theme(2), &[]);
            let (r, area) = (f.cell(f.picked.unwrap()), f.content());
            assert!(r.top >= area.top && r.bottom <= area.bottom, "{:?} at {r:?}", f.picked);
            assert_eq!(f.hit(r.left + 5, r.top + 5), Some(Part::Item(f.picked.unwrap())));
        }
    }

    /// Prints how long frames take, when LUCIDESK_SPEED is set. Meaningful in a release build.
    #[test]
    fn how_fast_it_draws() {
        if std::env::var("LUCIDESK_SPEED").is_err() {
            return;
        }
        let t = theme(0);
        for (w, h, dpi) in [(1470, 930, 144), (1920, 1040, 144), (3840, 2080, 192)] {
            let mut f = Files::new("C:\\demo".into(), Canvas::new(w, h, dpi).unwrap());
            f.arrive("C:\\demo".into(), Ok((0..60).map(|i| entry(&format!("Folder {i}"), i % 3 != 0)).collect()), t, &[], false);
            f.ready = true;
            f.draw(t, &[]);
            let began = std::time::Instant::now();
            for _ in 0..20 {
                f.draw(t, &[]);
            }
            println!("files {w}x{h}: {:.1} ms a frame", began.elapsed().as_secs_f32() * 50.0);
        }
    }

    #[test]
    fn this_pc_shows_its_drives() {
        use crate::gpu::tests::keep;
        let t = theme(0);
        let drive = |name: &str, full: f32, about: &str| Entry { name: name.into(), path: format!("{}\\", &name[name.len() - 3..name.len() - 1]).into(), folder: true, full: Some(full), about: about.into(), ..Default::default() };
        let mut all = vec![drive("Windows (C:)", 0.96, "9.4 GB free of 237 GB\nLocal disk  ·  NTFS"), drive("Work (E:)", 0.41, "549 GB free of 931 GB\nLocal disk  ·  NTFS"), drive("Camera (F:)", 0.08, "58 GB free of 64 GB\nRemovable  ·  exFAT")];
        for (name, mark) in [("Home", "\u{e80f}"), ("Desktop", "\u{e7f4}"), ("Documents", "\u{e8a5}"), ("Downloads", "\u{e896}"), ("Pictures", "\u{e91b}"), ("Music", "\u{e8d6}"), ("Videos", "\u{e714}")] {
            all.push(Entry { mark, ..entry(name, true) });
        }
        all.push(Entry { name: "Network".into(), path: pc::NETWORK.into(), folder: true, ..Default::default() });
        all.push(Entry { name: "Recycle Bin".into(), path: pc::BIN.into(), folder: true, size: 3, ..Default::default() });
        let mut f = Files::new(pc::THIS_PC.into(), Canvas::new(1470, 930, 144).unwrap());
        f.arrive(pc::THIS_PC.into(), Ok(all), t, &[], false);
        f.ready = true;
        assert_eq!((f.title().as_str(), f.drives()), ("This PC", 3));
        // Nothing covers anything else, and each can be pressed.
        for i in 0..f.shown.len() {
            let r = f.cell(i);
            assert!((0..i).all(|k| { let o = f.cell(k); r.left >= o.right || r.right <= o.left || r.top >= o.bottom || r.bottom <= o.top }), "{i}");
        }
        // Down from the last row of cards comes to the folders, up goes back.
        f.picked = Some(0);
        f.step_choice(0, 9);
        assert!(f.picked.unwrap() > 9, "{:?}", f.picked);
        f.step_choice(0, -9);
        assert!(f.picked.unwrap() < 2);
        settle(&mut f);
        f.draw(t, &[]);
        keep("this-pc", 1470, 930, f.canvas.pixels());
        for (w, h) in [(300, 200), (560, 360), (2600, 500)] {
            f.resized(Canvas::new(w, h, 96).unwrap());
            f.step_choice(0, 40);
            settle(&mut f);
            f.draw(t, &[]);
        }
        // Back from a drive its card is chosen.
        f.going = Some(("C:\\".into(), Way::Open, None));
        f.arrive("C:\\".into(), Ok(vec![]), t, &[], false);
        f.going = Some((pc::THIS_PC.into(), Way::Up, None));
        f.arrive(pc::THIS_PC.into(), Ok(vec![drive("Windows (C:)", 0.5, "a\nb")]), t, &[], false);
        assert_eq!(f.picked, Some(0));
    }

    #[test]
    fn history_and_filter() {
        let t = theme(2);
        let mut f = files(9);
        f.filter = "ITEM 7".into();
        f.apply_filter();
        assert_eq!((f.shown.clone(), f.chosen().unwrap().name.as_str()), (vec![7], "item 7"));
        let go = |f: &mut Files, path: &str, way| {
            f.going = Some((path.into(), way, None));
            f.arrive(path.into(), Ok(vec![entry("b", true)]), t, &[], true);
            assert!(f.turn.is_some());
            assert_eq!(f.hit(300, 100), None); // nothing to press while it turns
            settle(f);
        };
        go(&mut f, "C:\\a\\b", Way::Open);
        assert_eq!((f.back.len(), f.filter.as_str()), (1, ""));
        go(&mut f, "C:\\a", Way::Back);
        assert_eq!((f.back.len(), f.forward.len(), f.chosen().unwrap().name.as_str()), (0, 1, "b")); // where we came from
        go(&mut f, "C:\\a\\b", Way::Forward);
        assert_eq!((f.back.len(), f.forward.len()), (1, 0));
    }

    #[test]
    fn a_preview_may_arrive_while_it_turns() {
        let t = theme(1);
        let mut f = files(9);
        f.going = Some(("C:\\a\\b".into(), Way::Open, None));
        f.arrive("C:\\a\\b".into(), Ok(vec![entry("photo", false)]), t, &[], true);
        let before = f.turn.as_ref().unwrap().sheet.clone();
        f.icons.insert("C:\\a\\photo".into(), Some(Image { width: 2, height: 2, pixels: vec![0xffff0000; 4] }));
        f.draw(t, &[]);
        assert!(f.turn.as_ref().unwrap().sheet != before);
        settle(&mut f);
    }

    #[test]
    fn small_windows_and_errors_are_safe() {
        let t = theme(1);
        for (w, h) in [(1, 1), (120, 40), (200, 90), (3000, 200)] {
            let mut f = files(40);
            f.resized(Canvas::new(w, h, 144).unwrap());
            f.draw(t, &[]);
            f.step_choice(0, 3);
            settle(&mut f);
        }
        let mut f = files(0);
        f.arrive("C:\\x".into(), Err("Windows does not allow it".into()), t, &[], true);
        assert!(f.chosen().is_none());
        f.step_choice(1, 0);
    }

    #[test]
    fn names() {
        let names = |p: &str| steps(Path::new(p)).into_iter().map(|s| s.0).collect::<Vec<_>>();
        assert_eq!(names("E:\\2026\\REA"), ["This PC", "E:", "2026", "REA"]);
        assert_eq!(steps(Path::new("E:\\2026"))[1].1, Path::new("E:\\"));
        assert_eq!([size_text(1), size_text(1536), size_text(5_000_000), size_text(3 << 40)], ["1 byte", "1.5 KB", "4.8 MB", "3.0 TB"]);
    }
}
