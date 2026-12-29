//! Windows that assemble from shards, fall into dust or send out a wave of light. All of it
//! plays on one see-through window over the whole screen that lets every click through.
use crate::{gpu::*, motion::seconds};
use std::{rc::Rc, time::Instant};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

/// A picture as wide as `full` and as high.
pub struct Sheet {
    pub pixels: Vec<u32>,
    pub width: i32,
    pub height: i32,
}

pub enum Play {
    /// Shards fly out of the button and build the window.
    Assemble { small: RECT, then: HWND },
    /// And back into the button.
    Collapse { small: RECT },
    Dust,
    /// Light runs away from the window, this far.
    Pulse(f32),
}

struct Effect {
    play: Play,
    full: RECT,
    texture: Option<Texture>,
    began: Option<Instant>, // from the second frame on, so a slow start is not skipped
    first: bool,
    done: bool,
}

pub struct Fx {
    pub window: HWND,
    stage: Option<Stage>,
    at: (i32, i32),
    effects: Vec<Effect>,
}

impl Fx {
    pub fn new(window: HWND) -> Self {
        Self { window, stage: None, at: (0, 0), effects: vec![] }
    }

    pub fn busy(&self) -> bool {
        !self.effects.is_empty()
    }

    /// Is this window still on its way?
    pub fn brings(&self, w: HWND) -> bool {
        self.effects.iter().any(|e| matches!(e.play, Play::Assemble { then, .. } if then == w))
    }

