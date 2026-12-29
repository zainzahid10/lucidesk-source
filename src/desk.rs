//! The desktop: a living wallpaper with your own icons on glass. It is a window of ours
//! that lies above the desktop of Windows and below everything else, so nothing of Windows
//! is changed and it is all back the moment this one closes.
use super::*;
use files::Entry;
use std::path::Path;

const CELL: (f32, f32) = (108.0, 118.0);
/// A moment at which the sky looks good, for the lock screen.
pub const LOCK_TIME: f32 = 21.0;
const TILE: (f32, f32) = (100.0, 110.0);
const ICON: i32 = 48;
/// How large everything on the desktop is.
pub const SIZES: [(&str, f32); 3] = [("Medium icons", 1.0), ("Large icons", 1.35), ("Small icons", 0.8)];
/// Whether the sky moves at all. It stands still unless somebody wants it to.
pub static LIVE: AtomicBool = AtomicBool::new(false);
/// How long the sky keeps moving after the pointer last did.
const LIVELY: f32 = 8.0;

/// On battery the sky comes to rest much sooner.
fn lively() -> f32 {
    if !LIVE.load(Ordering::Relaxed) { 0.0 } else if crate::system::lean() { LIVELY.min(1.5) } else { LIVELY }
}
/// Shown above the other windows for now, because Windows was asked for the desktop.
static RAISED: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Tile {
    texture: Option<gpu::Texture>,
    with_icon: bool,
    lift: f32,
    at: Option<(f32, f32)>,
}

struct Drag {
    what: usize,
    from: (f32, f32),
    now: (f32, f32),
    moved: bool,
}

#[derive(Default)]
pub struct Desk {
    pub on: bool,
    /// Something it shows is new.
    pub stale: bool,
    /// Only the sky moves.
    calm: bool,
    stage: Option<Stage>,
    sky: gpu::Backdrop,
    entries: Vec<Entry>,
    icons: HashMap<PathBuf, Option<Image>>,
    tiles: HashMap<PathBuf, Tile>,
    /// Where things were put, by name.
    cells: HashMap<String, (i32, i32)>,
    hover: Option<usize>,
    pub picked: Option<usize>,
    drag: Option<Drag>,
    pointer: (f32, f32),
    lean: (f32, f32),
    life: f32, // seconds it stays awake
    time: f32,
    pace: f32,
    /// 0 is the desktop of Windows, 1 is ours.
    enter: f32,
    clock: Option<gpu::Texture>,
    clock_said: String,
    size: (f32, f32),
    /// The free part of the main screen, inside the stage.
    area: RECT,
    middle: (f32, f32),
    height: f32,
    /// Of the screen, and of the icons on it.
    base: f32,
    scale: f32,
    /// A place in SIZES
    pub size_at: usize,
}

fn name_of(e: &Entry) -> &str {
    let n = &e.name;
    n.strip_suffix(".lnk").or_else(|| n.strip_suffix(".url")).unwrap_or(n)
}

/// This PC, the Network and the Recycle Bin are not files.
fn is_place(p: &Path) -> bool {
    pc::name(p).is_some()
}

impl Desk {
    pub fn new(size: usize) -> Self {
        Self { size_at: size % SIZES.len(), ..Default::default() }
    }

    fn grid(&self) -> (i32, i32) {
        let (w, h) = ((self.area.right - self.area.left) as f32, (self.area.bottom - self.area.top) as f32);
        (((w / self.scale - 24.0) / CELL.0).max(1.0) as i32, ((h / self.scale - 20.0) / CELL.1).max(1.0) as i32)
    }

    fn center(&self, cell: (i32, i32)) -> (f32, f32) {
        let s = self.scale;
        (self.area.left as f32 + (12.0 + CELL.0 * (cell.0 as f32 + 0.5)) * s, self.area.top as f32 + (10.0 + CELL.1 * (cell.1 as f32 + 0.5)) * s)
    }

    /// The upper right belongs to the clock.
    fn free(&self, cell: (i32, i32)) -> bool {
        let (columns, rows) = self.grid();
        let from_right = (columns - 1 - cell.0) as f32 * CELL.0 * self.scale;
        let clock = from_right < 500.0 * self.base && (cell.1 as f32) * CELL.1 * self.scale < 200.0 * self.base && (self.area.right - self.area.left) as f32 > 860.0 * self.base;
        (0..columns).contains(&cell.0) && (0..rows).contains(&cell.1) && !clock
    }

