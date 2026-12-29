//! A picture in memory that is drawn on and then shown in one go.
use crate::{
    motion::{fade, over},
    theme::Theme,
};
use std::{collections::HashMap, ffi::c_void};
use windows::{core::*, Win32::Foundation::*, Win32::Graphics::Gdi::*, Win32::UI::WindowsAndMessaging::*};

/// 0xRRGGBB
pub type Color = u32;

/// Top row first, premultiplied BGRA.
#[derive(Clone)]
pub struct Image {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Text,
    Small,
    Bold,
    Large,
    Huge,
    Tiny,
    Icon,
    BigIcon,
    SmallIcon,
}

pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u32,
    pub width: i32,
    pub height: i32,
    pub dpi: i32,
    fonts: HashMap<Font, HFONT>,
}

/// Windows 10 has the same signs under another name.
fn signs() -> PCWSTR {
    static NEW: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *NEW.get_or_init(|| has_font(w!("Segoe Fluent Icons"))) { w!("Segoe Fluent Icons") } else { w!("Segoe MDL2 Assets") }
}

fn has_font(face: PCWSTR) -> bool {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(16, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, 0, 0, face);
        let before = SelectObject(dc, font);
        let mut name = [0u16; 64];
        let n = GetTextFaceW(dc, Some(&mut name)) as usize;
        SelectObject(dc, before);
        let _ = (DeleteObject(font), DeleteDC(dc));
        name[..n.saturating_sub(1)] == *face.as_wide()
    }
}

/// So few different pictures of a glow that each can be kept.
pub fn steps(glow: f32) -> f32 {
    (glow.clamp(0.0, 1.0) * 24.0).round() / 24.0
}

/// Lay one picture over another, pixel on pixel.
fn lay(under: &mut [u32], (w, h): (i32, i32), top: &[u32], (tw, th): (i32, i32), (x, y): (i32, i32)) {
    let (from, to) = (x.max(0), (x + tw).min(w));
    if from >= to {
        return;
    }
    for row in y.max(0)..(y + th).min(h) {
        let u = &mut under[(row * w + from) as usize..(row * w + to) as usize];
        let t = &top[((row - y) * tw + from - x) as usize..];
        u.iter_mut().zip(t).for_each(|(u, t)| *u = over(*u, *t));
    }
}

