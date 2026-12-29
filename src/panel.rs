//! The two panels of the bar: Control, and Time. What they show and where; no window code.
use crate::{canvas::*, hub::clock, motion::*, pages::{Mood, Setup, Talk}, system::*, theme::*};
use windows::Win32::{Foundation::RECT, Graphics::Gdi::*};

/// Clear room around the plate for its light.
const EDGE: i32 = 8;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Control,
    Time,
    Talk,
    Setup,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Touch {
    Wifi,
    Bluetooth,
    Airplane,
    Awake,
    WinKey,
    Aura,
    Volume,
    Mute,
    Light,
    Previous,
    Play,
    Next,
    Net(usize),
    MoreNets,
    MonthBack,
    MonthOn,
    Timer(u32),
    StopTimer,
    // The talk panel
    Mic,
    Aloud,
    Web,
    Always,
    Name,
    Language,
    ToSetup,
    // The setup
    Page(usize),
    PickAura(usize),
    Want(usize),
    Transform,
    GiveBack,
    PickModel(usize),
    Download,
    StopFetch,
    Use,
    Close,
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Day {
    pub year: i32,
    pub month: i32, // 1 to 12
    pub day: i32,
}

pub struct Panel {
    pub kind: Option<Kind>,
    pub spots: Vec<(Touch, RECT)>,
    pub glow: Glow<Touch>,
    pub dragged: Option<Touch>,
    /// The list of networks is open.
    pub nets: bool,
    /// Months away from this one.
    pub month: i32,
    /// Moving copies of the values shown, so that dials turn instead of jump.
    dials: [f32; 5],
    pub load: Vec<(f32, f32)>,
    /// Something it shows is new: draw it with the next frame.
    pub stale: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self { kind: None, spots: vec![], glow: Glow::default(), dragged: None, nets: false, month: 0, dials: [0.0; 5], load: vec![], stale: false }
    }
}

pub struct Show<'a> {
    pub now: &'a Now,
    pub art: Option<&'a Image>,
    pub theme: Theme,
    pub awake: bool,
    pub win_key: bool,
    pub aura: &'static str,
    pub time: &'a str,
    pub seconds: f32,
    pub today: Day,
    /// Seconds left and how much of it that is.
    pub timer: Option<(u64, f32)>,
    pub talk: &'a Talk,
    pub setup: &'a Setup,
    pub aura_at: usize,
    /// Seconds, for what lives.
    pub clock: f32,
}

impl Panel {
    pub fn height(&self) -> i32 {
        2 * EDGE + match self.kind { Some(Kind::Time) => 520, Some(Kind::Setup) => 572, _ => 604 }
    }

    pub fn width(&self) -> i32 {
        if self.kind == Some(Kind::Setup) { 572 } else { 420 }
    }

    pub fn open(&mut self, kind: Kind) {
        *self = Self { kind: Some(kind), load: std::mem::take(&mut self.load), ..Default::default() };
    }

    pub fn remember_load(&mut self, now: &Now) {
        if self.load.len() >= 60 {
            self.load.remove(0);
        }
        self.load.push((now.cpu, now.memory));
    }

    /// The orb lives; everything else rests until something changes.
    pub fn lives(&self, talk: &Talk, setup: &Setup) -> bool {
        match self.kind {
            Some(Kind::Talk) => talk.mood != Mood::Rest,
            Some(Kind::Setup) => setup.page == 0,
            _ => false,
        }
    }