    /// Everything gets a place of its own: where it was put, or the next free one.
    fn arrange(&mut self) {
        let names: Vec<String> = self.entries.iter().map(|e| e.name.clone()).collect();
        self.cells.retain(|n, _| names.contains(n));
        let mut taken: Vec<(i32, i32)> = Vec::new();
        let mut homeless = Vec::new();
        for n in &names {
            match self.cells.get(n).copied().filter(|c| self.free(*c) && !taken.contains(c)) {
                Some(c) => taken.push(c),
                None => homeless.push(n.clone()),
            }
        }
        let (columns, rows) = self.grid();
        let mut next = (0..columns).flat_map(|x| (0..rows).map(move |y| (x, y))).filter(|c| self.free(*c) && !taken.contains(c)).collect::<Vec<_>>().into_iter();
        for n in homeless {
            match next.next() {
                Some(c) => drop(self.cells.insert(n, c)),
                None => drop(self.cells.remove(&n)), // a very full desktop: the rest is in Files
            }
        }
    }

    fn place(&self, i: usize) -> Option<(f32, f32)> {
        self.cells.get(&self.entries.get(i)?.name).map(|c| self.center(*c))
    }

    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let (w, h) = (TILE.0 * self.scale / 2.0, TILE.1 * self.scale / 2.0);
        (0..self.entries.len()).find(|&i| self.place(i).is_some_and(|p| (x - p.0).abs() < w && (y - p.1).abs() < h))
    }

    pub fn chosen(&self) -> Option<&Entry> {
        self.entries.get(self.picked?)
    }

    fn listed(&mut self, entries: Vec<Entry>) {
        let picked = self.chosen().map(|e| e.path.clone());
        // The Recycle Bin looks different when something lies in it.
        for e in entries.iter().filter(|e| is_place(&e.path) && self.entries.iter().any(|o| o.path == e.path && (o.size > 0) != (e.size > 0))) {
            if let Some(t) = self.tiles.get_mut(&e.path) {
                t.texture = None;
            }
        }
        self.entries = entries;
        self.picked = self.entries.iter().position(|e| Some(&e.path) == picked.as_ref());
        (self.hover, self.drag) = (None, None);
        self.tiles.retain(|p, _| self.entries.iter().any(|e| e.path == *p));
        self.icons.retain(|p, _| self.entries.iter().any(|e| e.path == *p));
        self.arrange();
    }

    /// Let go of what was dragged: it takes the nearest cell, and what was there moves over.
    fn dropped(&mut self) -> bool {
        let Some(d) = self.drag.take().filter(|d| d.moved) else { return false };
        let Some(start) = self.place(d.what) else { return false };
        let to = (start.0 + d.now.0 - d.from.0, start.1 + d.now.1 - d.from.1);
        let (columns, rows) = self.grid();
        let near = (0..columns).flat_map(|x| (0..rows).map(move |y| (x, y))).filter(|c| self.free(*c)).min_by_key(|c| {
            let p = self.center(*c);
            (p.0 - to.0).hypot(p.1 - to.1) as i32
        });
        let Some(near) = near else { return false };
        let name = self.entries[d.what].name.clone();
        let old = self.cells.insert(name.clone(), near);
        let there = self.cells.iter().find(|(n, c)| **c == near && **n != name).map(|(n, _)| n.clone());
        if let (Some(other), Some(old)) = (there, old) {
            self.cells.insert(other, old);
        }
        if let Some(t) = self.tiles.get_mut(&self.entries[d.what].path) {
            t.at = Some(to);
        }
        true
    }

    fn step(&mut self, dt: f32) -> bool {
        let live = LIVE.load(Ordering::Relaxed);
        if !live && (self.time, self.lean) != (LOCK_TIME, (0.0, 0.0)) {
            // One picture, the same as on the lock screen, drawn once.
            (self.time, self.lean, self.pace, self.stale) = (LOCK_TIME, (0.0, 0.0), 0.0, true);
        }
        self.life = if self.sky.still || !live { 0.0 } else { (self.life - dt).max(0.0) };
        // The sky slows down gently instead of stopping.
        let mut moving = std::mem::take(&mut self.stale);
        moving |= motion::approach(&mut self.pace, (self.life > 0.0) as u32 as f32, dt, 2.0, 0.01);
        self.time += dt * self.pace;
        let entering = self.enter < 1.0;
        self.enter = (self.enter + dt / 1.8).min(1.0);
        moving |= entering | (self.pace > 0.0);
        let to = if self.life > 0.0 { ((self.pointer.0 - self.middle.0) / self.height, (self.pointer.1 - self.middle.1) / self.height) } else { (0.0, 0.0) };
        let leaning = motion::approach(&mut self.lean.0, to.0, dt, 3.0, 0.002) | motion::approach(&mut self.lean.1, to.1, dt, 3.0, 0.002);
        moving |= leaning;
        let mut busy = entering | leaning;
        for i in 0..self.entries.len() {
            let Some(home) = self.place(i) else { continue };
            let lit = (self.hover == Some(i) || self.picked == Some(i)) as u32 as f32;
            let drag = self.drag.as_ref().filter(|d| d.what == i && d.moved).map(|d| (home.0 + d.now.0 - d.from.0, home.1 + d.now.1 - d.from.1));
            let tile = self.tiles.entry(self.entries[i].path.clone()).or_default();
            busy |= motion::approach(&mut tile.lift, lit, dt, 13.0, 0.01);
            let at = tile.at.get_or_insert(home);
            match drag {
                Some(d) => *at = d,
                None => busy |= motion::approach(&mut at.0, home.0, dt, 14.0, 0.3) | motion::approach(&mut at.1, home.1, dt, 14.0, 0.3),
            }
        }
        self.calm = !busy && self.drag.is_none();
        moving | busy
    }

    fn ready_tile(&mut self, gpu: &Gpu, i: usize, t: &theme::Theme) -> Option<(PathBuf, bool)> {
        let e = &self.entries[i];
        let icon = self.icons.get(&e.path);
        let tile = self.tiles.entry(e.path.clone()).or_default();
        let has = matches!(icon, Some(Some(_)));
        if tile.texture.is_none() || (has && !tile.with_icon) {
            let s = self.scale;
            let (w, h) = ((TILE.0 * s) as i32, (TILE.1 * s) as i32);
            let mut c = Canvas::new(w, h, (s * 96.0) as i32).ok()?;
            c.clear(None);
            let (x, y) = (w as f32 / 2.0, c.px(39) as f32);
            match icon {
                _ if is_place(&e.path) => c.emblem(&e.path, x, y, c.px(58) as f32, 0.5, e.size > 0, t),
                _ if e.folder => c.folder(x, y, c.px(56) as f32, 0.35, t),
                Some(Some(image)) => c.image(image, x, y, c.px(ICON) as f32, 1.0),
                _ => {}
            }
            let lines = c.wrap(name_of(e), w - c.px(8), canvas::Font::Small, 2);
            for (n, line) in lines.iter().enumerate() {
                let top = c.px(72 + n as i32 * 16);
                c.text(line, RECT { left: c.px(4), top, right: w - c.px(4), bottom: top + c.px(17) }, canvas::Font::Small, t.text, DT_CENTER);
            }
            tile.texture = gpu.texture(w, h, c.pixels(), true).ok();
            tile.with_icon = has;
        }
        (icon.is_none() && !e.folder && !is_place(&e.path)).then(|| (e.path.clone(), e.online_only || e.name.ends_with(".lnk")))
    }

    fn ready_clock(&mut self, gpu: &Gpu, t: &theme::Theme, time: &str, date: &str, hint: &str) {
        let said = format!("{time}|{date}|{hint}|{:x}", t.accent);
        if said == self.clock_said && self.clock.is_some() {
            return;
        }
        let s = self.base;
        let Ok(mut c) = Canvas::new((480.0 * s) as i32, (170.0 * s) as i32, (s * 96.0) as i32) else { return };
        c.clear(None);
        let w = c.width;
        c.text(time, RECT { left: 0, top: 0, right: w, bottom: c.px(92) }, canvas::Font::Huge, t.text, DT_RIGHT);
        c.text(date, RECT { left: 0, top: c.px(92), right: w, bottom: c.px(118) }, canvas::Font::Large, t.text, DT_RIGHT);
        c.text(hint, RECT { left: 0, top: c.px(124), right: w, bottom: c.px(146) }, canvas::Font::Small, canvas::mix(t.aura[2], 0xffffff, 60), DT_RIGHT);
        self.clock = gpu.texture(w, c.height, c.pixels(), false).ok();
        self.clock_said = said;
    }

    /// Draw it and return the icons that are still missing.
    fn draw(&mut self, t: &theme::Theme, said: (&str, &str, &str)) -> Vec<(PathBuf, bool)> {
        let Some(gpu) = self.stage.as_ref().map(|s| s.gpu.clone()) else { return vec![] };
        let missing: Vec<_> = (0..self.entries.len()).filter_map(|i| self.ready_tile(&gpu, i, t)).collect();
        self.ready_clock(&gpu, t, said.0, said.1, said.2);
        let stage = self.stage.as_ref().expect("looked at above");
        let (w, h) = self.size;
        let vanish = [self.middle.0, self.middle.1];
        let base = gpu::Quad { view: [w, h, vanish[0], vanish[1]], aura: gpu::aura(t.aura), from: [self.middle.0, self.middle.1, self.time, self.height], ..Default::default() };
        let world = gpu::Quad { size: [w, h, 0.0, motion::smooth(self.enter * 2.2)], more: [self.lean.0, self.lean.1, 0.0, 0.0], ..base };
        self.sky.prepare(&gpu, gpu::Kind::World, &world);
        stage.begin();
        self.sky.show(&gpu, &world);
        if let Some(clock) = &self.clock {
            let s = self.base;
            let (cw, ch) = ((480.0 * s).floor(), (170.0 * s).floor());
            let at = [self.area.right as f32 - 44.0 * s - cw / 2.0, self.area.top as f32 + 26.0 * s + ch / 2.0];
            gpu.draw(gpu::Kind::Card, &gpu::Quad { pos: [at[0].round(), at[1].round(), 0.0, 0.0], size: [cw, ch, 0.0, motion::smooth(self.enter * 2.0 - 0.9)], ..base }, Some(clock));
        }
        let mut order: Vec<usize> = (0..self.entries.len()).collect();
        let lift = |i: usize| self.tiles.get(&self.entries[i].path).map_or(0.0, |t| t.lift);
        order.sort_by(|a, b| lift(*a).total_cmp(&lift(*b)));
        for i in order {
            let (Some(home), Some(tile)) = (self.place(i), self.tiles.get(&self.entries[i].path)) else { continue };
            let (x, y) = tile.at.unwrap_or(home);
            let late = ((x - self.area.left as f32) + (y - self.area.top as f32)) / (w + h);
            let k = 1.0 - (1.0 - (self.enter * 1.9 - 0.5 - late * 0.4).clamp(0.0, 1.0)).powi(3);
            let l = tile.lift;
            // The tile leans toward the pointer like a coin on water.
            let near = |a: f32, b: f32, half: f32| ((a - b) / (half * self.scale)).clamp(-1.0, 1.0) * 0.32 * l;
            let q = gpu::Quad {
                pos: [x.round(), y.round(), 900.0 * (1.0 - k) - 46.0 * l, near(self.pointer.0, x, 50.0) + 1.6 * (1.0 - k)],
                size: [(TILE.0 * self.scale).floor(), (TILE.1 * self.scale).floor(), near(self.pointer.1, y, 55.0), k],
                look: [0.9 * l, 16.0 * self.scale, 0.0, 0.0],
                more: [0.16 + 0.6 * l, 0.05 + 0.95 * l, 0.0, 0.0],
                // They fly in from the depth of the screen, but lift straight up.
                view: [w, h, vanish[0] + (x - vanish[0]) * k, vanish[1] + (y - vanish[1]) * k],
                ..base
            };
            gpu.draw(gpu::Kind::Card, &q, tile.texture.as_ref());
        }
        missing
    }
}