impl Canvas {
    pub fn new(width: i32, height: i32, dpi: i32) -> Result<Self> {
        let (width, height) = (width.max(1), height.max(1));
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(dc, &header(width, height), DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            let before = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT);
            Ok(Self { dc, bitmap, before, bits: bits.cast(), width, height, dpi, fonts: HashMap::new() })
        }
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    pub fn px(&self, n: i32) -> i32 {
        n * self.dpi / 96
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize)
        }
    }

    /// Opaque, or clear glass with `None`.
    pub fn clear(&mut self, color: Option<Color>) {
        self.pixels().fill(color.map_or(0, |c| c | 0xff000000));
    }

    /// A copy of one part, for the animations.
    pub fn copy(&mut self, r: RECT) -> Vec<u32> {
        let w = self.width as usize;
        let pixels = self.pixels();
        (r.top..r.bottom).flat_map(|y| &pixels[y as usize * w + r.left as usize..y as usize * w + r.right as usize]).copied().collect()
    }

    /// A copy of everything, with the corners cut the way Windows cuts them.
    pub fn sheet(&mut self, radius: i32) -> Vec<u32> {
        let (w, h) = (self.width, self.height);
        let mut all = self.pixels().to_vec();
        let radius = radius.min(w / 2).min(h / 2);
        for y in 0..radius {
            for x in 0..radius {
                let far = (radius as f32 - x as f32 - 0.5).hypot(radius as f32 - y as f32 - 0.5);
                let cover = ((radius as f32 + 0.5 - far).clamp(0.0, 1.0) * 256.0) as u32;
                for (x, y) in [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)] {
                    let p = &mut all[(y * w + x) as usize];
                    *p = fade(*p, cover);
                }
            }
        }
        all
    }

    pub fn paste(&mut self, r: RECT, from: &[u32]) {
        let (w, part) = (self.width as usize, (r.right - r.left) as usize);
        let pixels = self.pixels();
        for (i, row) in from.chunks_exact(part).enumerate() {
            let at = (r.top as usize + i) * w + r.left as usize;
            pixels[at..at + part].copy_from_slice(row);
        }
    }

    /// A filled rectangle with smooth round corners. `alpha` runs from 0 to 255.
    pub fn round(&mut self, r: RECT, radius: i32, color: Color, alpha: u32) {
        let (w, h) = (self.width, self.height);
        let radius = radius.min((r.right - r.left) / 2).min((r.bottom - r.top) / 2).max(0);
        let solid = premultiplied(color, alpha.min(255));
        let edge = radius as f32;
        let (x0, x1) = (r.left.max(0), r.right.min(w));
        if x0 >= x1 || solid == 0 {
            return;
        }
        let pixels = self.pixels();
        for y in r.top.max(0)..r.bottom.min(h) {
            let row = &mut pixels[(y * w + x0) as usize..(y * w + x1) as usize];
            let dy = (radius - (y - r.top)).max(radius - (r.bottom - 1 - y)) as f32 - 0.5;
            if dy <= 0.0 || radius == 0 {
                row.iter_mut().for_each(|p| *p = over(*p, solid));
                continue;
            }
            for (i, p) in row.iter_mut().enumerate() {
                let x = x0 + i as i32;
                let dx = (radius - (x - r.left)).max(radius - (r.right - 1 - x)) as f32 - 0.5;
                let cover = if dx > 0.0 { (edge + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0) } else { 1.0 };
                *p = over(*p, if cover < 1.0 { fade(solid, (cover * 256.0) as u32) } else { solid });
            }
        }
    }

    /// Colour every pixel of an area: `f` gets the middle of the pixel and returns a colour
    /// and how much of it, 0 to 1.
    pub fn shade(&mut self, r: RECT, f: impl Fn(f32, f32) -> (Color, f32)) {
        self.shade_around(r, |_| (0, 0), f);
    }

    /// The same, but leaves out the pixels of each row from `skip.0` up to `skip.1`.
    fn shade_around(&mut self, r: RECT, skip: impl Fn(i32) -> (i32, i32), f: impl Fn(f32, f32) -> (Color, f32)) {
        let (w, h) = (self.width, self.height);
        let pixels = self.pixels();
        for y in r.top.max(0)..r.bottom.min(h) {
            let (from, to) = skip(y);
            let (from, to) = if from < to { (from, to) } else { (r.right, r.right) };
            for x in (r.left.max(0)..from.min(r.right).min(w)).chain(to.max(0).max(r.left)..r.right.min(w)) {
                let (color, much) = f(x as f32 + 0.5, y as f32 + 0.5);
                if much > 0.003 {
                    let p = &mut pixels[(y * w + x) as usize];
                    *p = over(*p, premultiplied(color, (much.min(1.0) * 255.0) as u32));
                }
            }
        }
    }

    /// The shape of everything here: two corners cut off, a thin line of the aura around it
    /// and its light outside. `glow` runs from 0 to 1, `alpha` is that of the body.
    pub fn plate(&mut self, r: RECT, cut: i32, t: &Theme, body: Color, alpha: f32, glow: f32) {
        let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
        let (bx, by, cut) = ((r.right - r.left) as f32 / 2.0, (r.bottom - r.top) as f32 / 2.0, cut as f32);
        let (reach, line) = (self.px(5), self.px(1).max(1) as f32);
        let t = *t;
        let area = RECT { left: r.left - reach, top: r.top - reach, right: r.right + reach, bottom: r.bottom + reach };
        let wide = (r.right - r.left).max(1) as f32;
        let sheen = |y: f32| mix(body, 0xffffff, ((1.0 - (y - r.top as f32) / (by * 1.1)).clamp(0.0, 1.0) * 12.75) as u32);
        // Away from the edge a row has one colour, so it is filled in one go.
        let deep = (line * 2.0) as i32 + 2;
        let inner = |y: i32| {
            if y < r.top + deep || y >= r.bottom - deep {
                return (0, 0);
            }
            (r.left + deep.max(cut as i32 - (y - r.top) + deep), r.right - deep.max(cut as i32 - (r.bottom - y) + deep))
        };
        for y in r.top.max(0)..r.bottom.min(self.height) {
            let (from, to) = inner(y);
            let (from, to, w) = (from.max(0), to.min(self.width), self.width);
            if from < to {
                let c = premultiplied(sheen(y as f32 + 0.5), (alpha.min(1.0) * 255.0) as u32);
                let row = &mut self.pixels()[(y * w + from) as usize..(y * w + to) as usize];
                if c >> 24 == 255 { row.fill(c) } else { row.iter_mut().for_each(|p| *p = over(*p, c)) }
            }
        }
        self.shade_around(area, inner, |x, y| {
            let d = cut_box(x - cx, y - cy, bx, by, cut);
            if d > 0.5 {
                let far = d / reach as f32;
                return if far < 1.0 { (t.heat((x - r.left as f32) / wide), (1.0 - far) * (1.0 - far) * (0.10 + 0.35 * glow)) } else { (0, 0.0) };
            }
            let edge = (1.0 - (d + line * 0.5).abs() / line).clamp(0.0, 1.0) * (0.35 + 0.65 * glow);
            let inside = (0.5 - d).clamp(0.0, 1.0);
            let color = mix(sheen(y), t.heat((x - r.left as f32) / wide), (edge * 255.0) as u32);
            (color, inside * alpha.max(edge))
        });
    }

    #[allow(clippy::too_many_arguments)]
    /// A part of a ring. `from` and `to` count from 0 at the top once around to 1.
    pub fn ring(&mut self, c: (f32, f32), radius: f32, thick: f32, from: f32, to: f32, color: impl Fn(f32) -> Color, alpha: f32) {
        let reach = radius + thick + 1.0;
        let area = RECT { left: (c.0 - reach) as i32, top: (c.1 - reach) as i32, right: (c.0 + reach) as i32 + 1, bottom: (c.1 + reach) as i32 + 1 };
        self.shade(area, |x, y| {
            let (dx, dy) = (x - c.0, y - c.1);
            let cover = (thick / 2.0 + 0.5 - (dx.hypot(dy) - radius).abs()).clamp(0.0, 1.0);
            if cover == 0.0 {
                return (0, 0.0);
            }
            let turn = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0);
            // Half a pixel of softness at both ends.
            let soft = radius * std::f32::consts::TAU;
            let along = if to - from >= 0.9999 { 1.0 } else { (((turn - from) * soft + 0.5).clamp(0.0, 1.0) * ((to - turn) * soft + 0.5).clamp(0.0, 1.0)).max(0.0) };
            (color(turn), cover * along * alpha)
        });
    }

    /// The living core: plasma that swirls with `time` and swells with `beat`.
    pub fn core(&mut self, c: (f32, f32), radius: f32, time: f32, beat: f32, t: &Theme) {
        let reach = radius * 1.7;
        let t = *t;
        let area = RECT { left: (c.0 - reach) as i32, top: (c.1 - reach) as i32, right: (c.0 + reach) as i32 + 1, bottom: (c.1 + reach) as i32 + 1 };
        self.shade(area, |x, y| {
            let (dx, dy) = ((x - c.0) / radius, (y - c.1) / radius);
            let (d, a) = (dx.hypot(dy), dy.atan2(dx));
            let rim = 0.80 + 0.09 * beat + 0.035 * (a * 3.0 + time * 1.3).sin() + (0.02 + 0.10 * beat) * (a * 5.0 - time * 2.1).sin();
            if d > rim {
                let far = (d - rim) / (0.35 + 0.35 * beat);
                return (t.heat(0.5 + 0.5 * (a + time * 0.5).sin()), if far < 1.0 { (1.0 - far) * (1.0 - far) * 0.55 } else { 0.0 });
            }
            let swirl = (a * 2.0 + d * 5.0 - time * 1.1).sin() * 0.5 + 0.5;
            let vein = ((a - d * 3.0 + time * 0.7) * 3.0).sin().abs().powi(6);
            let color = mix(t.heat(swirl * 0.8 + d * 0.2), 0x0a0614, ((1.0 - d / rim).powi(2) * 150.0) as u32);
            (mix(color, 0xffffff, ((vein * 0.35 + (d / rim).powi(8) * 0.45) * 255.0) as u32), ((rim - d) * radius + 0.5).clamp(0.0, 1.0))
        });
    }

    /// Fit an image into a box around (`cx`, `cy`), keeping its shape.
    pub fn image(&mut self, image: &Image, cx: f32, cy: f32, size: f32, alpha: f32) {
        let scale = size / image.width.max(image.height) as f32;
        let (iw, ih) = (image.width as f32 * scale, image.height as f32 * scale);
        let (w, h) = (self.width, self.height);
        // Whole pixels when it is drawn at its own size keep it sharp.
        let (left, top) = if (scale - 1.0).abs() < 0.001 { ((cx - iw / 2.0).round(), (cy - ih / 2.0).round()) } else { (cx - iw / 2.0, cy - ih / 2.0) };
        let show = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
        let pixels = self.pixels();
        if (scale - 1.0).abs() < 0.001 && show == 256 {
            return lay(pixels, (w, h), &image.pixels, (image.width, image.height), (left as i32, top as i32));
        }
        for y in (top.floor() as i32).max(0)..((top + ih).ceil() as i32).min(h) {
            for x in (left.floor() as i32).max(0)..((left + iw).ceil() as i32).min(w) {
                let (sx, sy) = ((x as f32 + 0.5 - left) / scale - 0.5, (y as f32 + 0.5 - top) / scale - 0.5);
                let c = image.sample(sx, sy);
                let p = &mut pixels[(y * w + x) as usize];
                *p = over(*p, if show < 256 { fade(c, show) } else { c });
            }
        }
    }

    /// A drawing that costs much for each pixel: it is made once and then only copied. `draw`
    /// gets places from -1 to 1 across `size`, and a little more around it.
    pub fn stamp(&mut self, what: (&'static str, u32), t: &Theme, at: (f32, f32), size: f32, draw: impl Fn(f32, f32) -> (Color, f32)) {
        type Key = ((&'static str, u32), [Color; 3], u32, (u32, u32));
        thread_local!(static MADE: std::cell::RefCell<HashMap<Key, std::rc::Rc<Vec<u32>>>> = Default::default());
        let (left, top) = (at.0.floor(), at.1.floor());
        // Between two pixels it looks different; a quarter is as fine as anyone can see.
        let part = |a: f32, whole: f32| ((a - whole) * 4.0).round();
        let (px, py) = (part(at.0, left), part(at.1, top));
        let (half, reach) = (size / 2.0, (size * 0.65).ceil() as i32 + 1);
        let side = reach * 2;
        let picture = MADE.with(|m| {
            let mut m = m.borrow_mut();
            if m.len() > 300 {
                m.clear();
            }
            m.entry((what, t.aura, size.to_bits(), (px as u32, py as u32))).or_insert_with(|| {
                std::rc::Rc::new((0..side * side).map(|i| {
                    let (x, y) = ((i % side - reach) as f32 + 0.5 - px / 4.0, (i / side - reach) as f32 + 0.5 - py / 4.0);
                    let (color, much) = draw(x / half, y / half);
                    premultiplied(color, (much.clamp(0.0, 1.0) * 255.0) as u32)
                }).collect())
            }).clone()
        });
        let all = (self.width, self.height);
        lay(self.pixels(), all, &picture, (side, side), (left as i32 - reach, top as i32 - reach));
    }

    /// Our own folder: a dark glass case with light inside. `open` from 0 to 1 lets more out.
    pub fn folder(&mut self, cx: f32, cy: f32, size: f32, open: f32, t: &Theme) {
        let t = *t;
        let aa = 2.0 / size;
        let open = steps(open);
        self.stamp(("folder", (open * 24.0) as u32), &t, (cx, cy), size, |u, v| {
            let cover = |d: f32| (0.5 - d / aa).clamp(0.0, 1.0);
            let warm = t.heat(u * 0.5 + 0.5);
            // The front plate, tipped forward when it opens.
            let top = -0.18 + 0.26 * open;
            let lean = (v - top) * 0.10 * open;
            let front = cut_box(u, v - (top + 0.72) / 2.0, 0.90 - 0.06 * open + lean, (0.72 - top) / 2.0, 0.34);
            if cover(front) > 0.0 {
                let line = cover((front + 1.6 * aa).abs() - 0.9 * aa);
                let depth = ((v - top) / (0.72 - top)).clamp(0.0, 1.0);
                let body = mix(mix(0x1d1730, warm, 105), 0x0b0914, (depth * 170.0) as u32);
                return (mix(body, warm, (line * 230.0) as u32), cover(front));
            }
            // Behind it the back plate with its tab, and the light between the two.
            let back = cut_box(u, v - 0.04, 0.90, 0.62, 0.30).min(cut_box(u + 0.44, v + 0.60, 0.44, 0.12, 0.16));
            let gap = (1.0 - ((v - top).abs() * (4.6 - 2.6 * open)).min(1.0)) * (1.0 - u * u * 0.85).max(0.0);
            let light = gap * (0.75 + 0.25 * open);
            if cover(back) > 0.0 {
                return (mix(mix(0x2a2140, warm, 120), mix(warm, 0xffffff, 130), (light * 255.0) as u32), cover(back));
            }
            (warm, light * open * 0.6)
        });
    }

    /// Break a text into lines at spaces; the last one keeps what is left over.
    pub fn wrap(&mut self, text: &str, width: i32, font: Font, most: usize) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            let next = lines.last().map(|l| format!("{l} {word}"));
            match next {
                Some(next) if lines.len() == most || self.text_width(&next, font) <= width => *lines.last_mut().expect("there is one") = next,
                _ => lines.push(word.to_string()),
            }
        }
        lines
    }

    fn font(&mut self, font: Font) -> HFONT {
        let dpi = self.dpi;
        *self.fonts.entry(font).or_insert_with(|| unsafe {
            let (face, size, weight) = match font {
                Font::Text => (w!("Bahnschrift"), 14, 400),
                Font::Small => (w!("Bahnschrift"), 12, 400),
                Font::Bold => (w!("Bahnschrift"), 14, 600),
                Font::Large => (w!("Bahnschrift Light"), 20, 300),
                Font::Huge => (w!("Bahnschrift Light"), 72, 300),
                Font::Tiny => (w!("Bahnschrift"), 10, 600),
                Font::Icon => (signs(), 16, 400),
                Font::BigIcon => (signs(), 22, 400),
                Font::SmallIcon => (signs(), 11, 400),
            };
            CreateFontW(-(size * dpi / 96), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, ANTIALIASED_QUALITY.0 as u32, 0, face)
        })
    }

    /// One line, centred vertically, with … when it does not fit.
    pub fn text(&mut self, text: &str, mut r: RECT, font: Font, color: Color, align: DRAW_TEXT_FORMAT) {
        let mut text: Vec<u16> = text.encode_utf16().collect();
        let area = RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(self.width), bottom: r.bottom.min(self.height) };
        if text.is_empty() || area.left >= area.right || area.top >= area.bottom {
            return;
        }
        let before = self.copy(area);
        unsafe {
            let font = self.font(font);
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, COLORREF((color & 0xff) << 16 | color & 0xff00 | color >> 16 & 0xff));
            DrawTextW(self.dc, &mut text, &mut r, align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
            SelectObject(self.dc, old);
        }
        // Windows clears the transparency where it writes: work out what it should be.
        let (w, part) = (self.width as usize, (area.right - area.left) as usize);
        let pixels = self.pixels();
        for (i, was) in before.chunks_exact(part).enumerate() {
            let at = (area.top as usize + i) * w + area.left as usize;
            for (p, &was) in pixels[at..at + part].iter_mut().zip(was) {
                if *p != was {
                    *p = *p & 0xffffff | text_alpha(was, *p, color) << 24;
                }
            }
        }
    }

    pub fn text_width(&mut self, text: &str, font: Font) -> i32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            let font = self.font(font);
            let old = SelectObject(self.dc, font);
            let _ = GetTextExtentPoint32W(self.dc, &text, &mut size);
            SelectObject(self.dc, old);
        }
        size.cx
    }

    /// Into an ordinary window.
    pub fn show(&self, to: HDC) {
        unsafe {
            let _ = BitBlt(to, 0, 0, self.width, self.height, self.dc, 0, 0, SRCCOPY);
        }
    }

    /// Only one part of it is new; the window stays where it is.
    pub fn float_part(&self, to: HWND, part: RECT) {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let (size, from) = (SIZE { cx: self.width, cy: self.height }, POINT::default());
        let about = UPDATELAYEREDWINDOWINFO { cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32, psize: &size, hdcSrc: self.dc, pptSrc: &from, pblend: &blend, dwFlags: ULW_ALPHA, prcDirty: &part, ..Default::default() };
        unsafe {
            let _ = GdiFlush();
            let _ = UpdateLayeredWindowIndirect(to, &about);
        }
    }

    /// Into a see-through window, which also moves to (`x`, `y`).
    pub fn float(&self, to: HWND, x: i32, y: i32, alpha: f32) {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        unsafe {
            let _ = GdiFlush();
            let _ = UpdateLayeredWindow(to, None, Some(&POINT { x, y }), Some(&SIZE { cx: self.width, cy: self.height }), self.dc, Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap);
            for font in self.fonts.values() {
                let _ = DeleteObject(*font);
            }
            let _ = DeleteDC(self.dc);
        }
    }
}

