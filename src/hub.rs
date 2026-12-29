//! The Hub: the desktop falls back into space, open windows float in front of it and all
//! apps hang on a curved wall that turns. No window code here, only places and drawing.
use crate::{calc::*, canvas::*, gpu::*, motion::*, open::Window, rank, theme::Theme, worker::App};
use std::collections::HashMap;
use windows::Win32::{Foundation::RECT, Graphics::Gdi::*};

const ROWS: usize = 3;
const TILE: f32 = 128.0;
const PITCH: f32 = 140.0;
pub const ICON: i32 = 56;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    App(usize),
    Card(usize),
    CloseCard(usize),
    Answer,
}

#[derive(Clone, Copy, Default)]
struct Place {
    x: f32,
    y: f32,
    z: f32,
    yaw: f32,
}

#[derive(Default)]
struct Tile {
    texture: Option<Texture>,
    with_icon: bool,
    at: Option<Place>,
    lift: f32,
}

struct Card {
    id: isize,
    title: String,
    texture: Option<Texture>,
    /// Width by height of the picture.
    shape: f32,
    at: Option<Place>,
    lift: f32,
}

pub struct Hub {
    pub apps: Option<Vec<App>>, // None while they load
    pub icons: HashMap<String, Option<Image>>,
    pub query: String,
    /// The name of the assistant, who gets what is no app.
    pub helper: String,
    pub found: Vec<usize>,
    pub at: usize,
    pub answer: Option<Answer>,
    pub note: Option<String>,
    pub hover: Option<Hit>,
    /// 0 is the plain desktop, 1 the open hub.
    pub open: f32,
    pub opening: bool,
    turn: f32,
    turn_to: f32,
    tiles: HashMap<String, Tile>,
    cards: Vec<Card>,
    desk: Option<Texture>,
    space: Backdrop,
    head: Option<Texture>,
    head_said: String,
    pub size: (f32, f32),
    pub scale: f32,
    /// Where the pointer pulls the view, -1 to 1.
    pub lean: (f32, f32),
    leaning: (f32, f32),
    pub core: (f32, f32),
    time: f32,
}

/// How far away it is, how it is drawn, and which window (true) or app (false) it is.
type Shown = (f32, Quad, Option<(bool, usize)>);

impl Default for Hub {
    fn default() -> Self {
        Self {
            apps: None,
            icons: HashMap::new(),
            query: String::new(),
            helper: String::new(),
            found: vec![],
            at: 0,
            answer: None,
            note: None,
            hover: None,
            open: 0.0,
            opening: false,
            turn: 0.0,
            turn_to: 0.0,
            tiles: HashMap::new(),
            cards: vec![],
            desk: None,
            space: Backdrop::default(),
            head: None,
            head_said: String::new(),
            size: (1920.0, 1080.0),
            scale: 1.0,
            lean: (0.0, 0.0),
            leaning: (0.0, 0.0),
            core: (40.0, 30.0),
            time: 0.0,
        }
    }
}

impl Hub {
    pub fn search(&mut self) {
        self.found = rank::search(&self.query, self.apps.iter().flatten().map(|a| a.name.as_str()));
        self.answer = answer(&self.query);
        self.at = 0;
        self.note = None;
        self.turn_to = self.nearest_turn(0.0);
    }

    pub fn chosen(&self) -> Option<&App> {
        self.apps.as_ref()?.get(*self.found.get(self.at)?)
    }

    pub fn start(&mut self, desk: Option<Texture>, windows: &[Window]) {
        self.query.clear();
        self.search();
        self.turn = self.turn_to;
        self.hover = None;
        self.desk = desk;
        self.cards = windows.iter().map(|w| Card { id: w.id, title: w.title.clone(), texture: None, shape: 1.6, at: None, lift: 0.0 }).collect();
        self.tiles.clear();
        (self.open, self.opening, self.lean, self.leaning) = (0.0, true, (0.0, 0.0), (0.0, 0.0));
    }

    /// Forget all pictures: nothing of the hub stays on the card while it is closed.
    /// What was made on the old card is worthless on the new one.
    pub fn lost_card(&mut self) {
        self.space = Backdrop::default();
    }

