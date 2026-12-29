//! The colours: deep ink with an "aura" of three glowing colours.
use crate::canvas::{mix, Color};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const AURAS: [(&str, [Color; 3]); 4] = [
    ("Ember", [0x7a4dff, 0xff4f7b, 0xffb03a]),
    ("Reef", [0x2b6bff, 0x12d6c3, 0xd6ff5c]),
    ("Orchid", [0x3a4bff, 0xb44dff, 0xff7ad9]),
    ("Mint", [0x0fa3a3, 0x5cffa8, 0xf4ffd0]),
];

#[derive(Clone, Copy)]
pub struct Theme {
    pub back: Color,
    pub side: Color,
    pub text: Color,
    pub quiet: Color,
    pub accent: Color,
    pub field: Color,
    /// Laid over `back` for hover and selection.
    pub over: Color,
    pub aura: [Color; 3],
}

pub fn theme(aura: usize) -> Theme {
    let aura = AURAS[aura % AURAS.len()].1;
    let tint = |base: Color, by: u32| mix(base, aura[0], by);
    Theme { back: tint(0x08080e, 12), side: tint(0x0c0b14, 20), text: 0xf6f3ff, quiet: 0xa8a3bd, accent: aura[1], field: tint(0x14131f, 26), over: 0xffffff, aura }
}

impl Theme {
    /// A place on the way through the three colours, 0 to 1.
    pub fn heat(&self, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0) * 2.0;
        let (a, b, t) = if t < 1.0 { (self.aura[0], self.aura[1], t) } else { (self.aura[1], self.aura[2], t - 1.0) };
        mix(a, b, (t * 255.0) as u32)
    }
}

/// The "Animation effects" switch in Windows accessibility settings.
pub fn may_move() -> bool {
    let mut on = 1i32;
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&mut on as *mut i32).cast()), Default::default());
    }
    on != 0
}
