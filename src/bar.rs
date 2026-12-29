//! Three plates of glass on one edge of the screen: the core with the open windows, the
//! time with whatever is going on, and the rings of the computer. No window code here.
use crate::{canvas::*, hub::clock, motion::*, open::Window, system::*, theme::Theme};
use std::collections::HashMap;
use windows::Win32::{Foundation::RECT, Graphics::Gdi::*};

/// The strip of the screen the bar keeps for itself.
pub const HEIGHT: i32 = 56;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Spot {
    Core,
    Files,
    Window(usize),
    /// Windows from this one on did not fit.
    More(usize),
    /// The assistant
    Voice,
    Time,
    Rings,
}

pub struct Layout {
    pub plates: [RECT; 3],
    pub spots: Vec<(Spot, RECT)>,
}

/// `windows` are the widths wanted; the plate in the middle never moves.
pub fn layout(width: i32, windows: &[i32], middle: i32, rings: i32, px: impl Fn(i32) -> i32) -> Layout {
    let (top, bottom, edge) = (px(6), px(HEIGHT - 6), px(12));
    let (button, gap, pad) = (px(38), px(4), px(5));
    let rect = |left, right| RECT { left, top, right, bottom };
    let time = rect((width - middle) / 2, (width + middle) / 2);
    let right = rect(width - edge - rings, width - edge);
    let core = px(52);
    let mut spots = vec![(Spot::Core, rect(edge, edge + core))];
    let mut x = edge + core + gap;
    let mut put = |spot, size: i32| {
        spots.push((spot, RECT { left: x, top: top + pad, right: x + size, bottom: bottom - pad }));
        x += size + gap;
    };
    put(Spot::Files, button);
    let voice = x;
    x += button + gap;
    let mut put = |spot, size: i32| {
        spots.push((spot, RECT { left: x, top: top + pad, right: x + size, bottom: bottom - pad }));
        x += size + gap;
    };
    let room = (time.left - px(14) - pad - (edge + core + 2 * (gap + button) + gap)).max(0);
    // A title gives way before a window has to hide: the widest is the one in use.
    let mut over = (windows.iter().map(|w| w + gap).sum::<i32>() - room).max(0);
    let windows: Vec<i32> = windows
        .iter()
        .map(|&w| {
            let less = over.min(w - button).max(0);
            over -= less;
            w - less
        })
        .collect();
    let used = |n: usize| windows[..n].iter().map(|w| w + gap).sum::<i32>();
    let mut shown = windows.len();
    let more = used(shown) > room;
    while shown > 0 && used(shown) + if more { button + gap } else { 0 } > room {
        shown -= 1;
    }
    for (i, w) in windows[..shown].iter().enumerate() {
        put(Spot::Window(i), *w);
    }
    if more {
        put(Spot::More(shown), button);
    }
    let left = rect(edge, x - gap + pad + px(8));
    spots.push((Spot::Voice, RECT { left: voice, top: top + pad, right: voice + button, bottom: bottom - pad }));
    spots.push((Spot::Time, time));
    spots.push((Spot::Rings, right));
    Layout { plates: [left, time, right], spots }
}

/// The whole height of the strip counts, and the corner of the screen is the core.
pub fn hit(spots: &[(Spot, RECT)], x: i32, slack: i32) -> Option<Spot> {
    spots.iter().find(|(s, r)| x < r.right + slack && (x >= r.left - slack || *s == Spot::Core)).map(|s| s.0)
}

/// Widths, lights and dials that move.
#[derive(Default)]
pub struct Life {
    widths: HashMap<isize, f32>,
    pub glow: Glow<Spot>,
    dials: [f32; 3],
    middle: f32,
}