    pub fn rest(&mut self) {
        self.tiles.clear();
        self.cards.clear();
        (self.desk, self.head) = (None, None);
        self.head_said.clear();
    }

    pub fn windows_changed(&mut self, windows: &[Window]) {
        self.cards.retain(|c| windows.iter().any(|w| w.id == c.id));
        self.hover = None;
    }

    pub fn card(&self, i: usize) -> Option<isize> {
        self.cards.get(i).map(|c| c.id)
    }

    /// The picture of a window has arrived, or there is none because it is put away.
    pub fn picture(&mut self, gpu: &Gpu, id: isize, image: Option<Image>, icon: Option<&Image>, folder: bool, t: &Theme) {
        let height = self.card_height();
        let dpi = (self.scale * 96.0) as i32;
        let Some(card) = self.cards.iter_mut().find(|c| c.id == id) else { return };
        let name = 30.0 * self.scale;
        if let Some(i) = &image {
            card.shape = (i.width as f32 / i.height as f32).clamp(0.5, 2.2);
        }
        let (w, h) = ((height * card.shape) as i32, (height + name) as i32);
        let Ok(mut c) = Canvas::new(w, h, dpi) else { return };
        c.clear(Some(t.side));
        let middle = (w as f32 / 2.0, height / 2.0);
        match (&image, icon) {
            (Some(i), _) => c.image(i, middle.0, middle.1, (w as f32).max(height), 1.0),
            _ if folder => c.folder(middle.0, middle.1, c.px(64) as f32, 0.6, t),
            (None, Some(i)) => c.image(i, middle.0, middle.1, c.px(48) as f32, 1.0),
            _ => {}
        }
        let strip = RECT { left: 0, top: height as i32, right: w, bottom: h };
        c.round(strip, 0, t.back, 255);
        c.text(&card.title, RECT { left: c.px(12), right: w - c.px(12), ..strip }, Font::Small, t.text, DT_LEFT);
        card.texture = gpu.texture(w, h, c.pixels(), true).ok();
    }

    fn card_height(&self) -> f32 {
        self.size.1 * 0.19
    }

    fn radius(&self) -> f32 {
        self.size.0 * 0.80
    }

    fn step_angle(&self) -> f32 {
        PITCH * self.scale / self.radius()
    }

    /// Columns to each side that the eye can take in.
    fn seen(&self) -> f32 {
        (self.size.0 * 0.40 / (PITCH * self.scale)).max(1.0)
    }

    fn columns(&self) -> usize {
        self.found.len().div_ceil(self.rows())
    }

    /// Few results stand in one row in front of you.
    fn rows(&self) -> usize {
        if self.found.len() <= 8 { 1 } else { ROWS }
    }

    fn nearest_turn(&self, to: f32) -> f32 {
        let last = self.columns().saturating_sub(1) as f32;
        let least = (last / 2.0).min(self.seen() - 0.5);
        to.clamp(least, (last - least).max(least))
    }

    pub fn turn_by(&mut self, by: f32) {
        self.turn_to = self.nearest_turn(self.turn_to + by);
    }

    pub fn move_by(&mut self, across: i32, down: i32) {
        if self.found.is_empty() {
            return;
        }
        let rows = self.rows() as i32;
        let (column, row) = (self.at as i32 / rows + across, (self.at as i32 % rows + down).clamp(0, rows - 1));
        let column = column.clamp(0, self.columns() as i32 - 1);
        self.at = ((column * rows + row) as usize).min(self.found.len() - 1);
        self.hover = None;
        let edge = self.seen() - 1.0;
        let column = column as f32;
        self.turn_to = self.nearest_turn(self.turn_to.clamp(column - edge, column + edge));
    }

    fn app_place(&self, i: usize) -> (Place, f32) {
        let rows = self.rows();
        let a = ((i / rows) as f32 - self.turn) * self.step_angle();
        let r = self.radius();
        let middle = if self.cards.is_empty() { 0.56 } else { 0.72 };
        let y = self.size.1 * middle + ((i % rows) as f32 - (rows as f32 - 1.0) / 2.0) * PITCH * self.scale;
        // You stand inside the wall: it comes nearer at the sides and faces you.
        (Place { x: self.size.0 / 2.0 + r * a.sin(), y, z: 230.0 - r * (1.0 - a.cos()) * 0.9, yaw: a * 0.9 }, a.abs())
    }