impl Image {
    fn at(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x >= self.width || y >= self.height { 0 } else { self.pixels[(y * self.width + x) as usize] }
    }

    fn sample(&self, x: f32, y: f32) -> u32 {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (((x - x0) * 256.0) as u32, ((y - y0) * 256.0) as u32);
        let (x, y) = (x0 as i32, y0 as i32);
        if fx == 0 && fy == 0 {
            return self.at(x, y);
        }
        let row = |y| fade(self.at(x, y), 256 - fx) + fade(self.at(x + 1, y), fx);
        fade(row(y), 256 - fy) + fade(row(y + 1), fy)
    }
}

/// How far a point is outside a box around 0,0 whose upper left and lower right corners are cut.
pub fn cut_box(x: f32, y: f32, bx: f32, by: f32, cut: f32) -> f32 {
    (x.abs() - bx).max(y.abs() - by).max(((x + y).abs() - (bx + by - cut)) * std::f32::consts::FRAC_1_SQRT_2)
}

fn text_alpha(was: u32, now: u32, ink: Color) -> u32 {
    let part = |c: u32, shift: u32| (c >> shift & 255) as i32;
    // The channel where the ink differs most tells how much ink landed.
    let shift = [16, 8, 0].into_iter().max_by_key(|&s| (part(ink, s) - part(was, s)).abs()).unwrap_or(0);
    let all = (part(ink, shift) - part(was, shift)).abs().max(1);
    let ink = ((part(now, shift) - part(was, shift)).abs() * 255 / all).min(255) as u32;
    let alpha = was >> 24;
    alpha + (255 - alpha) * ink / 255
}

