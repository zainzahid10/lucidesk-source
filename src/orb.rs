//! The assistant when it is called by its name: a light that drops in from the upper edge of
//! the screen, glows with both voices and leaves again. It never takes the keyboard away.
use crate::{
    canvas::{mix, Canvas, Font, Image},
    pages::{Mood, Talk},
    theme::Theme,
};
use windows::Win32::{Foundation::*, Graphics::Gdi::*, Media::Audio::Endpoints::IAudioMeterInformation, UI::WindowsAndMessaging::*};

/// Its window; most of it is see-through.
const SIZE: (i32, i32) = (560, 216);
const MIDDLE: (i32, i32) = (280, 70);
const RADIUS: i32 = 38;
/// How wide the light can get.
const LIGHT: i32 = 192;
/// How long it stays after the last word.
const STAY: f32 = 2.6;

pub struct Orb {
    pub window: HWND,
    canvas: Option<Canvas>,
    /// The light is soft, so it is worked out at half the size, a quarter of the work.
    light: Option<Canvas>,
    /// The words are drawn once and kept: what they say, and their pixels.
    words: (String, Vec<u32>),
    /// Every second frame is enough once it is in its place.
    skip: u8,
    pub here: bool,
    /// 0 is above the screen, 1 is in its place; and how fast it moves.
    at: f32,
    speed: f32,
    quiet: f32,
    glow: f32,
    /// How loud the computer is, to glow with its own voice.
    meter: Option<IAudioMeterInformation>,
    /// The last answer was said aloud, so nobody has to read it.
    said: bool,
}

/// What the light does while it listens, thinks and speaks.
fn beat(talk: &Talk, clock: f32, loud: Option<f32>) -> f32 {
    match talk.mood {
        Mood::Listening => 0.18 + talk.level * 0.82,
        Mood::Speaking => 0.25 + 0.75 * loud.unwrap_or_else(|| 0.5 + 0.4 * (clock * 9.0).sin() * (clock * 3.7).sin()),
        Mood::Thinking => 0.28 + 0.22 * (clock * 4.0).sin(),
        Mood::Rest => 0.08,
    }
}

impl Orb {
    pub fn new(window: HWND) -> Self {
        Self { window, canvas: None, light: None, words: Default::default(), skip: 0, here: false, at: 0.0, speed: 0.0, quiet: 0.0, glow: 0.0, meter: None, said: false }
    }

    pub fn come(&mut self) {
        (self.here, self.quiet, self.said) = (true, 0.0, false);
    }

    pub fn seen(&self) -> bool {
        self.here || self.at > 0.0
    }

    pub fn leave(&mut self) {
        self.here = false;
    }

    /// One moment: `dt` for what moves, `real` seconds for how long it stays. True while there
    /// is something of it to see.
    pub fn step(&mut self, dt: f32, real: f32, talk: &Talk, clock: f32) -> bool {
        if !self.here && self.at == 0.0 {
            return false;
        }
        if talk.mood == Mood::Rest {
            self.quiet += real;
            let read = if self.said { 0.0 } else { talk.lines.last().map_or(0, |l| l.1.chars().count().min(160)) as f32 * 0.05 };
            self.here &= self.quiet < STAY + read;
        } else {
            self.quiet = 0.0;
            self.said = talk.mood == Mood::Speaking;
        }
        if talk.mood != Mood::Speaking {
            self.meter = None;
        } else if self.meter.is_none() {
            self.meter = crate::system::meter().ok();
        }
        let loud = self.meter.as_ref().and_then(|m| unsafe { m.GetPeakValue() }.ok()).map(|v| v.sqrt().min(1.0));
        // It falls like something on a rubber band and swings a little; it leaves without.
        let (to, pull, brake) = if self.here { (1.0, 190.0, 19.0) } else { (0.0, 120.0, 24.0) };
        let parts = (dt / 0.004).ceil().clamp(1.0, 500.0);
        for _ in 0..parts as u32 {
            let d = (dt / parts).min(0.02);
            self.speed += ((to - self.at) * pull - self.speed * brake) * d;
            self.at += self.speed * d;
        }
        self.glow += (beat(talk, clock, loud) - self.glow) * (dt * 14.0).min(1.0);
        if !self.here && self.at < 0.01 {
            (self.at, self.speed, self.meter) = (0.0, 0.0, None);
            return false;
        }
        true
    }