fn kept_places() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_extension("places"))
}

fn save_places() {
    if let (Some(path), Some(text)) = (kept_places(), with(|s| s.desk.cells.iter().map(|(n, c)| format!("{},{}\t{n}\n", c.0, c.1)).collect::<String>())) {
        let _ = std::fs::write(path, text);
    }
}

fn read_places(text: &str) -> HashMap<String, (i32, i32)> {
    text.lines().filter_map(|l| {
        let (cell, name) = l.split_once('\t')?;
        let (x, y) = cell.split_once(',')?;
        Some((name.to_string(), (x.parse().ok()?, y.parse().ok()?)))
    }).collect()
}

/// Put our desktop over the one of Windows, or take it away again.
pub fn show(on: bool) {
    let Some((w, was)) = with(|s| (s.desk_window, s.desk.on)) else { return };
    unsafe {
        if !on {
            let _ = ShowWindow(w, SW_HIDE);
            with(|s| {
                let kept = std::mem::take(&mut s.desk.cells);
                s.desk = Desk { cells: kept, size_at: s.desk.size_at, ..Default::default() };
            });
            return;
        }
        if was {
            return;
        }
        if with(|s| s.desk.cells.is_empty()) == Some(true) {
            let kept = kept_places().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
            with(|s| s.desk.cells = read_places(&kept));
        }
        with(|s| {
            (s.desk.on, s.desk.enter, s.desk.life) = (true, 0.0, lively());
            let _ = s.jobs.send(Job::Desktop);
        });
        fit();
        // The first picture is clear glass, so the desktop of Windows melts into ours.
        draw(false, true);
        let _ = SetWindowPos(w, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    wake();
}

/// Cover all screens as they are now.
pub fn fit() {
    let Some((w, true)) = with(|s| (s.desk_window, s.desk.on)) else { return };
    unsafe {
        let (x, y, width, height) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        let mut area = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&mut area as *mut RECT).cast()), Default::default());
        let _ = SetWindowPos(w, HWND_BOTTOM, x, y, width, height, SWP_NOACTIVATE);
        with(|s| {
            let (size, base, d) = (s.hub.size, s.hub.scale, &mut s.desk);
            let scale = base * SIZES[d.size_at].1;
            if d.size != (width as f32, height as f32) {
                d.stage = None;
            }
            if d.scale != scale {
                d.tiles.clear();
                d.icons.clear();
                d.clock = None;
            }
            (d.size, d.base, d.scale) = ((width as f32, height as f32), base, scale);
            d.area = RECT { left: area.left - x, top: area.top - y, right: area.right - x, bottom: area.bottom - y };
            (d.middle, d.height) = ((size.0 / 2.0 - x as f32, size.1 / 2.0 - y as f32), size.1);
            d.arrange();
        });
    }
}