pub fn premultiplied(color: Color, alpha: u32) -> u32 {
    let part = |shift: u32| (((color >> shift & 255) * alpha + 127) / 255) << shift;
    alpha << 24 | part(16) | part(8) | part(0)
}

pub fn header(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top row first
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn mix(under: Color, top: Color, alpha: u32) -> Color {
    let part = |shift: u32| (((top >> shift & 255) * alpha + (under >> shift & 255) * (255 - alpha) + 127) / 255) << shift;
    part(16) | part(8) | part(0)
}

pub fn readable_on(back: Color) -> Color {
    let light = (back >> 16 & 255) * 299 + (back >> 8 & 255) * 587 + (back & 255) * 114;
    if light > 150_000 { 0x101010 } else { 0xffffff }
}

pub fn inside(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows 10 has the older signs only: every sign we use has to be among them.
    #[test]
    fn every_sign_is_on_windows_10_too() {
        let face = w!("Segoe MDL2 Assets");
        if !has_font(face) {
            return;
        }
        let mut signs: Vec<u16> = Vec::new();
        for file in std::fs::read_dir("src").unwrap() {
            let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
            signs.extend(text.split("\\u{").skip(1).filter_map(|p| u16::from_str_radix(p.split('}').next()?, 16).ok()).filter(|c| (0xe000..0xf900).contains(c)));
        }
        signs.sort();
        signs.dedup();
        assert!(signs.len() > 20);
        let missing: Vec<String> = unsafe {
            let dc = CreateCompatibleDC(None);
            let font = CreateFontW(16, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, 0, 0, face);
            let before = SelectObject(dc, font);
            let mut found = vec![0u16; signs.len()];
            GetGlyphIndicesW(dc, PCWSTR(signs.as_ptr()), signs.len() as i32, found.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS);
            SelectObject(dc, before);
            let _ = (DeleteObject(font), DeleteDC(dc));
            signs.iter().zip(found).filter(|(_, f)| *f == 0xffff).map(|(s, _)| format!("{s:x}")).collect()
        };
        assert!(missing.is_empty(), "{missing:?}");
    }

    const R: fn(i32, i32, i32, i32) -> RECT = |left, top, right, bottom| RECT { left, top, right, bottom };

    #[test]
    fn mixes_colors() {
        assert_eq!(mix(0x000000, 0xffffff, 255), 0xffffff);
        assert_eq!(mix(0x123456, 0xffffff, 0), 0x123456);
        assert_eq!(mix(0x000000, 0xff8000, 128), 0x804000);
        assert_eq!((readable_on(0x0067c0), readable_on(0xffd75e)), (0xffffff, 0x101010));
    }

    #[test]
    fn draws_inside_its_edges_only() {
        let mut c = Canvas::new(40, 20, 96).unwrap();
        c.clear(Some(0));
        c.round(R(-5, -5, 90, 90), 4, 0xffffff, 255);
        assert!(c.pixels().iter().all(|&p| p == 0xffffffff));
        c.clear(Some(0));
        c.round(R(10, 5, 30, 15), 4, 0xffffff, 255);
        let at = |c: &mut Canvas, x: i32, y: i32| c.pixels()[(y * 40 + x) as usize] & 0xffffff;
        assert_eq!((at(&mut c, 20, 10), at(&mut c, 9, 10), at(&mut c, 10, 5)), (0xffffff, 0, 0)); // the corner is cut
        let red = Image { width: 2, height: 2, pixels: vec![0xffff0000, 0, 0, 0xffff0000] };
        c.clear(Some(0x0000ff));
        c.image(&red, 39.0, 19.0, 2.0, 1.0);
        c.image(&red, 40.0, 20.0, 2.0, 1.0); // partly outside
        c.image(&red, 0.0, 0.0, 7.0, 0.5);
        assert_eq!((at(&mut c, 38, 18), at(&mut c, 39, 18)), (0xff0000, 0x0000ff));
        let t = crate::theme::theme(0);
        c.plate(R(-10, -10, 80, 60), 8, &t, 0x202020, 0.9, 1.0);
        c.folder(0.0, 0.0, 64.0, 1.0, &t);
        c.core((0.0, 0.0), 30.0, 1.0, 1.0, &t);
        c.ring((35.0, 10.0), 9.0, 2.0, 0.0, 0.7, |_| 0xffffff, 1.0);
        let part = c.copy(R(3, 4, 9, 8));
        c.paste(R(30, 10, 36, 14), &part);
        assert_eq!(at(&mut c, 30, 10), at(&mut c, 3, 4));
    }

    /// The fast middle of a plate must not show against its slow edge.
    #[test]
    fn plates_have_no_seam() {
        let t = crate::theme::theme(0);
        for (r, cut) in [(R(10, 10, 190, 130), 26), (R(20, 20, 60, 50), 14)] {
            let mut c = Canvas::new(200, 140, 96).unwrap();
            c.clear(None);
            c.plate(r, cut, &t, 0x204060, 0.9, 0.0);
            let y = (r.top + r.bottom) / 2;
            let row: Vec<u32> = (r.left + 4..r.right - 4).map(|x| c.pixels()[(y * 200 + x) as usize]).collect();
            assert!(row.iter().all(|p| *p == row[0]), "{row:x?}");
        }
    }

    #[test]
    fn rings_fill_clockwise_from_the_top() {
        let mut c = Canvas::new(100, 100, 96).unwrap();
        c.clear(None);
        c.ring((50.0, 50.0), 40.0, 4.0, 0.0, 0.5, |_| 0xffffff, 1.0);
        let at = |c: &mut Canvas, x: i32, y: i32| c.pixels()[(y * 100 + x) as usize] >> 24;
        assert!(at(&mut c, 90, 50) > 200 && at(&mut c, 9, 50) == 0 && at(&mut c, 50, 50) == 0);
    }

    #[test]
    fn text_keeps_glass_clear() {
        let mut c = Canvas::new(80, 30, 96).unwrap();
        c.clear(None);
        c.round(R(0, 0, 80, 30), 0, 0x202020, 128);
        let glass = c.pixels()[0];
        c.text("Hello", R(4, 0, 80, 30), Font::Text, 0xffffff, DT_LEFT);
        assert_eq!((c.pixels()[0], glass >> 24), (glass, 128));
        assert!(c.pixels().iter().all(|&p| p >> 24 >= 128 && [16, 8, 0].iter().all(|s| p >> s & 255 <= (p >> 24) + 2)));
        assert!(c.pixels().iter().any(|&p| p >> 24 > 220));
        assert!(c.text_width("Hello", Font::Text) > c.text_width("H", Font::Text));
    }
}