impl Life {
    /// The window in front is wide and shows its name; the others are an icon.
    pub fn step(&mut self, dt: f32, windows: &[Window], active: isize, now: &Now, middle: i32, px: impl Fn(i32) -> i32) -> bool {
        self.widths.retain(|id, _| windows.iter().any(|w| w.id == *id));
        let mut moving = self.glow.step(dt);
        for w in windows {
            let target = px(if w.id == active { 176 } else { 38 }) as f32;
            moving |= approach(self.widths.entry(w.id).or_insert(0.0), target, dt, 15.0, 0.5);
        }
        // Load changes all the time, so it steps instead of moving: one frame, not twenty.
        self.dials[2] = steps(now.cpu);
        for (at, to) in self.dials.iter_mut().zip([now.battery.map_or(1.0, |b| b.percent as f32 / 100.0), if now.muted { 0.0 } else { now.volume.unwrap_or(0.0) }]) {
            moving |= approach(at, to, dt, 9.0, 0.004);
        }
        moving | approach(&mut self.middle, middle as f32, dt, 13.0, 0.5)
    }
}

pub fn steps(load: f32) -> f32 {
    (load * 10.0).round() / 10.0
}

/// What the plate in the middle is about.
#[derive(Clone, PartialEq, Debug)]
pub enum Middle {
    Clock,
    Music(String),
    Timer(u64, f32),
    /// The volume was just changed with the wheel.
    Volume(f32),
    Note(String),
}

pub fn middle_width(m: &Middle) -> i32 {
    match m {
        Middle::Clock => 196,
        Middle::Timer(..) => 240,
        Middle::Volume(_) => 280,
        Middle::Music(_) | Middle::Note(_) => 390,
    }
}

pub struct View<'a> {
    pub theme: Theme,
    pub windows: &'a [Window],
    pub icons: &'a HashMap<isize, Option<Image>>,
    pub active: isize,
    pub open: Option<Spot>,
    pub time: &'a str,
    pub date: &'a str,
    pub now: &'a Now,
    pub life: &'a Life,
    pub middle: &'a Middle,
    /// Seconds, for everything that lives, and how loud it is.
    pub clock: f32,
    pub beat: f32,
    /// The microphone is open.
    pub ear: bool,
}

/// The bar without what dances to the music, so that a beat need not draw all of it again.
#[derive(Default)]
pub struct Still(Vec<u32>);

/// Only the core and the bars beside the song. Returns the part that is new, or nothing when
/// the whole bar has to be drawn.
pub fn beat(c: &mut Canvas, v: &View, spots: &[(Spot, RECT)], still: &Still) -> Option<RECT> {
    if still.0.len() != (c.width * c.height) as usize {
        return None;
    }
    let of = |s| spots.iter().find(|x| x.0 == s).map(|x| x.1);
    let (core, time) = (of(Spot::Core)?, of(Spot::Time)?);
    let around = RECT { left: 0, top: 0, right: core.right + c.px(14), bottom: c.height };
    let bars = RECT { left: time.left, right: (time.left + c.px(56)).min(c.width), top: 0, bottom: c.height };
    let w = c.width as usize;
    for r in [around, bars] {
        for y in 0..c.height as usize {
            let row = y * w + r.left.max(0) as usize..y * w + r.right as usize;
            c.pixels()[row.clone()].copy_from_slice(&still.0[row]);
        }
    }
    dance(c, v, spots);
    Some(RECT { left: 0, top: 0, right: bars.right, bottom: c.height })
}

fn dance(c: &mut Canvas, v: &View, spots: &[(Spot, RECT)]) {
    let t = v.theme;
    for (spot, r) in spots {
        if *spot == Spot::Core {
            let g = v.life.glow.level(*spot);
            let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
            c.core((cx + c.px(2) as f32, cy), c.px(16) as f32 * (1.0 + 0.10 * g), v.clock, (v.beat + 0.35 * g).min(1.0), &t);
        }
        if *spot == Spot::Time && settled(c, v) && matches!(v.middle, Middle::Music(_)) {
            // Bars that dance with what is heard
            for i in 0..7 {
                let own = (v.clock * (5.0 + i as f32 * 1.3) + i as f32 * 2.1).sin() * 0.5 + 0.5;
                let high = c.px(2) + (c.px(12) as f32 * (v.beat * (0.35 + 0.65 * own))) as i32;
                let left = r.left + c.px(16) + i * c.px(5);
                let mid = (r.top + r.bottom) / 2;
                c.round(RECT { left, top: mid - high, right: left + c.px(3), bottom: mid + high }, c.px(1), t.heat(i as f32 / 6.0), 255);
            }
        }
    }
}

