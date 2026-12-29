//! The talk panel and the pages of the setup: what they show and where.
use crate::{ai::*, canvas::*, panel::*, theme::*};
use windows::Win32::{Foundation::RECT, Graphics::Gdi::*};

pub const NAMES: [&str; 6] = ["Jarvis", "Nova", "Zara", "Atlas", "Orbit", "Mira"];

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Mood {
    #[default]
    Rest,
    Listening,
    Thinking,
    Speaking,
}

pub const LANGUAGES: [(&str, &str); 4] = [("auto", "Auto"), ("en", "Eng"), ("ur", "Urdu"), ("hi", "Hindi")];

pub struct Talk {
    pub name: String,
    /// What was said; true is you.
    pub lines: Vec<(bool, String)>,
    pub field: String,
    pub mood: Mood,
    /// Listen for the name all the time.
    pub always: bool,
    pub aloud: bool,
    pub model: Option<usize>,
    pub hears: bool,
    /// Which of `LANGUAGES` is spoken.
    pub language: usize,
    /// The last request was spoken, so an answer that asks something may be answered.
    pub spoken: bool,
    /// An answer that is being said while it is made: who adds to it, and how many sentences
    /// it has already.
    pub saying: Option<(std::sync::mpsc::Sender<String>, usize)>,
    /// It asked whether it may do this.
    pub pending: Option<(crate::hands::Power, std::time::Instant)>,
    pub level: f32,
}

impl Default for Talk {
    fn default() -> Self {
        Self { name: NAMES[0].into(), lines: vec![], field: String::new(), mood: Mood::Rest, always: false, aloud: true, model: None, hears: false, language: 0, spoken: false, pending: None, saying: None, level: 0.0 }
    }
}

impl Talk {
    pub fn hint(&self) -> String {
        if self.always { format!("Say “Hello {}”, or press Ctrl+Alt+J", self.name) } else { format!("{} is here: Ctrl+Alt+J", self.name) }
    }

    pub fn add(&mut self, mine: bool, text: impl Into<String>) {
        self.lines.push((mine, text.into()));
        if self.lines.len() > 30 {
            self.lines.remove(0);
        }
    }
}

pub const WANTS: [(&str, &str, &str); 6] = [
    ("\u{e7f4}", "A desktop of my own", "a sky of its own and glass icons, over the ones of Windows"),
    ("\u{e708}", "Dark apps", "apps and Windows itself use their dark colours"),
    ("\u{e90e}", "Hide the Windows taskbar", "completely; it is back when Lucidesk ends"),
    ("\u{e765}", "The Windows key opens the Hub", "Ctrl+Alt+Space always does"),
    ("\u{e7e8}", "Start with Windows", "for this account only"),
    ("\u{e72e}", "The lock screen too", "our sky behind the clock of Windows, instead of its picture"),
];