/// One frame. False when there is no graphics card for it. The sky alone is slow enough for
/// every second refresh of the screen, which halves the work.
pub fn draw(wait: bool, alone: bool) -> bool {
    let Some(gpu) = card() else { return false };
    let (time, date) = (time_text(PCWSTR::null()), time_text(w!("dddd, d MMMM")));
    with(|s| {
        if !s.desk.on {
            return false;
        }
        if s.desk.stage.is_none() {
            s.desk.stage = Stage::new(&gpu, s.desk_window, s.desk.size.0 as i32, s.desk.size.1 as i32).ok();
            // Pictures belong to the card they were made on.
            s.desk.sky = Default::default();
            s.desk.tiles.values_mut().for_each(|t| t.texture = None);
            s.desk.clock = None;
        }
        let hint = s.talk.hint();
        let missing = s.desk.draw(&s.theme, (&time, &date, &hint));
        let size = (ICON as f32 * s.desk.scale) as i32;
        for (path, icon_only) in missing {
            s.desk.icons.insert(path.clone(), None); // ask once
            let _ = s.pictures.send(Job::DeskIcon(path, size, icon_only));
        }
        s.desk.stage.as_ref().is_some_and(|x| x.show(if !wait { 0 } else if !(s.desk.calm && alone) { 1 } else if crate::system::lean() { 4 } else { 2 }).is_ok())
    }) == Some(true)
}