    pub fn step(&mut self, dt: f32, now: &Now) -> bool {
        let to = [now.battery.map_or(1.0, |b| b.percent as f32 / 100.0), now.volume.unwrap_or(0.0), now.light.unwrap_or(0.0), now.cpu, now.memory];
        let mut moving = self.glow.step(dt);
        for (at, to) in self.dials.iter_mut().zip(to) {
            moving |= approach(at, to, dt, 11.0, 0.002);
        }
        moving
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Touch> {
        self.spots.iter().find(|s| inside(s.1, x, y)).map(|s| s.0)
    }

    /// How far along a slider the pointer is.
    pub fn along(&self, what: Touch, x: i32) -> Option<f32> {
        let r = self.spots.iter().find(|s| s.0 == what)?.1;
        Some(((x - r.left) as f32 / (r.right - r.left).max(1) as f32).clamp(0.0, 1.0))
    }

    pub fn draw(&mut self, c: &mut Canvas, s: &Show) {
        self.spots.clear();
        c.clear(None);
        let e = c.px(EDGE);
        let plate = RECT { left: e, top: e, right: c.width - e, bottom: c.height - e };
        c.plate(plate, c.px(26), &s.theme, s.theme.back, 0.985, 0.45);
        match self.kind {
            Some(Kind::Control) => self.control(c, s),
            Some(Kind::Time) => self.time(c, s),
            Some(Kind::Talk) => self.talk(c, s),
            Some(Kind::Setup) => self.setup(c, s),
            None => {}
        }
    }

    /// A box in units that do not depend on the screen, from the corner of the plate.
    pub fn place(c: &Canvas, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT { left: c.px(EDGE + x), top: c.px(EDGE + y), right: c.px(EDGE + x + w), bottom: c.px(EDGE + y + h) }
    }

    fn control(&mut self, c: &mut Canvas, s: &Show) {
        let (t, now) = (s.theme, s.now);
        let place = Self::place;

        // The battery, with the load of the computer as two thinner rings around it.
        let middle = place(c, 78, 76, 0, 0);
        let mid = (middle.left as f32, middle.top as f32);
        let px = |c: &Canvas, n: f32| n * c.dpi as f32 / 96.0;
        for (radius, value, a) in [(54.0, self.dials[4], 0), (47.0, self.dials[3], 2)] {
            c.ring(mid, px(c, radius), px(c, 2.5), 0.0, 1.0, |_| t.over, 0.07);
            c.ring(mid, px(c, radius), px(c, 2.5), 0.0, value, |_| t.aura[a], 0.9);
        }
        let low = now.battery.is_some_and(|b| b.percent <= 15 && !b.charging);
        c.ring(mid, px(c, 37.0), px(c, 7.0), 0.0, 1.0, |_| t.over, 0.08);
        c.ring(mid, px(c, 37.0), px(c, 7.0), 0.0, self.dials[0], |a| if low { 0xff3b5c } else { t.heat(a) }, 1.0);
        let words = |c: &mut Canvas, r: RECT, text: &str, font, color| c.text(text, r, font, color, DT_LEFT);
        match now.battery {
            Some(b) => {
                c.text(&format!("{}", b.percent), place(c, 48, 58, 60, 28), Font::Large, t.text, DT_CENTER);
                if b.charging {
                    c.text("\u{e945}", place(c, 48, 80, 60, 18), Font::SmallIcon, t.aura[2], DT_CENTER);
                }
                let left = match (b.charging, b.left) {
                    (true, _) => "charging".into(),
                    (_, Some(s)) => format!("about {} h {:02} min left", s / 3600, s / 60 % 60),
                    _ => "on battery".to_string(),
                };
                words(c, place(c, 152, 24, 250, 28), "Energy", Font::Large, t.text);
                words(c, place(c, 152, 50, 250, 20), &left, Font::Small, t.quiet);
            }
            None => {
                c.text("\u{ec48}", place(c, 48, 62, 60, 28), Font::Icon, t.text, DT_CENTER);
                words(c, place(c, 152, 24, 250, 28), "On mains power", Font::Large, t.text);
            }
        }
        // The last two minutes of processor use
        let graph = place(c, 152, 78, 236, 34);
        let (gh, n) = ((graph.bottom - graph.top) as f32, self.load.len());
        let wide = (graph.right - graph.left) as f32 / 60.0;
        for (i, (cpu, _)) in self.load.iter().enumerate() {
            let left = graph.right as f32 - (n - i) as f32 * wide;
            let r = RECT { left: left as i32, top: graph.bottom - (gh * cpu).max(1.0) as i32, right: (left + wide * 0.7).max(left + 1.0) as i32, bottom: graph.bottom };
            c.round(r, 0, t.heat(*cpu), 60 + (i * 170 / n.max(1)) as u32);
        }
        c.text(&format!("CPU {:.0}%", now.cpu * 100.0), place(c, 152, 112, 90, 18), Font::Tiny, t.aura[2], DT_LEFT);
        c.text(&format!("MEMORY {:.0}%", now.memory * 100.0), place(c, 230, 112, 120, 18), Font::Tiny, mix(t.aura[0], 0xffffff, 90), DT_LEFT);

        // Switches
        let network = now.network.as_deref();
        let state = |on: Option<bool>| match on { Some(true) => "on", Some(false) => "off", None => "not here" };
        let tiles = [
            (Touch::Wifi, "\u{e701}", "Wi-Fi", if now.wifi == Some(true) { network.unwrap_or("not connected") } else { state(now.wifi) }, now.wifi == Some(true)),
            (Touch::Bluetooth, "\u{e702}", "Bluetooth", state(now.bluetooth), now.bluetooth == Some(true)),
            (Touch::Airplane, "\u{e709}", "Airplane", state(Some(now.airplane())), now.airplane()),
            (Touch::Awake, "\u{e7b3}", "Stay awake", state(Some(s.awake)), s.awake),
            (Touch::WinKey, "\u{e765}", "Win key", if s.win_key { "opens the Hub" } else { "opens Windows" }, s.win_key),
            (Touch::Aura, "\u{e790}", "Aura", s.aura, true),
        ];
        for (i, (touch, icon, name, about, on)) in tiles.into_iter().enumerate() {
            let r = place(c, 16 + (i as i32 % 3) * 126, 146 + (i as i32 / 3) * 82, 118, 74);
            let glow = self.glow.level(touch);
            let body = if on { mix(t.field, t.heat(i as f32 % 3.0 / 2.0), 85) } else { t.field };
            c.plate(r, c.px(14), &t, body, 1.0, if on { 0.55 + 0.45 * glow } else { glow * 0.6 });
            c.text(icon, RECT { left: r.left + c.px(12), top: r.top + c.px(9), right: r.right, bottom: r.top + c.px(31) }, Font::Icon, if on { 0xffffff } else { t.quiet }, DT_LEFT);
            c.text(name, RECT { left: r.left + c.px(12), top: r.top + c.px(33), right: r.right - c.px(6), bottom: r.top + c.px(51) }, Font::Text, t.text, DT_LEFT);
            c.text(about, RECT { left: r.left + c.px(12), top: r.top + c.px(50), right: r.right - c.px(8), bottom: r.top + c.px(66) }, Font::Small, t.quiet, DT_LEFT);
            if touch == Touch::Wifi && now.wifi == Some(true) {
                let more = RECT { left: r.right - c.px(36), top: r.top + c.px(4), right: r.right - c.px(4), bottom: r.top + c.px(34) };
                c.text(if self.nets { "\u{e70e}" } else { "\u{e70d}" }, more, Font::SmallIcon, 0xffffff, DT_CENTER);
                self.spots.push((Touch::MoreNets, more));
            }
            self.spots.push((touch, r));
        }

        // Sliders of light
        for (i, (touch, icon, value, there)) in [
            (Touch::Volume, if now.muted { "\u{e74f}" } else { "\u{e767}" }, if now.muted { 0.0 } else { self.dials[1] }, now.volume.is_some()),
            (Touch::Light, "\u{e706}", self.dials[2], now.light.is_some()),
        ].into_iter().enumerate() {
            let y = 322 + i as i32 * 46;
            let button = place(c, 16, y, 36, 36);
            c.text(icon, button, Font::Icon, if there { t.text } else { mix(t.back, t.quiet, 90) }, DT_CENTER);
            let r = place(c, 60, y, 286, 36);
            self.slider(c, &t, r, value, there, self.glow.level(touch));
            let about = if there { format!("{:.0}", value * 100.0) } else { "–".into() };
            c.text(&about, place(c, 350, y, 44, 36), Font::Text, t.quiet, DT_CENTER);
            if there {
                self.spots.push((touch, r));
                if touch == Touch::Volume {
                    self.spots.push((Touch::Mute, button));
                }
            }
        }

        let lower = place(c, 16, 424, 370, 150);
        if self.nets && now.wifi == Some(true) {
            self.networks(c, s, lower);
        } else {
            self.music(c, s, lower);
        }
        if let Some(note) = &now.note {
            c.text(note, place(c, 20, 578, 364, 20), Font::Small, t.aura[2], DT_LEFT);
        }
    }

    fn slider(&self, c: &mut Canvas, t: &Theme, r: RECT, value: f32, there: bool, glow: f32) {
        const BARS: i32 = 44;
        let (w, mid) = ((r.right - r.left) as f32 / BARS as f32, (r.top + r.bottom) / 2);
        for i in 0..BARS {
            let at = (i as f32 + 0.5) / BARS as f32;
            let lit = there && at <= value;
            // The bars stand higher near the place that is held.
            let near = (1.0 - (at - value).abs() * 7.0).clamp(0.0, 1.0);
            let half = c.px(if lit { 7 } else { 4 }) + (near * near * c.px(7) as f32 * (0.55 + 0.45 * glow) * there as i32 as f32) as i32;
            let left = r.left + (i as f32 * w) as i32;
            c.round(RECT { left, top: mid - half, right: left + (w * 0.62).max(1.0) as i32, bottom: mid + half }, c.px(1), if lit { t.heat(at) } else { t.over }, if lit { 255 } else { 34 });
        }
    }

    fn music(&mut self, c: &mut Canvas, s: &Show, r: RECT) {
        let (t, dip) = (s.theme, c.px(1).max(1));
        c.plate(r, c.px(18), &t, t.field, 1.0, 0.1);
        let Some(m) = &s.now.media else {
            c.text("\u{e8d6}", RECT { bottom: r.top + c.px(84), top: r.top + c.px(30), ..r }, Font::BigIcon, t.quiet, DT_CENTER);
            c.text("Play something and it appears here", RECT { top: r.top + c.px(80), bottom: r.top + c.px(110), ..r }, Font::Small, t.quiet, DT_CENTER);
            return;
        };
        let size = c.px(118);
        let cover = RECT { left: r.left + c.px(16), top: r.top + c.px(16), right: r.left + c.px(16) + size, bottom: r.top + c.px(16) + size };
        c.plate(cover, c.px(12), &t, t.side, 1.0, 0.4);
        match s.art {
            Some(a) => c.image(a, (cover.left + cover.right) as f32 / 2.0, (cover.top + cover.bottom) as f32 / 2.0, (size - 6 * dip) as f32, 1.0),
            None => c.text("\u{e8d6}", cover, Font::BigIcon, t.quiet, DT_CENTER),
        }
        let left = cover.right + c.px(16);
        let line = |top: i32, bottom: i32, c: &Canvas| RECT { left, top: r.top + c.px(top), right: r.right - c.px(16), bottom: r.top + c.px(bottom) };
        c.text(&m.title, line(20, 46, c), Font::Bold, t.text, DT_LEFT);
        c.text(&m.artist, line(44, 66, c), Font::Small, t.quiet, DT_LEFT);
        for (i, (touch, icon)) in [(Touch::Previous, "\u{e892}"), (Touch::Play, if m.playing { "\u{e769}" } else { "\u{e768}" }), (Touch::Next, "\u{e893}")].into_iter().enumerate() {
            let b = RECT { left: left + i as i32 * c.px(58), top: r.top + c.px(84), right: left + i as i32 * c.px(58) + c.px(50), bottom: r.top + c.px(128) };
            let main = touch == Touch::Play;
            c.plate(b, c.px(12), &t, if main { t.aura[1] } else { t.side }, 1.0, self.glow.level(touch));
            c.text(icon, b, Font::Icon, if main { readable_on(t.aura[1]) } else { t.text }, DT_CENTER);
            self.spots.push((touch, b));
        }
    }

    fn networks(&mut self, c: &mut Canvas, s: &Show, r: RECT) {
        let t = s.theme;
        c.plate(r, c.px(18), &t, t.field, 1.0, 0.1);
        let nets = match &s.now.nets {
            Some(Ok(n)) if !n.is_empty() => n,
            other => {
                let why = if let Some(Err(e)) = other { e.as_str() } else { "Looking for networks…" };
                return c.text(why, r, Font::Small, t.quiet, DT_CENTER);
            }
        };
        for (i, n) in nets.iter().take(4).enumerate() {
            let row = RECT { left: r.left + c.px(10), top: r.top + c.px(8 + i as i32 * 34), right: r.right - c.px(10), bottom: r.top + c.px(40 + i as i32 * 34) };
            c.round(row, c.px(4), t.over, (self.glow.level(Touch::Net(i)) * 22.0) as u32);
            for bar in 0..4 {
                let lit = n.signal as i32 > bar * 25;
                let left = row.left + c.px(8 + bar * 5);
                c.round(RECT { left, top: row.bottom - c.px(9 + bar * 4), right: left + c.px(3), bottom: row.bottom - c.px(8) }, 0, if lit { t.heat(bar as f32 / 3.0) } else { t.over }, if lit { 255 } else { 40 });
            }
            c.text(&n.name, RECT { left: row.left + c.px(38), right: row.right - c.px(110), ..row }, Font::Text, t.text, DT_LEFT);
            let about = if n.connected { "connected" } else if n.known { "connect" } else { "needs a password" };
            c.text(about, RECT { left: row.right - c.px(110), right: row.right - c.px(8), ..row }, Font::Small, if n.connected { t.aura[2] } else { t.quiet }, DT_RIGHT);
            self.spots.push((Touch::Net(i), row));
        }
    }

    fn time(&mut self, c: &mut Canvas, s: &Show) {
        let t = s.theme;
        let place = Self::place;
        // Sixty marks that fill with the minute
        let middle = place(c, 202, 104, 0, 0);
        let mid = (middle.left as f32, middle.top as f32);
        let px = c.dpi as f32 / 96.0;
        let reach = 90.0 * px;
        c.shade(RECT { left: (mid.0 - reach) as i32, top: (mid.1 - reach) as i32, right: (mid.0 + reach) as i32, bottom: (mid.1 + reach) as i32 }, |x, y| {
            let (dx, dy) = (x - mid.0, y - mid.1);
            let (r, turn) = (dx.hypot(dy), (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0) * 60.0);
            let mark = turn.round();
            let across = (turn - mark).abs() / 60.0 * std::f32::consts::TAU * r;
            let from = if mark as i32 % 5 == 0 { 70.0 } else { 75.0 } * px;
            let cover = (px * 1.1 + 0.5 - across).clamp(0.0, 1.0) * (r - from + 0.5).clamp(0.0, 1.0) * (84.0 * px - r + 0.5).clamp(0.0, 1.0);
            let mark = mark % 60.0;
            if mark <= s.seconds { (t.heat(mark / 60.0), cover) } else { (t.over, cover * 0.12) }
        });
        let shown = s.timer.map_or(s.time.to_string(), |x| clock(x.0));
        c.text(&shown, place(c, 100, 72, 204, 44), Font::Large, t.text, DT_CENTER);
        c.text(if s.timer.is_some() { "TIMER" } else { "NOW" }, place(c, 100, 108, 204, 20), Font::Tiny, t.quiet, DT_CENTER);
        if let Some((_, part)) = s.timer {
            c.ring(mid, 94.0 * px, 3.0 * px, 0.0, 1.0, |_| t.over, 0.08);
            c.ring(mid, 94.0 * px, 3.0 * px, 0.0, part, |a| t.heat(a), 1.0);
        }

        // Timers
        let row: Vec<(Touch, String)> = if s.timer.is_some() { vec![(Touch::StopTimer, "Stop the timer".into())] } else { [5, 15, 25, 45].map(|m| (Touch::Timer(m), format!("{m} min"))).to_vec() };
        let wide = 372 / row.len() as i32;
        for (i, (touch, name)) in row.into_iter().enumerate() {
            let r = place(c, 16 + i as i32 * wide, 212, wide - 8, 34);
            c.plate(r, c.px(10), &t, t.field, 1.0, self.glow.level(touch));
            c.text(&name, r, Font::Text, t.text, DT_CENTER);
            self.spots.push((touch, r));
        }

        // The month
        let months = s.today.year * 12 + s.today.month - 1 + self.month;
        let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
        const NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        c.text(&format!("{} {year}", NAMES[month as usize - 1]), place(c, 24, 262, 240, 32), Font::Large, t.text, DT_LEFT);
        for (touch, icon, x) in [(Touch::MonthBack, "\u{e76b}", 316), (Touch::MonthOn, "\u{e76c}", 352)] {
            let r = place(c, x, 262, 32, 32);
            c.round(r, c.px(8), t.over, 10 + (self.glow.level(touch) * 26.0) as u32);
            c.text(icon, r, Font::SmallIcon, t.text, DT_CENTER);
            self.spots.push((touch, r));
        }
        for (i, name) in ["M", "T", "W", "T", "F", "S", "S"].into_iter().enumerate() {
            c.text(name, place(c, 20 + i as i32 * 52, 300, 52, 22), Font::Tiny, t.quiet, DT_CENTER);
        }
        let first = weekday(year, month, 1);
        for day in 1..=days(year, month) {
            let at = first + day - 1;
            let r = place(c, 20 + at % 7 * 52, 324 + at / 7 * 31, 52, 29);
            let today = s.today == Day { year, month, day };
            if today {
                c.plate(RECT { left: r.left + c.px(6), right: r.right - c.px(6), ..r }, c.px(8), &t, t.aura[1], 1.0, 0.8);
            }
            c.text(&day.to_string(), r, if today { Font::Bold } else { Font::Text }, if today { readable_on(t.aura[1]) } else if at % 7 > 4 { t.quiet } else { t.text }, DT_CENTER);
        }
    }
}

fn days(year: i32, month: i32) -> i32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Monday is 0.
fn weekday(year: i32, month: i32, day: i32) -> i32 {
    let (y, m) = if month < 3 { (year - 1, month + 12) } else { (year, month) };
    (day + 13 * (m + 1) / 5 + y + y / 4 - y / 100 + y / 400 + 5).rem_euclid(7)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show<'a>(now: &'a Now, talk: &'a Talk, setup: &'a Setup) -> Show<'a> {
        Show { talk, setup, aura_at: 0, clock: 1.2, now, art: None, theme: theme(0), awake: false, win_key: false, aura: "Ember", time: "1:03 pm", seconds: 33.0, today: Day { year: 2026, month: 12, day: 28 }, timer: None }
    }

    #[test]
    fn the_calendar_is_right() {
        assert_eq!(weekday(2026, 12, 28), 0); // a Monday
        assert_eq!(weekday(2000, 2, 29), 1);
        assert_eq!(weekday(2027, 1, 1), 4);
        assert_eq!([days(2024, 2), days(2100, 2), days(2000, 2), days(2026, 12)], [29, 28, 29, 31]);
    }

    #[test]
    fn everything_shown_can_be_touched() {
        let now = Now { volume: Some(0.5), wifi: Some(true), nets: Some(Ok(vec![Net { name: "Home".into(), signal: 70, known: true, connected: true }])), media: Some(Media { title: "Song".into(), ..Default::default() }), battery: Some(Battery { percent: 81, charging: true, left: None }), ..Default::default() };
        let mut p = Panel::default();
        let mut talk = Talk { model: Some(2), ..Default::default() };
        for (mine, text) in [(true, "open Chrome and set the volume to 30"), (false, "Opening Google Chrome. Volume 30."), (true, "whats the weather in London"), (false, "12 degrees in London, cloudy."), (true, "یہ کیا ہے؟"), (true, "give me one good reason to take a break"), (false, "Because a rested mind creates better inventions.")] {
            talk.add(mine, text);
        }
        talk.mood = Mood::Listening;
        let spec = crate::ai::Spec { cpu: "Intel Core i7-1185G7".into(), threads: 8, ram: 15.7, gpu: "Intel Iris Xe Graphics".into(), video: 0.1, free: 13.8 };
        let mut setup = Setup { first: true, wants: [true, true, false, true, true, true], model: 2, advice: spec.advice(), spec, ..Default::default() };
        for (kind, nets) in [(Kind::Control, false), (Kind::Control, true), (Kind::Time, false), (Kind::Talk, false), (Kind::Setup, false)] {
            p.open(kind);
            p.nets = nets;
            while p.step(0.016, &now) {}
            let mut c = Canvas::new(p.width() * 3 / 2, p.height() * 3 / 2, 144).unwrap();
            for month in [0, 1, -11, 30] {
                p.month = month;
                p.draw(&mut c, &show(&now, &talk, &setup));
            }
            setup.checks = vec![("Desktop", true, "wallpaper and 14 icons".into()), ("Windows key", false, "opens Start".into())];
            for page in 0..if kind == Kind::Setup { 5 } else { 0 } {
                setup.page = [0, 1, 2, 2, 3][page];
                setup.progress = crate::ai::Progress { running: page == 3, got: 1_200_000_000, all: 2_971_000_000, doing: "downloading the model".into(), trouble: None };
                p.draw(&mut c, &show(&now, &talk, &setup));
                crate::gpu::tests::keep(&format!("setup-{page}"), c.width, c.height, c.pixels());
            }
            for (touch, r) in p.spots.clone() {
                assert!(r.left >= 0 && r.top >= 0 && r.right <= c.width && r.bottom <= c.height, "{touch:?} {r:?}");
                assert_eq!(p.hit(r.left + 1, r.bottom - 2), Some(touch), "{kind:?}");
            }
            if let Ok(folder) = std::env::var("LUCIDESK_DUMP") {
                std::fs::write(format!("{folder}/panel-{kind:?}-{nets}-{}x{}.raw", c.width, c.height), c.pixels().iter().flat_map(|p| p.to_le_bytes()).collect::<Vec<_>>()).unwrap();
            }
        }
        p.open(Kind::Control);
        p.draw(&mut Canvas::new(p.width(), p.height(), 96).unwrap(), &show(&now, &talk, &setup));
        assert_eq!(p.along(Touch::Volume, 0), Some(0.0));
        assert_eq!(p.along(Touch::Light, 0), None); // this one has no light to change
    }
}