#[derive(Default)]
pub struct Setup {
    pub page: usize,
    pub first: bool,
    pub wants: [bool; 6],
    pub spec: Spec,
    pub model: usize,
    pub advice: Option<usize>,
    pub here: [bool; 5],
    pub progress: Progress,
    /// How the settings of Windows were before the first setup, packed.
    pub before: usize,
    /// Does everything work? A name, yes or no, and more about it.
    pub checks: Vec<(&'static str, bool, String)>,
}

pub fn size(bytes: u64) -> String {
    if bytes < 1_000_000_000 { format!("{} MB", bytes / 1_000_000) } else { format!("{:.1} GB", bytes as f64 / 1e9) }
}

impl Panel {
    pub fn talk(&mut self, c: &mut Canvas, s: &Show) {
        let (t, k) = (s.theme, s.talk);
        let place = Self::place;
        let middle = place(c, 202, 84, 0, 0);
        let beat = match k.mood {
            Mood::Listening => 0.15 + k.level * 0.85,
            Mood::Speaking => 0.45 + 0.35 * (s.clock * 9.0).sin() * (s.clock * 3.7).sin(),
            Mood::Thinking => 0.25 + 0.2 * (s.clock * 4.0).sin(),
            Mood::Rest => 0.05,
        };
        c.core((middle.left as f32, middle.top as f32), c.px(40) as f32, s.clock * if k.mood == Mood::Thinking { 3.0 } else { 1.0 }, beat, &t);
        let about = match k.mood {
            Mood::Listening => "listening…".to_string(),
            Mood::Thinking => "thinking…".into(),
            _ if k.model.is_none() => "understands commands; Setup gives it a mind".into(),
            _ if crate::web::on() => "thinks on this computer, may look things up online".into(),
            _ => "runs on this computer only".into(),
        };
        c.text(&k.name, place(c, 102, 146, 200, 28), Font::Large, t.text, DT_CENTER);
        c.text(&about, place(c, 22, 172, 360, 20), Font::Small, if k.mood == Mood::Listening { t.aura[2] } else { t.quiet }, DT_CENTER);

        // The conversation, newest at the bottom
        let area = place(c, 16, 200, 372, 300);
        let mut bottom = area.bottom;
        let line = c.px(19);
        for (mine, text) in k.lines.iter().rev() {
            let lines = c.wrap(text, c.px(284), Font::Text, 13);
            let high = lines.len() as i32 * line + c.px(16);
            if bottom - high < area.top {
                break;
            }
            let wide = lines.iter().map(|l| c.text_width(l, Font::Text)).max().unwrap_or(0).min(c.px(290)) + c.px(26);
            let left = if *mine { area.right - wide } else { area.left };
            let r = RECT { left, top: bottom - high, right: left + wide, bottom };
            c.plate(r, c.px(12), &t, if *mine { mix(t.field, t.aura[0], 90) } else { t.field }, 1.0, if *mine { 0.15 } else { 0.35 });
            for (i, l) in lines.iter().enumerate() {
                let top = r.top + c.px(8) + i as i32 * line;
                c.text(l, RECT { left: r.left + c.px(12), top, right: r.right - c.px(8), bottom: top + line }, Font::Text, t.text, DT_LEFT);
            }
            bottom -= high + c.px(8);
        }
        if k.lines.is_empty() {
            for (i, say) in ["“Open Chrome”", "“Awaz kam karo”", "“Set a timer for ten minutes”", "“What time is it?”"].iter().enumerate() {
                c.text(say, place(c, 16, 270 + i as i32 * 32, 372, 28), Font::Text, mix(t.back, t.quiet, 190 - i as u32 * 30), DT_CENTER);
            }
        }

        let mic = place(c, 16, 512, 46, 42);
        let open = k.mood == Mood::Listening;
        c.plate(mic, c.px(12), &t, if open { t.aura[1] } else { t.field }, 1.0, 0.3 + 0.7 * self.glow.level(Touch::Mic));
        c.text("\u{e720}", mic, Font::Icon, if open { readable_on(t.aura[1]) } else { t.text }, DT_CENTER);
        self.spots.push((Touch::Mic, mic));
        let field = place(c, 70, 512, 318, 42);
        c.plate(field, c.px(12), &t, t.field, 1.0, 0.35);
        let inner = RECT { left: field.left + c.px(14), right: field.right - c.px(12), ..field };
        if k.field.is_empty() {
            c.text("Type or speak", RECT { left: inner.left + c.px(6), ..inner }, Font::Text, t.quiet, DT_LEFT);
        }
        // Keep the end of a long line in sight.
        let mut shown = k.field.as_str();
        while c.text_width(shown, Font::Text) > inner.right - inner.left - c.px(4) {
            shown = &shown[shown.chars().next().map_or(0, |c| c.len_utf8())..];
        }
        c.text(shown, inner, Font::Text, t.text, DT_LEFT);
        if k.mood == Mood::Rest || s.clock % 1.0 < 0.55 {
            let x = inner.left + c.text_width(shown, Font::Text) + c.px(1);
            c.round(RECT { left: x, top: field.top + c.px(12), right: x + c.px(2), bottom: field.bottom - c.px(12) }, 0, t.aura[2], 255);
        }
        let row = [(Touch::Aloud, if k.aloud { "\u{e767}" } else { "\u{e74f}" }, String::new(), k.aloud, 34), (Touch::Web, "\u{e774}", String::new(), crate::web::on(), 34), (Touch::Always, "\u{e8d6}", format!("“Hello {}”", k.name), k.always, 134), (Touch::Name, "", "Name".into(), false, 50), (Touch::Language, "", LANGUAGES[k.language].1.into(), false, 50), (Touch::ToSetup, "\u{e713}", String::new(), false, 34)];
        let mut x = 16;
        for (touch, icon, name, on, wide) in row {
            let r = place(c, x, 562, wide, 30);
            c.round(r, c.px(8), if on { t.aura[1] } else { t.over }, if on { 60 } else { 12 } + (self.glow.level(touch) * 24.0) as u32);
            let icon = match touch {
                Touch::Always => "\u{e720}",
                _ => icon,
            };
            let gap = if icon.is_empty() { 0 } else { 22 };
            c.text(icon, RECT { left: r.left + c.px(10), ..r }, Font::SmallIcon, if on { t.aura[2] } else { t.quiet }, DT_LEFT);
            c.text(&name, RECT { left: r.left + c.px(10 + gap), right: r.right - c.px(4), ..r }, Font::Small, t.text, DT_LEFT);
            self.spots.push((touch, r));
            x += wide + 7;
        }
    }