    fn card_place(&self, i: usize) -> (Place, f32) {
        let (height, gap) = (self.card_height(), 26.0 * self.scale);
        let widths: Vec<f32> = self.cards.iter().map(|c| height * c.shape).collect();
        let all: f32 = widths.iter().sum::<f32>() + gap * (widths.len() as f32 - 1.0);
        let fit = (self.size.0 * 0.90 / all).min(1.0);
        let before: f32 = widths[..i].iter().sum::<f32>() + gap * i as f32;
        let x = self.size.0 / 2.0 + (before + widths[i] / 2.0 - all / 2.0) * fit;
        let off = (x - self.size.0 / 2.0) / self.size.0;
        (Place { x, y: self.size.1 * 0.265, z: 120.0 - off * off * 500.0, yaw: off * 0.8 }, fit)
    }

    fn vanish(&self) -> (f32, f32) {
        (self.size.0 * (0.5 + 0.05 * self.leaning.0), self.size.1 * (0.5 + 0.05 * self.leaning.1))
    }

    fn on(&self, p: Place, w: f32, h: f32, x: f32, y: f32) -> Option<(f32, f32)> {
        let (cx, cy, s) = project(p.x, p.y, p.z, self.vanish());
        let (u, v) = ((x - cx) / (w * s * p.yaw.cos()) + 0.5, (y - cy) / (h * s) + 0.5);
        ((0.0..1.0).contains(&u) && (0.0..1.0).contains(&v)).then_some((u, v))
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if self.answer.is_some() && inside(self.head_area(), x as i32, y as i32) {
            return Some(Hit::Answer);
        }
        for (i, c) in self.cards.iter().enumerate() {
            let (p, fit) = self.card_place(i);
            let (w, h) = (self.card_height() * c.shape * fit, (self.card_height() + 30.0 * self.scale) * fit);
            if let Some((u, v)) = self.on(c.at.unwrap_or(p), w, h, x, y) {
                let corner = 34.0 * self.scale;
                return Some(if (1.0 - u) * w < corner && v * h < corner { Hit::CloseCard(i) } else { Hit::Card(i) });
            }
        }
        let size = PITCH * self.scale;
        (0..self.found.len()).find(|&i| {
            let (p, a) = self.app_place(i);
            a < 0.8 && self.on(p, size, size, x, y).is_some()
        }).map(Hit::App)
    }

    /// Where something stands on the screen, for the live test.
    pub fn where_is(&self, app: usize) -> (i32, i32) {
        let (x, y, _) = { let p = self.app_place(app).0; project(p.x, p.y, p.z, self.vanish()) };
        (x as i32, y as i32)
    }

