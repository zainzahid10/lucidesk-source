//! How things move. Only numbers and pixels here, so every frame can be tested.
use std::{collections::HashMap, hash::Hash};

/// Makes every animation this many times longer, to look at it closely (`--slow`).
pub static SLOW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

pub fn seconds(n: f32) -> f32 {
    n * SLOW.load(std::sync::atomic::Ordering::Relaxed) as f32
}

/// Go most of the way to `target`, faster for a higher `speed`. True while still moving.
pub fn approach(value: &mut f32, target: f32, dt: f32, speed: f32, close: f32) -> bool {
    *value += (target - *value) * (1.0 - (-speed * dt).exp());
    if (target - *value).abs() <= close {
        *value = target;
        return false;
    }
    true
}

/// One thing lights up while the others fade out.
pub struct Glow<K> {
    levels: HashMap<K, f32>,
    pub on: Option<K>,
}

impl<K> Default for Glow<K> {
    fn default() -> Self {
        Self { levels: HashMap::new(), on: None }
    }
}

impl<K: Copy + Eq + Hash> Glow<K> {
    /// True when it is a change.
    pub fn set(&mut self, on: Option<K>) -> bool {
        if let Some(k) = on {
            self.levels.entry(k).or_insert(0.0);
        }
        std::mem::replace(&mut self.on, on) != on
    }

    pub fn level(&self, k: K) -> f32 {
        self.levels.get(&k).copied().unwrap_or(0.0)
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let on = self.on;
        let mut moving = false;
        self.levels.retain(|k, v| {
            let target = if Some(*k) == on { 1.0 } else { 0.0 };
            moving |= approach(v, target, dt, 16.0, 0.01);
            *v > 0.0 || target > 0.0
        });
        moving
    }
}

/// A drop of light that opens a new picture over an old one and bends what is under its rim.
pub struct Lens {
    pub center: (f32, f32),
    pub radius: f32,
    /// How wide the bent rim is.
    pub rim: f32,
}

impl Lens {
    /// The radius that covers the whole picture.
    pub fn full(center: (f32, f32), size: (i32, i32), rim: f32) -> f32 {
        center.0.max(size.0 as f32 - center.0).hypot(center.1.max(size.1 as f32 - center.1)) + rim + 1.0
    }

    /// Draw `inner` inside the drop over what is already in `out`. Both are `size` large,
    /// `out` has rows of `stride` pixels.
    pub fn draw(&self, inner: &[u32], size: (i32, i32), out: &mut [u32], stride: usize, light: impl Fn(f32) -> u32) {
        let (cx, cy) = self.center;
        let (w, h) = (size.0 as usize, size.1);
        let core = (self.radius - self.rim).max(0.0);
        for y in 0..h {
            let dy = y as f32 + 0.5 - cy;
            if dy.abs() >= self.radius {
                continue;
            }
            let half = (self.radius * self.radius - dy * dy).sqrt();
            let still = if dy.abs() < core { (core * core - dy * dy).sqrt() } else { -1.0 };
            let (x0, x1) = ((cx - half).max(0.0) as usize, ((cx + half).ceil().max(0.0) as usize).min(w));
            let line = &mut out[y as usize * stride..][..w];
            let row = &inner[y as usize * w..][..w];
            let mut x = x0;
            while x < x1 {
                let dx = x as f32 + 0.5 - cx;
                if dx.abs() < still {
                    let end = ((cx + still) as usize).clamp(x + 1, x1);
                    line[x..end].copy_from_slice(&row[x..end]);
                    x = end;
                    continue;
                }
                let d = dx.hypot(dy);
                let k = ((d - core) / (self.radius - core)).clamp(0.0, 1.0); // 0 inside, 1 at the edge
                let bend = 1.0 - 0.32 * k * k;
                let (sx, sy) = ((cx + dx * bend) as i32, (cy + dy * bend) as i32);
                let c = inner[sy.clamp(0, h - 1) as usize * w + sx.clamp(0, w as i32 - 1) as usize];
                let glow = light(dy.atan2(dx) / std::f32::consts::TAU + 0.5);
                line[x] = add(c, fade(glow, (k * k * k * 230.0) as u32)) | 0xff000000;
                x += 1;
            }
        }
    }
}

/// Light on top of a colour.
pub fn add(a: u32, b: u32) -> u32 {
    let part = |s: u32| ((a >> s & 255) + (b >> s & 255)).min(255) << s;
    part(24) | part(16) | part(8) | part(0)
}

/// Slow at both ends.
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Every part times `by`/256.
pub fn fade(c: u32, by: u32) -> u32 {
    (((c & 0xff00ff) * by) >> 8 & 0xff00ff) | (((c >> 8 & 0xff00ff) * by) & 0xff00ff00)
}

/// A premultiplied colour on top of another.
pub fn over(under: u32, top: u32) -> u32 {
    match top >> 24 {
        255 => top,
        0 => under,
        a => {
            top.wrapping_add(fade(under, 256 - a)) // exactly 255 again on an opaque ground
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lens_covers_all_in_the_end_and_nothing_at_first() {
        let new = vec![0xff00ff00u32; 60 * 40];
        for center in [(30.0, 20.0), (0.0, 0.0), (59.0, 3.0), (-20.0, 90.0)] {
            let mut out = vec![0xff000000u32; 70 * 40];
            Lens { center, radius: 0.0, rim: 10.0 }.draw(&new, (60, 40), &mut out, 70, |_| 0xffffffff);
            assert!(out.iter().all(|&p| p == 0xff000000));
            for r in 1..60 {
                Lens { center, radius: r as f32 * 1.7, rim: 10.0 }.draw(&new, (60, 40), &mut out, 70, |_| 0xffffffff);
            }
            Lens { center, radius: Lens::full(center, (60, 40), 10.0), rim: 10.0 }.draw(&new, (60, 40), &mut out, 70, |_| 0xffffffff);
            for (i, p) in out.iter().enumerate() {
                assert_eq!(*p, if i % 70 < 60 { 0xff00ff00 } else { 0xff000000 }, "{center:?} {i}");
            }
        }
    }

    #[test]
    fn colours() {
        assert_eq!(over(0xff112233, 0), 0xff112233);
        assert_eq!(over(0xff112233, 0xff445566), 0xff445566);
        assert_eq!(fade(0xffffffff, 256), 0xffffffff);
        assert_eq!(over(0xffffffff, 0x80000000) >> 24, 0xff);
    }

    #[test]
    fn glow_ends() {
        let mut g = Glow::default();
        assert!(g.set(Some(1)) && !g.set(Some(1)));
        while g.step(0.016) {}
        assert_eq!(g.level(1), 1.0);
        g.set(Some(2));
        while g.step(0.016) {}
        assert_eq!((g.level(1), g.level(2), g.levels.len()), (0.0, 1.0, 1));
    }
}