    fn button(&mut self, c: &mut Canvas, t: &Theme, touch: Touch, text: &str, r: RECT, main: bool) {
        c.plate(r, c.px(13), t, if main { t.aura[1] } else { t.field }, 1.0, if main { 0.6 + 0.4 * self.glow.level(touch) } else { 0.15 + 0.7 * self.glow.level(touch) });
        c.text(text, r, if main { Font::Bold } else { Font::Text }, if main { readable_on(t.aura[1]) } else { t.text }, DT_CENTER);
        self.spots.push((touch, r));
    }

    pub fn setup(&mut self, c: &mut Canvas, s: &Show) {
        let (t, k) = (s.theme, s.setup);
        let place = Self::place;
        let close = place(c, 506, 14, 32, 32);
        c.round(close, c.px(8), t.over, 8 + (self.glow.level(Touch::Close) * 30.0) as u32);
        c.text("\u{e8bb}", close, Font::SmallIcon, t.quiet, DT_CENTER);
        self.spots.push((Touch::Close, close));
        for i in 0..3 {
            c.round(place(c, 28 + i * 34, 26, 26, 4), c.px(2), if i as usize <= k.page { t.heat((i as f32 / 2.0).min(1.0)) } else { t.over }, if i as usize <= k.page { 255 } else { 40 });
        }
        let head = |c: &mut Canvas, title: &str, about: &str| {
            c.text(title, place(c, 28, 42, 470, 36), Font::Large, t.text, DT_LEFT);
            c.text(about, place(c, 28, 76, 500, 22), Font::Text, t.quiet, DT_LEFT);
        };
        match k.page {
            0 => {
                head(c, if k.first { "Hello. Let us make this Windows yours." } else { "Your colours" }, "Pick the light you want to live in.");
                for (i, (name, _)) in AURAS.iter().enumerate() {
                    let r = place(c, 28 + i as i32 * 125, 122, 117, 300);
                    let on = i == s.aura_at;
                    let own = theme(i);
                    c.plate(r, c.px(18), &own, own.back, 1.0, if on { 1.0 } else { 0.15 + 0.5 * self.glow.level(Touch::PickAura(i)) });
                    let mid = ((r.left + r.right) as f32 / 2.0, r.top as f32 + c.px(112) as f32);
                    c.core(mid, c.px(30) as f32, s.clock + i as f32 * 2.0, if on { 0.5 } else { 0.1 }, &own);
                    c.text(name, RECT { top: r.bottom - c.px(84), bottom: r.bottom - c.px(56), ..r }, Font::Bold, own.text, DT_CENTER);
                    for (j, color) in own.aura.iter().enumerate() {
                        let x = (r.left + r.right) / 2 + (j as i32 - 1) * c.px(22);
                        let y = r.bottom - c.px(38);
                        c.round(RECT { left: x - c.px(8), top: y, right: x + c.px(8), bottom: y + c.px(6) }, c.px(3), *color, 255);
                    }
                    self.spots.push((Touch::PickAura(i), r));
                }
                c.text("You can change it at any time.", place(c, 28, 440, 400, 22), Font::Small, t.quiet, DT_LEFT);
                self.button(c, &t, Touch::Page(1), "Next", place(c, 388, 508, 140, 46), true);
            }
            1 => {
                head(c, "Change my whole Windows", "Everything here can be undone with one press.");
                for (i, (icon, name, about)) in WANTS.iter().enumerate() {
                    let (touch, on) = (Touch::Want(i), k.wants[i]);
                    let r = place(c, 28, 112 + i as i32 * 64, 500, 58);
                    c.plate(r, c.px(14), &t, if on { mix(t.field, t.heat(i as f32 / 5.0), 60) } else { t.field }, 1.0, if on { 0.4 } else { 0.1 } + 0.5 * self.glow.level(touch));
                    c.text(icon, RECT { left: r.left + c.px(18), right: r.left + c.px(50), ..r }, Font::Icon, if on { t.text } else { t.quiet }, DT_LEFT);
                    c.text(name, RECT { left: r.left + c.px(58), top: r.top + c.px(8), right: r.right - c.px(80), bottom: r.top + c.px(30) }, Font::Bold, t.text, DT_LEFT);
                    c.text(about, RECT { left: r.left + c.px(58), top: r.top + c.px(29), right: r.right - c.px(76), bottom: r.top + c.px(49) }, Font::Small, t.quiet, DT_LEFT);
                    let sw = RECT { left: r.right - c.px(62), top: r.top + c.px(18), right: r.right - c.px(18), bottom: r.top + c.px(40) };
                    c.round(sw, c.px(11), if on { t.aura[1] } else { t.over }, if on { 255 } else { 30 });
                    let x = if on { sw.right - c.px(20) } else { sw.left + c.px(2) };
                    c.round(RECT { left: x, top: sw.top + c.px(2), right: x + c.px(18), bottom: sw.bottom - c.px(2) }, c.px(9), if on { readable_on(t.aura[1]) } else { t.text }, 255);
                    self.spots.push((touch, r));
                }
                if !k.first {
                    self.button(c, &t, Touch::GiveBack, "Give my Windows back", place(c, 28, 508, 196, 46), false);
                } else {
                    self.button(c, &t, Touch::Page(0), "Back", place(c, 28, 508, 100, 46), false);
                }
                self.button(c, &t, Touch::Transform, if k.first { "Transform it" } else { "Apply" }, place(c, 358, 508, 170, 46), true);
            }
            3 => {
                head(c, "Does everything work?", "Looked at just now.");
                for (i, (name, ok, about)) in k.checks.iter().enumerate() {
                    let r = place(c, 28, 112 + i as i32 * 47, 500, 41);
                    c.plate(r, c.px(10), &t, t.field, 1.0, if *ok { 0.3 } else { 0.05 });
                    c.text(if *ok { "\u{e73e}" } else { "\u{e711}" }, RECT { left: r.left + c.px(14), ..r }, Font::SmallIcon, if *ok { t.aura[1] } else { t.quiet }, DT_LEFT);
                    c.text(name, RECT { left: r.left + c.px(44), right: r.left + c.px(220), ..r }, Font::Bold, if *ok { t.text } else { t.quiet }, DT_LEFT);
                    c.text(about, RECT { left: r.left + c.px(224), right: r.right - c.px(14), ..r }, Font::Small, t.quiet, DT_RIGHT);
                }
                self.button(c, &t, Touch::Page(1), "Change something", place(c, 28, 508, 170, 46), false);
                self.button(c, &t, Touch::Close, "Done", place(c, 388, 508, 140, 46), true);
            }
            _ => self.mind(c, s),
        }
    }