fn settled(c: &Canvas, v: &View) -> bool {
    (v.life.middle - c.px(middle_width(v.middle)) as f32).abs() < c.px(40) as f32
}

/// Draws everything and returns where it ended up.
pub fn draw(c: &mut Canvas, v: &View, still: &mut Still) -> Vec<(Spot, RECT)> {
    let t = v.theme;
    let dpi = c.dpi;
    let widths: Vec<i32> = v.windows.iter().map(|w| v.life.widths.get(&w.id).map_or(0, |w| w.round() as i32)).collect();
    let Layout { plates, spots } = layout(c.width, &widths, v.life.middle as i32, c.px(144), |n| n * dpi / 96);
    // Almost clear, so that the edge of the screen still feels the pointer.
    c.pixels().fill(0x01000000);
    let glow = |s| v.life.glow.level(s);
    let lit = |s| if v.open == Some(s) { 1.0 } else { 0.25 + 0.6 * glow(s) };
    for (r, light) in plates.iter().zip([0.25, lit(Spot::Time), lit(Spot::Rings)]) {
        c.plate(*r, c.px(16), &t, t.back, 0.95, light);
    }
    let icon = c.px(22);
    for (spot, r) in &spots {
        let g = glow(*spot);
        let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
        match *spot {
            Spot::Core => {}
            Spot::Files => {
                c.round(*r, c.px(4), t.over, (g * 20.0) as u32);
                c.folder(cx, cy, c.px(25) as f32, g, &t);
            }
            Spot::Window(i) => {
                let win = &v.windows[i];
                let active = win.id == v.active;
                let wide = r.right - r.left;
                if active && wide > c.px(20) {
                    c.plate(*r, c.px(11), &t, t.field, 1.0, 0.5);
                } else {
                    c.round(*r, c.px(4), t.over, (g * 20.0) as u32);
                }
                if wide < icon {
                    continue; // still growing
                }
                let x = r.left as f32 + (wide as f32 / 2.0).min(c.px(19) as f32);
                let y = (cy - g * c.px(2) as f32).round();
                match v.icons.get(&win.id) {
                    _ if win.files => c.folder(x, y, icon as f32, g, &t),
                    Some(Some(image)) => c.image(image, x, y, icon as f32, 1.0),
                    _ => c.round(RECT { left: x as i32 - icon / 2, top: y as i32 - icon / 2, right: x as i32 + icon / 2, bottom: y as i32 + icon / 2 }, c.px(4), t.over, 40),
                }
                if wide > c.px(70) {
                    c.text(&win.title, RECT { left: r.left + c.px(38), right: r.right - c.px(10), ..*r }, Font::Text, t.text, DT_LEFT);
                }
            }
            Spot::Voice => {
                c.round(*r, c.px(4), t.over, (g * 20.0) as u32);
                if v.ear {
                    c.ring((cx, cy), c.px(15) as f32, c.px(2) as f32, 0.0, 1.0, |a| t.heat(a), 1.0);
                }
                let half = c.px(12);
                c.text("\u{e720}", RECT { left: cx as i32 - half, right: cx as i32 + half, ..*r }, Font::SmallIcon, if v.ear || v.open == Some(Spot::Voice) { t.aura[2] } else { t.text }, DT_CENTER);
            }
            Spot::More(shown) => {
                c.round(*r, c.px(4), t.over, 16 + (g * 18.0) as u32);
                c.text(&format!("+{}", v.windows.len() - shown), *r, Font::Text, t.text, DT_CENTER);
            }
            Spot::Time => middle(c, v, *r),
            Spot::Rings => {
                for (i, value) in v.life.dials.iter().enumerate() {
                    let at = (r.left as f32 + c.px(28 + i as i32 * 44) as f32, cy);
                    let (radius, thick) = (c.px(14) as f32, c.px(3) as f32);
                    let low = i == 0 && *value <= 0.15 && v.now.battery.is_some_and(|b| !b.charging);
                    c.ring(at, radius, thick, 0.0, 1.0, |_| t.over, 0.10);
                    c.ring(at, radius, thick, 0.0, *value, |a| if low { 0xff3b5c } else { t.heat(a) }, 1.0);
                    let sign = [if v.now.battery.is_some_and(|b| b.charging) { "\u{e945}" } else { "\u{ea93}" }, if v.now.muted { "\u{e74f}" } else { "\u{e767}" }, "\u{e950}"][i];
                    let half = c.px(12);
                    c.text(sign, RECT { left: at.0 as i32 - half, top: cy as i32 - half, right: at.0 as i32 + half, bottom: cy as i32 + half }, Font::SmallIcon, t.text, DT_CENTER);
                }
            }
        }
    }
    still.0.clear();
    still.0.extend_from_slice(c.pixels());
    dance(c, v, &spots);
    spots
}