    fn head_area(&self) -> RECT {
        let (w, h) = (760.0 * self.scale, 96.0 * self.scale);
        let (x, y) = ((self.size.0 - w) / 2.0, self.size.1 * 0.035);
        RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 }
    }

    /// The next moment. False once it has closed completely.
    pub fn step(&mut self, dt: f32) -> bool {
        self.time += dt;
        let length = if self.opening { 0.75 } else { 0.42 };
        self.open = (self.open + if self.opening { dt } else { -dt } / length).clamp(0.0, 1.0);
        approach(&mut self.turn, self.turn_to, dt, 9.0, 0.002);
        approach(&mut self.leaning.0, self.lean.0, dt, 5.0, 0.001);
        approach(&mut self.leaning.1, self.lean.1, dt, 5.0, 0.001);
        let toward = |at: &mut Option<Place>, to: Place, speed: f32| {
            let at = at.get_or_insert(to);
            for (v, t) in [(&mut at.x, to.x), (&mut at.y, to.y), (&mut at.z, to.z)] {
                approach(v, t, dt, speed, 0.2);
            }
            approach(&mut at.yaw, to.yaw, dt, speed, 0.001);
        };
        for i in 0..self.found.len() {
            let (to, a) = self.app_place(i);
            let lit = match self.hover {
                Some(Hit::App(h)) => h == i,
                None => self.at == i && self.answer.is_none(),
                _ => false,
            };
            let id = &self.apps.as_ref().expect("found among them")[self.found[i]].id;
            if a > 0.85 {
                if let Some(tile) = self.tiles.get_mut(id) {
                    tile.at = None;
                }
                continue;
            }
            let tile = self.tiles.entry(id.clone()).or_default();
            approach(&mut tile.lift, lit as u32 as f32, dt, 14.0, 0.01);
            // Neighbours do not arrive all at once, so a search looks like a flock.
            toward(&mut tile.at, to, 9.0 + (i * 7 % 5) as f32 * 1.6);
        }
        for i in 0..self.cards.len() {
            let to = self.card_place(i).0;
            let lit = matches!(self.hover, Some(Hit::Card(h) | Hit::CloseCard(h)) if h == i);
            approach(&mut self.cards[i].lift, lit as u32 as f32, dt, 14.0, 0.01);
            toward(&mut self.cards[i].at, to, 11.0);
        }
        self.opening || self.open > 0.0
    }

    fn ready_tile(&mut self, gpu: &Gpu, i: usize, t: &Theme) -> Option<String> {
        let app = &self.apps.as_ref()?[self.found[i]];
        let icon = self.icons.get(&app.id);
        let tile = self.tiles.get_mut(&app.id)?;
        let has = matches!(icon, Some(Some(_)));
        if tile.texture.is_none() || (has && !tile.with_icon) {
            let size = (TILE * self.scale) as i32;
            let mut c = Canvas::new(size, size, (self.scale * 96.0) as i32).ok()?;
            c.clear(None);
            let (mid, half) = (size / 2, c.px(ICON) / 2);
            let y = c.px(50);
            if let Some(Some(image)) = icon {
                c.image(image, mid as f32, y as f32, 2.0 * half as f32, 1.0);
            } else {
                c.round(RECT { left: mid - half, top: y - half, right: mid + half, bottom: y + half }, c.px(8), t.over, 20);
            }
            c.text(&app.name, RECT { left: c.px(8), top: c.px(90), right: size - c.px(8), bottom: c.px(116) }, Font::Small, t.text, DT_CENTER);
            tile.texture = gpu.texture(size, size, c.pixels(), true).ok();
            tile.with_icon = has;
        }
        icon.is_none().then(|| app.id.clone())
    }

    fn ready_head(&mut self, gpu: &Gpu, t: &Theme) {
        let blink = (self.time * 1.9) as i32 % 2 == 0;
        let said = format!("{}|{:?}|{:?}|{}|{}|{:x}", self.query, self.answer, self.note, self.found.len(), blink, t.accent);
        if said == self.head_said && self.head.is_some() {
            return;
        }
        let r = self.head_area();
        let Ok(mut c) = Canvas::new(r.right - r.left, r.bottom - r.top, (self.scale * 96.0) as i32) else { return };
        c.clear(None);
        let (w, line) = (c.width, RECT { left: 0, top: 0, right: c.width, bottom: c.px(58) });
        let full = c.text_width(&self.query, Font::Large);
        if self.query.is_empty() {
            c.text("type an app, a sum or “timer 10”", line, Font::Large, t.quiet, DT_CENTER);
        } else {
            c.text(&self.query, line, Font::Large, t.text, DT_CENTER);
            if blink {
                let x = (w / 2 + full / 2 + c.px(3)).min(w - c.px(3));
                c.round(RECT { left: x, top: c.px(17), right: x + c.px(2), bottom: c.px(42) }, 0, t.accent, 255);
            }
        }
        // A thread of light under the words, as long as they are.
        let long = (full as f32 * 0.6 + c.px(90) as f32).min(w as f32 / 2.0);
        let (mid, y0, thin) = (w as f32 / 2.0, c.px(56) as f32, c.px(1) as f32);
        c.shade(RECT { left: 0, top: c.px(50), right: w, bottom: c.px(62) }, |x, y| {
            let far = ((x - mid) / long).abs();
            let d = (y - y0).abs();
            (t.heat((x - mid) / long * 0.5 + 0.5), if far < 1.0 { (1.0 - far * far) * ((thin - d).clamp(0.0, 1.0) + 0.4 * (-d / (3.0 * thin)).exp()) } else { 0.0 })
        });
        let under = match (&self.answer, &self.note) {
            (Some(Answer::Sum(n)), _) => format!("= {n}   ·   Enter copies it"),
            (Some(Answer::Timer(s)), _) => format!("Enter starts a timer of {}", clock(*s)),
            (_, Some(note)) => note.clone(),
            _ if self.apps.is_none() => "reading your apps…".into(),
            _ if self.found.is_empty() => format!("press Enter to ask {}", self.helper),
            _ => String::new(),
        };
        let lit = self.answer.is_some();
        c.text(&under, RECT { left: 0, top: c.px(64), right: w, bottom: c.px(94) }, if lit { Font::Bold } else { Font::Small }, if lit { t.aura[2] } else { t.quiet }, DT_CENTER);
        self.head = gpu.texture(c.width, c.height, c.pixels(), false).ok();
        self.head_said = said;
    }

    /// Draw it all and return the apps in sight whose icons are still missing.
    pub fn draw(&mut self, stage: &Stage, t: &Theme) -> Vec<String> {
        let gpu = stage.gpu.clone();
        let e = smooth(self.open);
        let vanish = self.vanish();
        let colors = aura(t.aura);
        let base = Quad { view: [self.size.0, self.size.1, vanish.0, vanish.1], aura: colors, from: [0.0, 0.0, self.time, 0.0], ..Default::default() };
        let (w, h) = self.size;
        let space = Quad { size: [w, h, 0.0, (e * 6.0).min(1.0)], from: [0.0, 0.0, if self.space.still { 0.0 } else { self.time }, 0.0], ..base };
        self.space.prepare(&gpu, Kind::Space, &space);
        stage.begin();
        self.space.show(&gpu, &space);
        if self.desk.is_some() {
            let q = Quad {
                pos: [w / 2.0, h / 2.0 + 60.0 * e, 2300.0 * e, 0.22 * e * (1.0 + self.leaning.0)],
                size: [w, h, 0.30 * e, 1.0 - 0.35 * e],
                look: [0.7 * e, 40.0 * e, 2.6 * e, 0.62 * e],
                more: [0.0, 0.25 * e, 0.0, 0.0],
                ..base
            };
            gpu.draw(Kind::Card, &q, self.desk.as_ref());
        }
        // Everything comes out of the core, the farther the later.
        let from = self.core;
        let arrive = |p: Place, late: f32| {
            let k = 1.0 - (1.0 - (self.open * 1.7 - 0.25 - late * 0.45).clamp(0.0, 1.0)).powi(3);
            let mix = |a: f32, b: f32| a + (b - a) * k;
            (Place { x: mix(from.0, p.x), y: mix(from.1, p.y), z: mix(1500.0, p.z), yaw: mix(2.4, p.yaw) }, k)
        };
        let float = |i: usize| (self.time * 0.9 + i as f32 * 1.7).sin() * 3.0;
        let mut quads: Vec<Shown> = Vec::new();
        for i in 0..self.cards.len() {
            let c = &self.cards[i];
            let (to, fit) = self.card_place(i);
            let (p, k) = arrive(c.at.unwrap_or(to), i as f32 / self.cards.len() as f32);
            let (cw, ch) = (self.card_height() * c.shape * fit, (self.card_height() + 30.0 * self.scale) * fit);
            let z = p.z - 90.0 * c.lift;
            quads.push((z, Quad { pos: [p.x, p.y + float(i + 3), z, p.yaw], size: [cw, ch, 0.0, k], look: [0.15 + 0.85 * c.lift, 18.0 * self.scale, 0.0, 0.12 * (1.0 - c.lift)], more: [1.0, 0.35 + 0.65 * c.lift, 0.0, 0.0], ..base }, Some((true, i))));
        }
        let mut near = Vec::new();
        for i in 0..self.found.len() {
            let (to, a) = self.app_place(i);
            if a > 0.85 {
                continue;
            }
            near.push(i);
            let id = &self.apps.as_ref().expect("found among them")[self.found[i]].id;
            let (at, lift) = self.tiles.get(id).map_or((to, 0.0), |t| (t.at.unwrap_or(to), t.lift));
            let (p, k) = arrive(at, a);
            let side = 1.0 - smooth((a - 0.55) / 0.3);
            let z = p.z - 95.0 * lift;
            let size = TILE * self.scale;
            quads.push((z, Quad { pos: [p.x, p.y + float(i), z, p.yaw], size: [size, size, 0.0, k * side], look: [lift, 20.0 * self.scale, 0.0, 0.0], more: [0.55 + 0.35 * lift, 0.16 + 0.84 * lift, 0.0, 0.0], ..base }, Some((false, i))));
        }
        let missing: Vec<String> = near.into_iter().filter_map(|i| self.ready_tile(&gpu, i, t)).collect();
        self.ready_head(&gpu, t);
        quads.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, q, what) in &quads {
            let texture = match what {
                Some((true, i)) => self.cards[*i].texture.as_ref(),
                Some((false, i)) => self.tiles.get(&self.apps.as_ref().expect("found among them")[self.found[*i]].id).and_then(|t| t.texture.as_ref()),
                None => None,
            };
            gpu.draw(Kind::Card, q, texture);
        }
        if let Some(Hit::Card(i) | Hit::CloseCard(i)) = self.hover {
            self.draw_cross(&gpu, i, &quads, base, t);
        }
        let r = self.head_area();
        let (hw, hh) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        gpu.draw(Kind::Card, &Quad { pos: [r.left as f32 + hw / 2.0, r.top as f32 + hh / 2.0 - 30.0 * (1.0 - e), 0.0, 0.0], size: [hw, hh, 0.0, e * e], ..base }, self.head.as_ref());
        missing
    }

    fn draw_cross(&self, gpu: &Gpu, i: usize, quads: &[Shown], base: Quad, t: &Theme) {
        let Some((_, card, _)) = quads.iter().find(|q| q.2 == Some((true, i))) else { return };
        let size = (28.0 * self.scale) as i32;
        let Ok(mut c) = Canvas::new(size, size, (self.scale * 96.0) as i32) else { return };
        let lit = self.hover == Some(Hit::CloseCard(i));
        c.clear(None);
        let all = RECT { left: 0, top: 0, right: size, bottom: size };
        c.round(all, size / 2, if lit { 0xff3b5c } else { t.back }, 235);
        c.text("\u{e8bb}", all, Font::SmallIcon, 0xffffff, DT_CENTER);
        let Ok(texture) = gpu.texture(size, size, c.pixels(), false) else { return };
        let (x, y) = (card.size[0] / 2.0 - 18.0 * self.scale, -card.size[1] / 2.0 + 18.0 * self.scale);
        let q = Quad { pos: [card.pos[0] + x * card.pos[3].cos(), card.pos[1] + y, card.pos[2] + x * card.pos[3].sin() - 2.0, 0.0], size: [size as f32, size as f32, 0.0, card.size[3]], ..base };
        gpu.draw(Kind::Card, &q, Some(&texture));
    }
}

pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hub(n: usize) -> Hub {
        let apps = (0..n).map(|i| App { name: format!("App {i}"), id: i.to_string() }).collect();
        let mut h = Hub { apps: Some(apps), ..Default::default() };
        h.start(None, &[Window { id: 1, title: "One".into(), files: false }, Window { id: 2, title: "Two".into(), files: false }]);
        for _ in 0..400 {
            h.step(0.016);
        }
        h
    }

    #[test]
    fn the_chosen_app_is_in_sight_and_under_the_pointer() {
        let mut h = hub(150);
        for (x, y) in [(0, 0), (1, 0), (0, 2), (3, 0), (40, 0), (1, 0), (-1, -1), (0, -9), (-99, 0)] {
            h.move_by(x, y);
            for _ in 0..400 {
                h.step(0.016);
            }
            let (x, y) = h.where_is(h.at);
            assert!(x > 0 && x < 1920 && y > 0 && y < 1080, "app {} at {x},{y}", h.at);
            assert_eq!(h.hit(x as f32, y as f32), Some(Hit::App(h.at)));
        }
    }

    #[test]
    fn cards_can_be_picked_and_closed() {
        let mut h = hub(150);
        for i in 0..2 {
            let (p, _) = h.card_place(i);
            let (x, y, _) = project(p.x, p.y, p.z, h.vanish());
            assert_eq!(h.hit(x, y), Some(Hit::Card(i)));
        }
        h.windows_changed(&[Window { id: 2, title: "Two".into(), files: false }]);
        assert_eq!((h.card(0), h.card(1)), (Some(2), None));
    }

    #[test]
    fn searching_keeps_the_places_valid() {
        let mut h = hub(150);
        h.turn_by(1e9);
        h.query = "App 14".into();
        h.search();
        assert!(h.step(0.016) && h.chosen().unwrap().name == "App 14");
        h.query = "12*12".into();
        h.search();
        h.move_by(1, 1);
        assert_eq!(h.answer, Some(Answer::Sum("144".into())));
        assert!(h.step(0.016));
        h.opening = false;
        while h.step(0.05) {}
        assert_eq!(h.open, 0.0);
    }

    /// Draws the hub at several moments; look at the pictures with LUCIDESK_DUMP.
    #[test]
    fn draws_every_moment() {
        use crate::gpu::tests::{hidden, keep};
        let gpu = std::rc::Rc::new(Gpu::new().unwrap());
        let t = crate::theme::theme(0);
        let (w, h) = (1920, 1080);
        let stage = Stage::new(&gpu, hidden(), w, h).unwrap();
        let desk: Vec<u32> = (0..w * h).map(|i| { let (x, y) = (i % w, i / w); 0xff000000 | ((x * 60 / w) as u32) << 16 | ((y * 90 / h) as u32) << 8 | if (x / 60 + y / 60) % 2 == 0 { 120 } else { 90 } }).collect();
        let mut hub = hub(90);
        (hub.scale, hub.core) = (1.5, (57.0, 42.0));
        let windows: Vec<Window> = (1..5).map(|id| Window { id, title: format!("Window number {id}"), files: false }).collect();
        hub.start(gpu.texture(w, h, &desk, true).ok(), &windows);
        for i in 0..90u32 {
            let c = [0xff2f6bffu32, 0xffe8452f, 0xff23b26d, 0xfff2b035, 0xff8a4bff][i as usize % 5];
            hub.icons.insert(i.to_string(), Some(Image { width: 48, height: 48, pixels: vec![c; 48 * 48] }));
        }
        for id in 1..4 {
            hub.picture(&gpu, id, Some(Image { width: 700, height: 420, pixels: (0..700 * 420).map(|i| if i / 700 < 40 { 0xff30343c } else if i / 700 % 24 < 4 { 0xffb0b8c8 } else { 0xfff4f5f8 }).collect() }), None, false, &t);
        }
        hub.picture(&gpu, 4, None, None, true, &t);
        let mut last = vec![];
        for (name, steps) in [("start", 0), ("early", 12), ("half", 10), ("open", 80)] {
            for _ in 0..steps {
                hub.step(0.016);
            }
            hub.draw(&stage, &t);
            last = stage.read().unwrap();
            keep(&format!("hub-{name}"), w, h, &last);
            if name == "start" {
                // The first frame is the desktop itself, so nothing jumps.
                let far = last.iter().zip(&desk).filter(|(a, b)| (0..24).step_by(8).any(|s| ((**a >> s & 255) as i32 - (**b >> s & 255) as i32).abs() > 3)).count();
                assert!(far < 2000, "{far} pixels differ");
            }
            stage.end(false).unwrap();
        }
        assert!(last != desk);
        hub.query = "App 1".into();
        hub.search();
        for _ in 0..60 {
            hub.step(0.016);
        }
        hub.hover = Some(Hit::Card(1));
        hub.draw(&stage, &t);
        keep("hub-search", w, h, &stage.read().unwrap());
    }
}