pub fn step(dt: f32) -> bool {
    with(|s| s.desk.on && s.desk.step(dt)) == Some(true)
}

pub fn new_colours() {
    with(|s| {
        s.desk.tiles.values_mut().for_each(|t| t.texture = None);
        s.desk.stale = true;
    });
}

pub fn lost_card() {
    with(|s| {
        (s.desk.stage, s.desk.stale) = (None, true);
        s.desk.clock = None;
        s.desk.tiles.values_mut().for_each(|t| t.texture = None);
    });
}

pub fn arrived(entries: Vec<Entry>) {
    with(|s| {
        if s.desk.on {
            s.desk.listed(entries);
            s.desk.stale = true;
        }
    });
}

pub fn icon_arrived(path: PathBuf, image: Option<Image>) {
    with(|s| {
        s.desk.icons.insert(path, image);
        s.desk.stale = true;
    });
}

/// Another window came to the front, or Windows was asked to show the desktop (Win+D).
pub fn front_changed(front: HWND) {
    let Some((w, true)) = with(|s| (s.desk_window, s.desk.on)) else { return };
    if front == w {
        return;
    }
    unsafe {
        let mut class = [0u16; 32];
        let n = GetClassNameW(front, &mut class) as usize;
        let desktop = matches!(String::from_utf16_lossy(&class[..n]).as_str(), "Progman" | "WorkerW");
        if RAISED.swap(desktop, Ordering::Relaxed) != desktop {
            let put = |after| drop(SetWindowPos(w, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE));
            if desktop {
                // Windows does not let a program in the background go to the top. Up among the
                // windows that always stay on top, and down again, it may.
                put(HWND_TOPMOST);
                put(HWND_NOTOPMOST);
            } else {
                put(HWND_BOTTOM);
            }
        }
    }
}

fn open(i: usize) {
    let Some(Some((path, folder))) = with(|s| s.desk.entries.get(i).map(|e| (e.path.clone(), e.folder))) else { return };
    if folder || is_place(&path) {
        open_files(Some(path));
    } else {
        with(|s| s.jobs.send(Job::Open(path.to_string_lossy().into_owned())));
        if let Some(Some(at)) = with(|s| s.desk.place(i).map(|p| (p, s.desk.scale))) {
            let (x, y) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN) as f32 + at.0 .0, GetSystemMetrics(SM_YVIRTUALSCREEN) as f32 + at.0 .1) };
            let (w, h) = (TILE.0 * at.1 / 2.0, TILE.1 * at.1 / 2.0);
            play(None, RECT { left: (x - w) as i32, top: (y - h) as i32, right: (x + w) as i32, bottom: (y + h) as i32 }, Play::Pulse(90.0 * at.1), || ());
        }
    }
}

/// The folder of the desktop.
fn folder() -> Option<PathBuf> {
    with(|s| s.places.iter().find(|p| p.name == "Desktop").map(|p| p.path.clone())).flatten()
}