    pub fn draw(&mut self, dpi: i32, screen: i32, top: i32, t: &Theme, talk: &Talk, clock: f32) {
        let px = |n: i32| n * dpi / 96;
        let (w, h) = (px(SIZE.0), px(SIZE.1));
        if self.canvas.as_ref().is_none_or(|c| (c.width, c.height, c.dpi) != (w, h, dpi)) {
            self.canvas = Canvas::new(w, h, dpi).ok();
            self.light = Canvas::new(px(LIGHT) / 2, px(LIGHT) / 2, dpi).ok();
            self.words.0.clear();
        }
        let resting = self.here && (self.at - 1.0).abs() < 0.002 && self.speed.abs() < 0.05;
        self.skip = if resting && self.skip == 0 { if crate::system::lean() { 2 } else { 1 } } else { self.skip.saturating_sub(1).min(resting as u8 * 2) };
        let (Some(c), Some(light), 0) = (&mut self.canvas, &mut self.light, self.skip) else { return };
        paint(c, light, &mut self.words, t, talk, clock, self.glow);
        c.float(self.window, (screen - w) / 2, top + ((self.at - 1.0) * h as f32) as i32, self.at.clamp(0.0, 1.0));
    }
}

fn paint(c: &mut Canvas, light: &mut Canvas, words: &mut (String, Vec<u32>), t: &Theme, talk: &Talk, clock: f32, glow: f32) {
    let last = |mine| talk.lines.iter().rev().find(|l| l.0 == mine).map(|l| l.1.as_str());
    let (said, color) = match talk.mood {
        Mood::Listening => ("Listening…", t.aura[2]),
        Mood::Thinking => (last(true).unwrap_or("Thinking…"), t.quiet),
        _ => (last(false).unwrap_or(""), t.text),
    };
    let key = format!("{color} {:?} {said}", t.aura);
    if words.0 != key {
        c.clear(None);
        write(c, t, said, color);
        *words = (key, c.pixels().to_vec());
    } else {
        c.pixels().copy_from_slice(&words.1);
    }

    // Its light on everything around, wider with every loud word
    let half = c.px(RADIUS) as f32 / 2.0;
    let (at, reach, theme) = (light.width as f32 / 2.0, half * (1.75 + 0.75 * glow), *t);
    light.clear(None);
    light.shade(RECT { left: 0, top: 0, right: light.width, bottom: light.height }, |x, y| {
        let (dx, dy) = (x - at, y - at);
        let far = dx.hypot(dy) / reach;
        if far >= 1.0 || far * reach < half * 0.6 {
            return (0, 0.0);
        }
        (theme.heat(0.5 + 0.5 * dx / reach + 0.12 * (clock * 1.7).sin()), (1.0 - far).powi(2) * (0.35 + 0.65 * glow))
    });
    light.core((at, at), half, clock * if talk.mood == Mood::Thinking { 3.0 } else { 1.2 }, glow, t);
    let image = Image { width: light.width, height: light.height, pixels: light.pixels().to_vec() };
    c.image(&image, c.px(MIDDLE.0) as f32, c.px(MIDDLE.1) as f32, light.width as f32 * 2.0, 1.0);
}

fn write(c: &mut Canvas, t: &Theme, said: &str, color: u32) {
    if said.is_empty() {
        return;
    }
    let lines = c.wrap(said, c.px(430), Font::Bold, 2);
    let wide = lines.iter().map(|l| c.text_width(l, Font::Bold)).max().unwrap_or(0).min(c.px(440)) + c.px(40);
    let line = c.px(21);
    let (left, top) = ((c.width - wide) / 2, c.px(146));
    let r = RECT { left, top, right: left + wide, bottom: top + lines.len() as i32 * line + c.px(16) };
    c.plate(r, c.px(13), t, mix(t.back, t.field, 120), 0.94, 0.6);
    for (i, l) in lines.iter().enumerate() {
        let top = r.top + c.px(8) + i as i32 * line;
        c.text(l, RECT { left: r.left + c.px(18), top, right: r.right - c.px(18), bottom: top + line }, Font::Bold, color, DT_CENTER);
    }
}