    /// The page about the model: this computer first, then what fits it.
    fn mind(&mut self, c: &mut Canvas, s: &Show) {
        let (t, k) = (s.theme, s.setup);
        let place = Self::place;
        c.text(&format!("Give {} a mind", s.talk.name), place(c, 28, 42, 470, 36), Font::Large, t.text, DT_LEFT);
        c.text("It lives here. Your words stay on this computer, except web searches.", place(c, 28, 76, 500, 22), Font::Text, t.quiet, DT_LEFT);
        let p = &k.spec;
        let video = if p.video >= 1.0 { format!("{}, {:.0} GB of its own", p.gpu, p.video) } else { format!("{}, shares the memory", p.gpu) };
        let facts = [("PROCESSOR", format!("{}, {} threads", p.cpu, p.threads)), ("MEMORY", format!("{:.0} GB", p.ram)), ("GRAPHICS", video), ("FREE ON THE DISK", format!("{:.1} GB", p.free))];
        for (i, (name, value)) in facts.iter().enumerate() {
            let (x, wide) = if i % 2 == 0 { (28, 330) } else { (366, 162) };
            let y = 108 + i as i32 / 2 * 44;
            c.text(name, place(c, x, y, wide, 16), Font::Tiny, t.aura[2], DT_LEFT);
            c.text(value, place(c, x, y + 14, wide, 22), Font::Text, t.text, DT_LEFT);
        }
        for (i, m) in MODELS.iter().enumerate() {
            let touch = Touch::PickModel(i);
            let r = place(c, 28, 204 + i as i32 * 44, 500, 38);
            let (on, fits) = (i == k.model, p.carries(m));
            c.plate(r, c.px(10), &t, if on { mix(t.field, t.aura[0], 90) } else { t.field }, 1.0, if on { 0.8 } else { 0.05 + 0.5 * self.glow.level(touch) });
            c.text(m.name, RECT { left: r.left + c.px(14), right: r.left + c.px(140), ..r }, Font::Bold, if fits { t.text } else { t.quiet }, DT_LEFT);
            c.text(m.about, RECT { left: r.left + c.px(144), right: r.right - c.px(170), ..r }, Font::Small, t.quiet, DT_LEFT);
            let (state, color) = if k.here[i] {
                ("is here", t.aura[1])
            } else if k.advice == Some(i) {
                ("best for you", t.aura[2])
            } else if !fits {
                ("too large", t.quiet)
            } else {
                ("", t.quiet)
            };
            c.text(state, RECT { left: r.right - c.px(166), right: r.right - c.px(72), ..r }, Font::Small, color, DT_RIGHT);
            c.text(&size(m.part.bytes), RECT { left: r.right - c.px(68), right: r.right - c.px(12), ..r }, Font::Small, t.text, DT_RIGHT);
            self.spots.push((touch, r));
        }
        let g = &k.progress;
        let all = fetch_size(k.model, p);
        let about = if let Some(why) = &g.trouble {
            why.clone()
        } else if g.running {
            format!("{} of {}, {}", size(g.got), size(g.all), g.doing)
        } else if k.here[k.model] {
            "Everything is here. Talk to it with Ctrl+Alt+J.".into()
        } else {
            match k.advice {
                Some(i) if i == k.model => format!("This suits your computer. Shall I download it? {} in all, with the ears.", size(all)),
                None => "This computer has little memory or room. Commands work without a model.".into(),
                _ if !p.carries(&MODELS[k.model]) => "Too large for this computer: it would be very slow, or not start.".into(),
                _ => format!("Shall I download it? {} in all, with the ears.", size(all)),
            }
        };
        c.text(&about, place(c, 28, 430, 500, 22), Font::Text, if g.trouble.is_some() { t.aura[2] } else { t.text }, DT_LEFT);
        if g.running {
            let bar = place(c, 28, 460, 500, 8);
            c.round(bar, c.px(4), t.over, 30);
            let part = g.got as f32 / g.all.max(1) as f32;
            for i in 0..50 {
                let at = i as f32 / 50.0;
                if at < part {
                    let x = bar.left + (bar.right - bar.left) * i / 50;
                    c.round(RECT { left: x, right: x + c.px(8), ..bar }, c.px(2), t.heat(at), 255);
                }
            }
        } else {
            c.text("The model: Qwen, Apache 2.0, and Whisper, MIT, from huggingface.co", place(c, 28, 452, 500, 18), Font::Small, t.quiet, DT_LEFT);
            c.text("What runs it: llama.cpp and whisper.cpp, MIT, from github.com", place(c, 28, 470, 500, 18), Font::Small, t.quiet, DT_LEFT);
        }
        if g.running {
            self.button(c, &t, Touch::StopFetch, "Stop", place(c, 428, 508, 100, 46), false);
            self.button(c, &t, Touch::Close, "Go on in the background", place(c, 28, 508, 210, 46), false);
        } else if k.here[k.model] {
            self.button(c, &t, Touch::Page(3), "Check everything", place(c, 28, 508, 170, 46), false);
            self.button(c, &t, Touch::Use, &format!("Talk to {}", s.talk.name), place(c, 358, 508, 170, 46), true);
        } else {
            self.button(c, &t, Touch::Close, "Not now", place(c, 28, 508, 110, 46), false);
            let room = p.free > all as f64 / 1e9 + 0.5;
            if room {
                self.button(c, &t, Touch::Download, &format!("Download {}", size(all)), place(c, 338, 508, 190, 46), true);
            } else {
                c.text("not enough room on the disk", place(c, 288, 508, 240, 46), Font::Small, t.aura[2], DT_RIGHT);
            }
        }
    }
}