    pub fn start(&mut self, gpu: &Rc<Gpu>, sheet: Option<Sheet>, full: RECT, play: Play, aura: [[f32; 4]; 3]) -> bool {
        let (x, y, w, h) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
        if self.stage.as_ref().is_none_or(|s| (s.width, s.height) != (w, h)) {
            unsafe {
                let _ = SetWindowPos(self.window, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
            }
            self.stage = Stage::new(gpu, self.window, w, h).ok();
            self.at = (x, y);
        }
        let texture = match sheet {
            Some(s) => match gpu.texture(s.width, s.height, &s.pixels, false) {
                Ok(t) => Some(t),
                Err(_) => return false,
            },
            None => None,
        };
        if self.stage.is_none() {
            return false;
        }
        self.effects.push(Effect { play, full, texture, began: None, first: true, done: false });
        self.frame(aura, false).is_some()
    }

    /// The picture of an opening window changed on its way, such as a preview that arrived.
    pub fn update(&mut self, w: HWND, sheet: impl FnOnce() -> Sheet) {
        let Some(stage) = &self.stage else { return };
        if let Some(e) = self.effects.iter_mut().find(|e| matches!(e.play, Play::Assemble { then, .. } if then == w)) {
            let s = sheet();
            if let Ok(t) = stage.gpu.texture(s.width, s.height, &s.pixels, false) {
                e.texture = Some(t);
            }
        }
    }

    /// The next frame. Returns the windows that have to be shown now, or nothing when the
    /// graphics card is gone.
    pub fn frame(&mut self, aura: [[f32; 4]; 3], wait: bool) -> Option<Vec<HWND>> {
        let stage = self.stage.as_ref()?;
        let now = Instant::now();
        let mut landed = Vec::new();
        stage.begin();
        for e in &mut self.effects {
            let length = seconds(match e.play {
                Play::Assemble { .. } => 0.46,
                Play::Collapse { .. } => 0.34,
                Play::Dust => 0.75,
                Play::Pulse(_) => 0.7,
            });
            if !std::mem::replace(&mut e.first, false) {
                e.began.get_or_insert(now);
            }
            let t = e.began.map_or(0.0, |b| (now - b).as_secs_f32() / length).min(1.0);
            if t >= 1.0 && !std::mem::replace(&mut e.done, true) {
                if let Play::Assemble { then, .. } = e.play {
                    landed.push(then);
                }
            }
            let f = e.full;
            let (w, h) = ((f.right - f.left) as f32, (f.bottom - f.top) as f32);
            let (x, y) = ((f.left - self.at.0) as f32 + w / 2.0, (f.top - self.at.1) as f32 + h / 2.0);
            let mut q = Quad { pos: [x, y, 0.0, 0.0], size: [w, h, 0.0, 1.0], view: [stage.width as f32, stage.height as f32, stage.width as f32 / 2.0, stage.height as f32 / 2.0], aura, ..Default::default() };
            let mut small = |r: &RECT| q.from = [((r.left + r.right) / 2 - self.at.0) as f32, ((r.top + r.bottom) / 2 - self.at.1) as f32, 0.0, 0.0];
            let kind = match &e.play {
                Play::Assemble { small: r, .. } => {
                    small(r);
                    q.more = [28.0, 18.0, t, 0.0];
                    Kind::Shards
                }
                Play::Collapse { small: r } => {
                    small(r);
                    q.more = [28.0, 18.0, 1.0 - t, 0.0];
                    Kind::Shards
                }
                Play::Dust => {
                    q.more = [150.0, (150.0 * h / w.max(1.0)).clamp(20.0, 200.0).floor(), t, 0.0];
                    Kind::Dust
                }
                Play::Pulse(far) => {
                    q.more = [*far, 0.0, t, 0.0];
                    Kind::Pulse
                }
            };
            stage.gpu.draw(kind, &q, e.texture.as_ref());
        }
        if stage.end(wait).is_err() {
            self.stage = None;
            self.effects.clear();
            return None;
        }
        Some(landed)
    }

    /// Take away what has ended. True when nothing is left.
    pub fn sweep(&mut self) -> bool {
        self.effects.retain(|e| !e.done);
        self.effects.is_empty()
    }

    /// End everything at once and return the windows that were on their way.
    pub fn stop(&mut self) -> Vec<HWND> {
        self.effects.drain(..).filter(|e| !e.done).filter_map(|e| if let Play::Assemble { then, .. } = e.play { Some(then) } else { None }).collect()
    }

    /// Give the memory of the full-screen picture back.
    pub fn rest(&mut self) {
        if !self.busy() {
            self.stage = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::tests::{hidden, keep};

    /// Plays every effect; look at the pictures with LUCIDESK_DUMP.
    #[test]
    fn plays_every_effect_to_its_end() {
        let gpu = Rc::new(Gpu::new().unwrap());
        let colors = aura(crate::theme::theme(0).aura);
        let full = RECT { left: 500, top: 300, right: 1300, bottom: 800 };
        let small = RECT { left: 120, top: 10, right: 160, bottom: 50 };
        let sheet = || Sheet { width: 800, height: 500, pixels: (0..800 * 500).map(|i| if i / 800 < 40 { 0xff252a3a } else if i / 800 % 30 < 5 { 0xff8890a8 } else { 0xfff0f2f8 }).collect() };
        let plays: [(&str, Option<Sheet>, Play); 4] =
            [("assemble", Some(sheet()), Play::Assemble { small, then: HWND(7 as _) }), ("collapse", Some(sheet()), Play::Collapse { small }), ("dust", Some(sheet()), Play::Dust), ("pulse", None, Play::Pulse(200.0))];
        for (name, sheet, play) in plays {
            let mut fx = Fx::new(hidden());
            assert!(fx.start(&gpu, sheet, full, play, colors));
            let began = Instant::now();
            let (mut landed, mut shots) = (vec![], vec![0.22, 0.45, 9.0]);
            while fx.busy() {
                landed.extend(fx.frame(colors, true).unwrap());
                if began.elapsed().as_secs_f32() > shots[0] {
                    let s = fx.stage.as_ref().unwrap();
                    keep(&format!("fx-{name}-{:.0}", shots.remove(0) * 100.0), s.width, s.height, &s.read().unwrap());
                }
                fx.sweep();
                assert!(began.elapsed().as_secs() < 5);
            }
            assert_eq!(landed.len(), (name == "assemble") as usize);
            fx.rest();
            assert!(fx.stage.is_none());
        }
    }
}