/// Put everything in one order from the upper left on. The places stay where they are.
fn sort(by: files::Order) {
    with(|s| {
        let d = &mut s.desk;
        let mut all: Vec<Entry> = d.entries.iter().filter(|e| !is_place(&e.path)).cloned().collect();
        files::put_in_order(&mut all, files::Order::Name);
        let (places, _): (Vec<Entry>, Vec<Entry>) = d.entries.iter().cloned().partition(|e| is_place(&e.path));
        files::put_in_order(&mut all, by);
        let names: Vec<String> = places.iter().chain(&all).map(|e| e.name.clone()).collect();
        let (columns, rows) = d.grid();
        let free: Vec<(i32, i32)> = (0..columns).flat_map(|x| (0..rows).map(move |y| (x, y))).filter(|c| d.free(*c)).collect();
        d.cells = names.into_iter().zip(free).collect();
        d.stale = true;
    });
    save_places();
    wake();
}

/// Read it again, and every icon with it.
fn refresh() {
    with(|s| {
        s.desk.icons.clear();
        s.desk.tiles.values_mut().for_each(|t| (t.texture, t.with_icon) = (None, false));
        (s.desk.stale, s.desk.enter) = (true, 0.55); // it blinks, so one sees that it was done
        s.jobs.send(Job::Desktop)
    });
    wake();
}

fn delete_chosen() {
    if let Some(Some(path)) = with(|s| s.desk.chosen().map(|e| e.path.clone())) {
        if !is_place(&path) {
            with(|s| s.changes.send(Job::Change(Change::Delete(path))));
        }
    }
}