/// Show or hide the window without ever taking the keyboard.
pub fn show(window: HWND, on: bool) {
    unsafe {
        let _ = if on { SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW).is_ok() } else { ShowWindow(window, SW_HIDE).as_bool() };
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::theme::theme;

    /// One frame for the film: the picture, how far down it is, and how clearly it is seen.
    pub fn film(o: &mut Orb, dt: f32, t: &Theme, talk: &Talk, clock: f32, glow: f32) -> Option<(Image, f32, f32)> {
        if !o.step(dt, 0.0, talk, clock) {
            return None;
        }
        let mut c = o.canvas.take().unwrap_or_else(|| Canvas::new(SIZE.0 * 3 / 2, SIZE.1 * 3 / 2, 144).unwrap());
        let mut light = o.light.take().unwrap_or_else(|| Canvas::new(LIGHT * 3 / 4, LIGHT * 3 / 4, 144).unwrap());
        paint(&mut c, &mut light, &mut o.words, t, talk, clock, glow);
        let seen = Image { width: c.width, height: c.height, pixels: c.pixels().to_vec() };
        let at = (o.at - 1.0) * c.height as f32;
        (o.canvas, o.light) = (Some(c), Some(light));
        Some((seen, at, o.at.clamp(0.0, 1.0)))
    }

    #[test]
    fn it_drops_in_stays_while_we_talk_and_leaves() {
        let mut o = Orb::new(HWND::default());
        let mut talk = Talk { mood: Mood::Listening, ..Default::default() };
        o.come();
        let mut most = 0f32;
        let ways: Vec<f32> = (0..60).map(|i| { assert!(o.step(1.0 / 60.0, 1.0 / 60.0, &talk, i as f32 / 60.0)); most = most.max(o.at); o.at }).collect();
        assert!(ways[20] > 0.7 && (ways[59] - 1.0).abs() < 0.01, "{ways:?}");
        assert!(most > 1.0 && most < 1.12, "it swings a little: {most}");
        // It stays as long as anybody speaks, however long that is.
        (0..3000).for_each(|_| assert!(o.step(1.0 / 60.0, 1.0 / 60.0, &talk, 1.0)));
        talk.mood = Mood::Rest;
        let frames = (0..600).take_while(|_| o.step(1.0 / 60.0, 1.0 / 60.0, &talk, 1.0)).count();
        assert!((160..260).contains(&frames), "{frames}");
        assert!(!o.step(1.0 / 60.0, 1.0 / 60.0, &talk, 1.0));
        // An answer that nobody said aloud stays until it can be read.
        talk.add(false, "x".repeat(100));
        o.come();
        let frames = (0..900).take_while(|_| o.step(1.0 / 60.0, 1.0 / 60.0, &talk, 1.0)).count();
        assert!((450..560).contains(&frames), "{frames}");
        // Without animations it is there at once, and stays as long.
        o.come();
        assert!(o.step(1000.0, 0.02, &talk, 1.0) && (o.at - 1.0).abs() < 0.01, "{}", o.at);
        assert!(o.step(1000.0, 0.02, &talk, 1.0));
    }

    #[test]
    fn draws_every_mood() {
        for (dpi, scale) in [(96, 1), (144, 2), (240, 3)] {
            for (mood, level, glow) in [(Mood::Listening, 0.9, 0.9), (Mood::Thinking, 0.0, 0.3), (Mood::Speaking, 0.0, 0.8), (Mood::Rest, 0.0, 0.1)] {
                let mut talk = Talk { mood, level, ..Default::default() };
                talk.add(true, "Open Chrome and set the volume to thirty percent");
                talk.add(false, "Opening Chrome, and the sound is at 30. Anything else I can do for you while we are at it, or shall I let you work?");
                let mut c = Canvas::new(SIZE.0 * dpi / 96, SIZE.1 * dpi / 96, dpi).unwrap();
                let mut light = Canvas::new(LIGHT * dpi / 96 / 2, LIGHT * dpi / 96 / 2, dpi).unwrap();
                let mut words = Default::default();
                paint(&mut c, &mut light, &mut words, &theme(0), &talk, 2.0, glow);
                let first = c.pixels().to_vec();
                let began = std::time::Instant::now();
                paint(&mut c, &mut light, &mut words, &theme(0), &talk, 2.0, glow);
                assert!(first == c.pixels(), "the kept words give the same picture");
                if std::env::var("LUCIDESK_SPEED").is_ok() {
                    println!("orb at {dpi}: {:.1} ms", began.elapsed().as_secs_f32() * 1000.0);
                }
                // Nothing is cut off at the sides.
                let (w, h) = (c.width as usize, c.height as usize);
                assert!((0..h).all(|y| c.pixels()[y * w] >> 24 == 0 && c.pixels()[y * w + w - 1] >> 24 == 0));
                if scale == 2 {
                    crate::gpu::tests::keep(&format!("orb-{}", mood as u8), c.width, c.height, c.pixels());
                }
            }
        }
    }
}