fn middle(c: &mut Canvas, v: &View, r: RECT) {
    let t = v.theme;
    let inner = RECT { left: r.left + c.px(16), right: r.right - c.px(16), ..r };
    let time = c.text_width(v.time, Font::Bold) + c.px(4);
    let clock_at = RECT { left: inner.right - time, ..inner };
    let before = RECT { right: clock_at.left - c.px(12), ..inner };
    let settled = settled(c, v);
    match v.middle {
        _ if !settled => {}
        Middle::Clock => {
            c.text(v.time, RECT { right: inner.left + time, ..inner }, Font::Bold, t.text, DT_LEFT);
            c.text(v.date, RECT { left: inner.left + time + c.px(8), ..inner }, Font::Small, t.quiet, DT_RIGHT);
            return;
        }
        Middle::Music(title) => {
            c.text(title, RECT { left: before.left + c.px(44), ..before }, Font::Text, t.text, DT_LEFT);
        }
        Middle::Timer(left, part) => {
            let mid = (r.top + r.bottom) as f32 / 2.0;
            c.ring((before.left as f32 + c.px(11) as f32, mid), c.px(10) as f32, c.px(3) as f32, 0.0, *part, |a| t.heat(a), 1.0);
            c.text(&clock(*left), RECT { left: before.left + c.px(32), ..before }, Font::Bold, t.aura[2], DT_LEFT);
        }
        Middle::Volume(value) => {
            c.text("\u{e767}", before, Font::Icon, t.text, DT_LEFT);
            let line = RECT { left: before.left + c.px(28), top: (r.top + r.bottom) / 2 - c.px(3), right: before.right, bottom: (r.top + r.bottom) / 2 + c.px(3) };
            for i in 0..24 {
                let (at, w) = (i as f32 / 23.0, (line.right - line.left) as f32 / 24.0);
                let left = line.left + (w * i as f32) as i32;
                c.round(RECT { left, right: left + (w * 0.65) as i32, ..line }, 0, if at <= *value { t.heat(at) } else { t.over }, if at <= *value { 255 } else { 36 });
            }
        }
        Middle::Note(text) => c.text(text, before, Font::Text, t.aura[2], DT_LEFT),
    }
    if settled {
        c.text(v.time, clock_at, Font::Bold, t.text, DT_RIGHT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plates_never_overlap_or_leave_the_screen() {
        for scale in [96, 120, 144, 240] {
            for width in [1024, 1280, 1920, 3840] {
                let width = width * scale / 96;
                for count in [0, 1, 2, 7, 30, 200] {
                    let px = |n| n * scale / 96;
                    let mut wanted = vec![px(38); count];
                    if let Some(w) = wanted.first_mut() {
                        *w = px(176);
                    }
                    let mut l = layout(width, &wanted, px(390), px(144), px);
                    l.spots.sort_by_key(|s| s.1.left);
                    let what = format!("{scale} {width} {count}");
                    assert!(l.plates[0].left >= 0 && l.plates[2].right <= width, "{what}");
                    assert!(l.plates.windows(2).all(|p| p[0].right < p[1].left), "{what} {:?}", l.plates);
                    assert!(l.spots.windows(2).all(|p| p[0].1.right <= p[1].1.left), "{what}");
                    // Every window can be reached.
                    let shown = l.spots.iter().filter(|s| matches!(s.0, Spot::Window(_))).count();
                    assert!(shown == count || l.spots.iter().any(|s| s.0 == Spot::More(shown)), "{what}");
                }
            }
        }
    }

    #[test]
    fn clicks_find_their_place() {
        let l = layout(1920, &[40, 40], 200, 144, |n| n);
        for (spot, r) in &l.spots {
            assert_eq!(hit(&l.spots, (r.left + r.right) / 2, 2), Some(*spot));
        }
        assert_eq!((hit(&l.spots, 0, 2), hit(&l.spots, 500, 2)), (Some(Spot::Core), None));
    }

    #[test]
    fn it_comes_to_rest_and_draws_every_state() {
        let no_icons = HashMap::new();
        let windows = [Window { id: 1, title: "x".into(), files: true }, Window { id: 2, title: "A window in front".into(), files: false }];
        let now = Now { battery: Some(Battery { percent: 81, charging: false, left: None }), volume: Some(0.6), cpu: 0.3, ..Default::default() };
        for (i, m) in [Middle::Clock, Middle::Music("A song by someone".into()), Middle::Timer(300, 0.5), Middle::Volume(0.4), Middle::Note("Time is up".into())].into_iter().enumerate() {
            let mut life = Life::default();
            life.glow.set(Some(Spot::Files));
            let mut c = Canvas::new(1920, HEIGHT * 3 / 2, 144).unwrap();
            while life.step(0.016, &windows, 2, &now, c.px(middle_width(&m)), |n| n * 3 / 2) {}
            let mut still = Still::default();
            let spots = draw(&mut c, &View { ear: i == 1, theme: crate::theme::theme(i), windows: &windows, icons: &HashMap::new(), active: 2, open: None, time: "1:03 pm", date: "Mon 28 Dec", now: &now, life: &life, middle: &m, clock: 2.0, beat: 0.5 }, &mut still);
            assert_eq!(spots.len(), 7);
            // A beat alone ends in exactly the same picture as drawing everything.
            let view = |clock, beat| View { ear: i == 1, theme: crate::theme::theme(i), windows: &windows, icons: &no_icons, active: 2, open: None, time: "1:03 pm", date: "Mon 28 Dec", now: &now, life: &life, middle: &m, clock, beat };
            let part = super::beat(&mut c, &view(9.0, 0.9), &spots, &still).unwrap();
            let quick = c.pixels().to_vec();
            draw(&mut c, &view(9.0, 0.9), &mut Still::default());
            assert!(part.right <= c.width && quick == c.pixels(), "{i}");
            if std::env::var("LUCIDESK_SPEED").is_ok() {
                let began = std::time::Instant::now();
                (0..50).for_each(|_| drop(draw(&mut c, &view(9.0, 0.9), &mut still)));
                let whole = began.elapsed().as_secs_f32() * 20.0;
                let began = std::time::Instant::now();
                (0..50).for_each(|_| { super::beat(&mut c, &view(9.0, 0.9), &spots, &still); });
                println!("bar {i}: {whole:.2} ms, a beat {:.2} ms", began.elapsed().as_secs_f32() * 20.0);
            }
            if let Ok(folder) = std::env::var("LUCIDESK_DUMP") {
                std::fs::write(format!("{folder}/bar-{i}-{}x{}.raw", c.width, c.height), c.pixels().iter().flat_map(|p| p.to_le_bytes()).collect::<Vec<_>>()).unwrap();
            }
        }
    }
}