pub unsafe extern "system" fn desk_proc(w: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = (low(lp) as f32, high(lp) as f32);
    match message {
        WM_WINDOWPOSCHANGING if !RAISED.load(Ordering::Relaxed) => {
            let p = &mut *(lp.0 as *mut WINDOWPOS);
            p.hwndInsertAfter = HWND_BOTTOM;
            p.flags &= !SWP_NOZORDER;
        }
        WM_ACTIVATE => refresh_soon(),
        WM_CLOSE => {} // Alt+F4 on the desktop must not leave Windows half changed
        WM_MOUSEMOVE => {
            track(w);
            with(|s| {
                let d = &mut s.desk;
                (d.pointer, d.life) = (at, lively());
                if let Some(drag) = &mut d.drag {
                    drag.now = at;
                    drag.moved |= (at.0 - drag.from.0).hypot(at.1 - drag.from.1) > 6.0 * d.scale;
                } else {
                    d.hover = d.hit(at.0, at.1);
                }
            });
            wake();
        }
        WM_MOUSELEAVE => {
            with(|s| s.desk.hover = None);
            wake();
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            with(|s| {
                let d = &mut s.desk;
                d.picked = d.hit(at.0, at.1);
                d.drag = d.picked.filter(|_| message == WM_LBUTTONDOWN).map(|what| Drag { what, from: at, now: at, moved: false });
            });
            if message == WM_LBUTTONDOWN {
                SetCapture(w);
            }
            wake();
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            if with(|s| s.desk.dropped()) == Some(true) {
                save_places();
            }
            wake();
        }
        WM_CAPTURECHANGED => drop(with(|s| s.desk.drag = None)),
        WM_LBUTTONDBLCLK => {
            if let Some(Some(i)) = with(|s| s.desk.hit(at.0, at.1)) {
                open(i);
            }
        }
        WM_RBUTTONUP => {
            let chosen = with(|s| s.desk.chosen().map(|e| (s.desk.picked, e.path.clone()))).flatten();
            match chosen {
                Some((Some(i), path)) => {
                    let _ = i;
                    let more = if is_place(&path) { String::new() } else { format!("|{CMD_CUT}=Cut|{CMD_COPY}=Copy|{CMD_DELETE}=Move to the Recycle Bin\tDel|{CMD_REVEAL}=Show in File Explorer") };
                    file_menu(w, path, &format!("{CMD_OPEN}=Open|~{more}"), false);
                }
                _ => {
                    let sizes: Vec<String> = [1, 0, 2].iter().map(|&i| format!("{}{}={}", if with(|s| s.desk.size_at) == Some(i) { "*" } else { "" }, CMD_SIZE + i, SIZES[i].0)).collect();
                    let spec = format!(
                        ">View|{}|-|{}{CMD_LIVE}=Moving wallpaper|<|{}|{CMD_REFRESH}=Refresh\tF5|-|{}{CMD_NEW}=New folder|~|{CMD_FILES}=Open the desktop in Files|{CMD_TERMINAL}=Open a terminal here|-|{CMD_AURA}=Next aura|{CMD_SCREEN}=Display settings|{CMD_ASK}=Ask the assistant|{CMD_LOCK}=Lock the screen|{CMD_SETUP}=Setup…",
                        sizes.join("|"),
                        if LIVE.load(Ordering::Relaxed) { "*" } else { "" },
                        order_words(None),
                        paste_word()
                    );
                    if let Some(d) = folder() {
                        file_menu(w, d, &spec, true);
                    }
                }
            }
        }
        WM_MENU => match (wp.0, with(|s| s.desk.picked).flatten()) {
            (CMD_REFRESH, _) => refresh(),
            (n, _) if (CMD_SORT..CMD_SORT + files::ORDERS.len()).contains(&n) => sort(files::ORDERS[n - CMD_SORT].1),
            (n, _) if (CMD_SIZE..CMD_SIZE + SIZES.len()).contains(&n) => {
                with(|s| s.desk.size_at = n - CMD_SIZE);
                fit();
                with(|s| s.desk.stale = true);
                save_choices();
                wake();
            }
            (CMD_LIVE, _) => {
                LIVE.fetch_xor(true, Ordering::Relaxed);
                with(|s| (s.desk.life, s.desk.stale) = (lively(), true));
                save_choices();
                wake();
            }
            (CMD_AURA, _) => touch(Touch::Aura),
            (CMD_FILES, _) => open_files(folder()),
            (CMD_TERMINAL, _) => terminal(folder()),
            (CMD_SCREEN, _) => drop(with(|s| s.jobs.send(Job::Open("ms-settings:display".into())))),
            (CMD_LOCK, _) => drop(LockWorkStation()),
            (CMD_ASK, _) => assist::call(),
            (CMD_SETUP, _) => show_panel(Kind::Setup),
            (CMD_NEW, _) => {
                if let Some(d) = folder() {
                    with(|s| s.changes.send(Job::Change(Change::NewFolder(d))));
                }
            }
            (CMD_PASTE, _) => {
                if let (Some(d), Ok((files, cut))) = (folder(), clip::files(w)) {
                    if cut {
                        clip::clear(w);
                    }
                    with(|s| s.changes.send(Job::Change(if cut { Change::Move(files, d) } else { Change::Copy(files, d) })));
                }
            }
            (what @ (CMD_COPY | CMD_CUT), _) => {
                if let Some(Some(path)) = with(|s| s.desk.chosen().map(|e| e.path.clone())) {
                    if clip::set_file(w, &path, what == CMD_CUT).is_err() {
                        flash(Middle::Note("The clipboard is busy, try again".into()), 3);
                    }
                }
            }
            (CMD_OPEN, Some(i)) => open(i),
            (CMD_REVEAL, Some(i)) => drop(with(|s| s.jobs.send(Job::Reveal(s.desk.entries[i].path.clone())))),
            (CMD_DELETE, _) => delete_chosen(),
            _ => {}
        },
        WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
            VK_DELETE => delete_chosen(),
            VK_F5 => refresh(),
            _ => {}
        },
        WM_CHAR => match wp.0 as u16 {
            13 => {
                if let Some(Some(i)) = with(|s| s.desk.picked) {
                    open(i);
                }
            }
            // Just start typing: the Hub takes it from here.
            unit if unit > 32 => {
                show_hub();
                with(|s| {
                    type_unit(&mut s.hub.query, &mut s.half, unit);
                    s.hub.search();
                });
            }
            _ => {}
        },
        WM_WHERE => {
            let p = with(|s| s.desk.place(wp.0)).flatten().unwrap_or_default();
            return LRESULT(((p.1 as isize) << 16) | p.0 as isize);
        }
        _ => return DefWindowProcW(w, message, wp, lp),
    }
    LRESULT(0)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A desktop for the film, not yet dressed.
    pub fn film(gpu: &std::rc::Rc<Gpu>, entries: Vec<Entry>, icons: Vec<(PathBuf, Option<Image>)>) -> Desk {
        let mut d = Desk { stage: Some(Stage::new(gpu, crate::gpu::tests::hidden(), 1920, 1080).unwrap()), area: RECT { left: 0, top: 0, right: 1920, bottom: 996 }, ..desk(0) };
        d.listed(entries);
        d.icons = icons.into_iter().collect();
        d
    }

    pub fn film_frame(d: &mut Desk, dt: f32, t: &theme::Theme, pointer: (f32, f32)) -> Vec<u32> {
        (d.life, d.pointer) = (1.0, pointer);
        d.step(dt);
        d.draw(t, ("9:41", "Monday, 28 December", "Say “Hello Jarvis”, or press Ctrl+Alt+J"));
        let seen = d.stage.as_ref().unwrap().read().unwrap();
        d.stage.as_ref().unwrap().show(0).unwrap();
        seen
    }

    pub fn film_colours(d: &mut Desk) {
        d.tiles.values_mut().for_each(|t| t.texture = None);
    }

    fn entry(name: &str, folder: bool) -> Entry {
        Entry { name: name.into(), path: format!("C:\\Desk\\{name}").into(), folder, ..Default::default() }
    }

    fn desk(n: usize) -> Desk {
        let mut d = Desk { on: true, size: (1920.0, 1080.0), area: RECT { left: 0, top: 84, right: 1920, bottom: 1080 }, middle: (960.0, 540.0), height: 1080.0, scale: 1.5, ..Default::default() };
        d.listed((0..n).map(|i| entry(&format!("Thing {i}"), i % 3 == 0)).collect());
        d
    }

    #[test]
    fn everything_has_its_own_place() {
        for n in [0, 1, 30, 500] {
            let d = desk(n);
            let mut cells: Vec<_> = d.cells.values().collect();
            cells.sort();
            cells.dedup();
            assert_eq!(cells.len(), d.cells.len());
            assert!(n > 100 || d.cells.len() == n);
            for i in 0..n {
                if let Some((x, y)) = d.place(i) {
                    assert_eq!(d.hit(x, y), Some(i));
                }
            }
        }
    }

    #[test]
    fn dragging_swaps_and_is_remembered() {
        let mut d = desk(9);
        let (a, b) = (d.place(0).unwrap(), d.place(7).unwrap());
        d.drag = Some(Drag { what: 0, from: a, now: (b.0 + 9.0, b.1 - 9.0), moved: true });
        assert!(d.dropped());
        assert_eq!((d.place(0).unwrap(), d.place(7).unwrap()), (b, a));
        d.listed((0..9).rev().map(|i| entry(&format!("Thing {i}"), false)).collect());
        assert_eq!(d.place(8).unwrap(), b);
        // A click without a move changes nothing.
        d.drag = Some(Drag { what: 1, from: a, now: a, moved: false });
        assert!(!d.dropped());
        assert_eq!(read_places("3,4\tMy file.txt\nbroken\n"), HashMap::from([("My file.txt".to_string(), (3, 4))]));
    }

    /// Prints what a frame costs the processor, when LUCIDESK_SPEED is set.
    #[test]
    fn how_fast_it_draws() {
        if std::env::var("LUCIDESK_SPEED").is_err() {
            return;
        }
        let gpu = Gpu::new().unwrap();
        let mut d = desk(14);
        d.stage = Some(Stage::new(&gpu, crate::gpu::tests::hidden(), 1920, 1080).unwrap());
        d.life = 1000.0;
        let t = theme::theme(0);
        let time = |what: &str, f: &mut dyn FnMut()| {
            let began = Instant::now();
            (0..200).for_each(|_| f());
            println!("desk {what}: {:.2} ms", began.elapsed().as_secs_f32() * 5.0);
        };
        time("clock text", &mut || drop((time_text(PCWSTR::null()), time_text(w!("dddd, d MMMM")))));
        time("step", &mut || { d.step(0.016); });
        time("draw", &mut || drop(d.draw(&t, ("2:14", "Monday", "x"))));
        time("draw and show", &mut || { d.step(0.016); d.draw(&t, ("2:14", "Monday", "x")); d.stage.as_ref().unwrap().show(0).unwrap() });
        let cpu = || unsafe {
            let (mut a, mut b, mut kernel, mut user) = Default::default();
            windows::Win32::System::Threading::GetProcessTimes(windows::Win32::System::Threading::GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user).unwrap();
            (kernel.dwLowDateTime as u64 + user.dwLowDateTime as u64) as f32 / 10000.0
        };
        let before = cpu();
        for _ in 0..120 {
            d.step(0.016);
            d.draw(&t, ("2:14", "Monday", "x"));
            d.stage.as_ref().unwrap().show(1).unwrap();
        }
        println!("desk with waiting: {:.2} ms of processor a frame", (cpu() - before) / 120.0);
    }

    #[test]
    fn draws_and_comes_to_rest() {
        use crate::gpu::tests::{hidden, keep};
        let gpu = Gpu::new().unwrap();
        let mut d = desk(14);
        d.stage = Some(Stage::new(&gpu, hidden(), 1920, 1080).unwrap());
        let t = theme::theme(0);
        let shot = |d: &mut Desk, name: &str| {
            d.draw(&t, ("2:14", "Monday, 28 December", "Say “Hello Jarvis”, or press Ctrl+Alt+J"));
            keep(name, 1920, 1080, &d.stage.as_ref().unwrap().read().unwrap());
        };
        for (i, (path, size)) in [(pc::THIS_PC, 0), (pc::NETWORK, 0), (pc::BIN, 4)].into_iter().enumerate() {
            d.entries[i] = Entry { name: pc::name(Path::new(path)).unwrap().into(), path: path.into(), size, ..Default::default() };
        }
        d.arrange();
        for i in 0..14 {
            d.icons.insert(d.entries[i].path.clone(), Some(Image { width: 48, height: 48, pixels: vec![0xff2f6bff + i as u32 * 900; 48 * 48] }));
        }
        shot(&mut d, "desk-start");
        for _ in 0..50 {
            d.step(0.016);
        }
        shot(&mut d, "desk-half");
        (d.hover, d.pointer, d.life) = (Some(3), (150.0, 700.0), 1.0);
        for _ in 0..60 {
            d.step(0.016);
        }
        shot(&mut d, "desk-open");
        d.hover = None;
        assert!((0..4000).any(|_| !d.step(0.016)), "never rests");
    }
}
