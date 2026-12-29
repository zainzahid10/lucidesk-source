//! Every menu of this program: the same dark glass, cut corners and light as everything else.
//! What is in it comes from us or, for files and folders, from Windows (see `menu`).
use crate::{
    canvas::{inside, mix, Canvas, Font, Image},
    motion,
    theme::Theme,
};
use std::{
    sync::{atomic::*, Mutex},
    time::Instant,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmFlush, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

#[derive(Default, Clone)]
pub enum More {
    #[default]
    None,
    Ready(Vec<Item>),
    /// A menu of Windows, filled when it opens, and its place in the one above.
    Theirs(isize, i32),
}

#[derive(Default, Clone)]
pub struct Item {
    pub id: u32,
    pub text: String,
    /// The keys that do the same
    pub keys: String,
    pub sign: &'static str,
    pub picture: Option<Image>,
    pub off: bool,
    pub ticked: bool,
    pub line: bool,
    pub more: More,
}

impl Item {
    pub fn new(id: u32, text: &str) -> Self {
        let (text, keys) = text.split_once('\t').unwrap_or((text, ""));
        Self { id, text: text.into(), keys: keys.into(), ..Default::default() }
    }

    pub fn line() -> Self {
        Self { line: true, ..Default::default() }
    }

    fn opens(&self) -> bool {
        !matches!(self.more, More::None)
    }
}

/// No line at the beginning, at the end, or after another one.
pub fn tidy(items: &mut Vec<Item>) {
    let mut last = true;
    items.retain(|i| !(std::mem::replace(&mut last, i.line) && i.line));
    if items.last().is_some_and(|i| i.line) {
        items.pop();
    }
}

const ROW: i32 = 34;
const LINE: i32 = 11;
/// Room around the plate for its light.
const RIM: i32 = 8;
const PAD: i32 = 7;

struct Level {
    window: HWND,
    canvas: Canvas,
    items: Vec<Item>,
    rows: Vec<RECT>,
    at: POINT,
    /// How far a menu that is taller than the screen is rolled, and how far it can be.
    roll: (i32, i32),
    lit: Option<usize>,
    began: Instant,
}

impl Level {
    /// `beside` is the row it opens from; without one it opens at a point.
    fn new(items: Vec<Item>, beside: RECT, sub: bool, t: &Theme) -> Option<Self> {
        unsafe {
            let monitor = MonitorFromPoint(POINT { x: beside.left, y: beside.top }, MONITOR_DEFAULTTONEAREST);
            let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut about);
            let (mut dpi, mut same) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            #[cfg(test)]
            if DPI.load(Ordering::Relaxed) > 0 {
                dpi = DPI.load(Ordering::Relaxed);
            }
            let mut c = Canvas::new(8, 8, dpi as i32).ok()?;
            let mut widest = 0;
            for i in &items {
                let keys = if i.keys.is_empty() { 0 } else { c.text_width(&i.keys, Font::Small) + c.px(28) };
                widest = widest.max(c.text_width(&i.text, Font::Text) + keys);
            }
            let (rim, pad) = (c.px(RIM), c.px(PAD));
            let width = (widest + c.px(42 + 40)).clamp(c.px(190), c.px(420)) + 2 * (rim + pad);
            let mut y = rim + pad;
            let mut rows = Vec::with_capacity(items.len());
            for i in &items {
                let top = y;
                y += c.px(if i.line { LINE } else { ROW });
                rows.push(RECT { left: rim + pad, top, right: width - rim - pad, bottom: y });
            }
            let whole = y + rim + pad;
            let work = about.rcWork;
            let height = whole.min(work.bottom - work.top);
            // To the right and down when there is room, else the other way.
            let x = if beside.right - rim + width <= work.right { beside.right - rim } else { beside.left + rim - width };
            let down = beside.top - rim - if sub { pad } else { 0 };
            let top = if down + height <= work.bottom + rim {
                down
            } else if sub {
                work.bottom + rim - height
            } else {
                beside.bottom + rim - height
            };
            let at = POINT { x: x.clamp(work.left - rim, (work.right + rim - width).max(work.left)), y: top.clamp(work.top - rim, (work.bottom + rim - height).max(work.top - rim)) };
            let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let window = CreateWindowExW(style, w!("LucideskPopup"), w!("Lucidesk Menu"), WS_POPUP, at.x, at.y, 0, 0, None, None, GetModuleHandleW(None).ok()?, None).ok()?;
            let canvas = Canvas::new(width, height, dpi as i32).ok()?;
            let mut l = Self { window, canvas, items, rows, at, roll: (0, whole - height), lit: None, began: Instant::now() };
            l.draw(t);
            l.float();
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            Some(l)
        }
    }

    fn draw(&mut self, t: &Theme) {
        let c = &mut self.canvas;
        c.clear(None);
        let rim = c.px(RIM);
        let whole = RECT { left: rim, top: rim, right: c.width - rim, bottom: c.height - rim };
        let cut = c.px(14);
        c.plate(whole, cut, t, t.side, 0.97, 0.55);
        for (i, (item, r)) in self.items.iter().zip(&self.rows).enumerate() {
            let r = RECT { top: r.top - self.roll.0, bottom: r.bottom - self.roll.0, ..*r };
            if r.top < whole.top + c.px(2) || r.bottom > whole.bottom - c.px(2) {
                continue;
            }
            let (left, wide) = (r.left as f32, (r.right - r.left) as f32);
            if item.line {
                let y = (r.top + r.bottom) / 2;
                let thin = RECT { left: r.left + c.px(8), top: y, right: r.right - c.px(8), bottom: y + c.px(1).max(1) };
                c.shade(thin, |x, _| (t.heat((x - left) / wide), 0.28));
                continue;
            }
            let lit = self.lit == Some(i) && !item.off;
            if lit {
                let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
                let (bx, by, cut) = (wide / 2.0, (r.bottom - r.top) as f32 / 2.0, c.px(9) as f32);
                c.shade(r, |x, y| {
                    let d = crate::canvas::cut_box(x - cx, y - cy, bx, by, cut);
                    let k = (x - left) / wide;
                    (t.heat(k), (0.5 - d).clamp(0.0, 1.0) * (0.42 - 0.26 * k))
                });
                let mark = RECT { left: r.left, top: r.top + c.px(10), right: r.left + c.px(3), bottom: r.bottom - c.px(10) };
                let round = c.px(1);
                c.round(mark, round, t.aura[2], 255);
            }
            let color = if item.off { mix(t.side, t.quiet, 120) } else { t.text };
            let sign = RECT { left: r.left + c.px(10), right: r.left + c.px(34), ..r };
            if item.ticked {
                c.text("\u{e73e}", sign, Font::SmallIcon, t.aura[2], DT_LEFT);
            } else if let Some(p) = &item.picture {
                let (x, y, size) = ((r.left + c.px(18)) as f32, (r.top + r.bottom) as f32 / 2.0, c.px(16) as f32);
                c.image(p, x, y, size, if item.off { 0.4 } else { 1.0 });
            } else if !item.sign.is_empty() {
                let shade = if lit { t.text } else { mix(t.quiet, t.accent, if item.off { 0 } else { 110 }) };
                c.text(item.sign, sign, Font::Icon, shade, DT_LEFT);
            }
            let keys = if item.keys.is_empty() { 0 } else { c.text_width(&item.keys, Font::Small) + c.px(12) };
            let end = c.px(if item.opens() { 28 } else { 10 }) + keys;
            c.text(&item.text, RECT { left: r.left + c.px(42), right: r.right - end, ..r }, Font::Text, color, DT_LEFT);
            if item.opens() {
                c.text("\u{e76c}", RECT { right: r.right - c.px(10), ..r }, Font::SmallIcon, if lit { t.text } else { t.quiet }, DT_RIGHT);
            } else if keys > 0 {
                c.text(&item.keys, RECT { right: r.right - c.px(12), ..r }, Font::Small, t.quiet, DT_RIGHT);
            }
        }
        // More above or below
        let edge = c.px(14);
        if self.roll.0 > 0 {
            c.text("\u{e70e}", RECT { bottom: whole.top + edge, ..whole }, Font::SmallIcon, t.aura[2], DT_CENTER);
        }
        if self.roll.0 < self.roll.1 {
            c.text("\u{e70d}", RECT { top: whole.bottom - edge, ..whole }, Font::SmallIcon, t.aura[2], DT_CENTER);
        }
    }

    /// It rises a little while it appears. True until it has arrived.
    fn float(&self) -> bool {
        let k = if MOVES.load(Ordering::Relaxed) { (self.began.elapsed().as_secs_f32() / motion::seconds(0.13)).min(1.0) } else { 1.0 };
        let k = 1.0 - (1.0 - k).powi(3);
        self.canvas.float(self.window, self.at.x, self.at.y + (self.canvas.px(8) as f32 * (1.0 - k)) as i32, k);
        k < 1.0
    }

    fn renew(&mut self, t: &Theme) {
        self.draw(t);
        self.float();
    }

    fn area(&self) -> RECT {
        let rim = self.canvas.px(RIM);
        RECT { left: self.at.x + rim, top: self.at.y + rim, right: self.at.x + self.canvas.width - rim, bottom: self.at.y + self.canvas.height - rim }
    }

    /// The row at a point of its window.
    fn hit(&self, p: POINT) -> Option<usize> {
        (0..self.rows.len()).find(|&i| !self.items[i].line && inside(self.rows[i], p.x, p.y + self.roll.0))
    }

    fn row_on_screen(&self, i: usize) -> RECT {
        let r = self.rows[i];
        let (x, y) = (self.at.x, self.at.y - self.roll.0);
        RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }
    }

    fn roll_by(&mut self, by: i32) {
        self.roll.0 = (self.roll.0 + by).clamp(0, self.roll.1.max(0));
    }

    /// The next row up or down that can be chosen.
    fn step(&mut self, by: i32) {
        let n = self.items.len() as i32;
        let start = self.lit.map_or(if by > 0 { -1 } else { n }, |i| i as i32);
        self.lit = (1..=n).map(|k| (start + by * k).rem_euclid(n) as usize).find(|&i| !self.items[i].line && !self.items[i].off).or(self.lit);
        if let Some(i) = self.lit {
            let (r, edge) = (self.rows[i], self.canvas.px(RIM + PAD));
            if r.top - self.roll.0 < edge {
                self.roll_by(r.top - self.roll.0 - edge);
            } else if r.bottom - self.roll.0 > self.canvas.height - edge {
                self.roll_by(r.bottom - self.roll.0 - self.canvas.height + edge);
            }
        }
    }

    /// The next entry that begins with this letter.
    fn letter(&mut self, key: u16) {
        let Some(c) = char::from_u32(key as u32).filter(|c| c.is_ascii_alphanumeric()) else { return };
        let (n, start) = (self.items.len(), self.lit.map_or(0, |i| i + 1));
        let found = (0..n).map(|k| (start + k) % n).find(|&i| !self.items[i].off && self.items[i].text.chars().next().is_some_and(|x| x.eq_ignore_ascii_case(&c)));
        self.lit = found.or(self.lit);
    }
}

impl Drop for Level {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

static MOVES: AtomicBool = AtomicBool::new(true);
/// Where our menus are, for the hook that sees every press of the mouse.
static AREAS: Mutex<Vec<RECT>> = Mutex::new(Vec::new());
static FIRST: AtomicIsize = AtomicIsize::new(0);
const AWAY: u32 = WM_APP + 60;

/// A press anywhere else puts the menu away, whoever owns the window there. It looks at
/// nothing but the place, and is there only while a menu is open.
unsafe extern "system" fn pressed(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wp.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        let at = (*(lp.0 as *const MSLLHOOKSTRUCT)).pt;
        if !AREAS.lock().unwrap().iter().any(|r| inside(*r, at.x, at.y)) {
            let _ = PostMessageW(HWND(FIRST.load(Ordering::Relaxed) as _), AWAY, WPARAM(0), LPARAM(0));
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

unsafe extern "system" fn popup_proc(w: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE => {
            let _ = PostMessageW(w, AWAY, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        _ => DefWindowProcW(w, message, wp, lp),
    }
}

fn register() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let module = GetModuleHandleW(None).unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(popup_proc), hInstance: module.into(), hCursor: cursor, lpszClassName: w!("LucideskPopup"), ..Default::default() });
    });
}

fn areas(levels: &[Level]) {
    *AREAS.lock().unwrap() = levels.iter().map(|l| l.area()).collect();
}

/// Show a menu at `at` and wait for a choice; 0 when there is none. `fill` reads a menu of
/// Windows when it opens. `frame` draws what else moves meanwhile, and tells whether it did.
pub fn track(owner: HWND, items: Vec<Item>, at: POINT, t: &Theme, moves: bool, mut fill: impl FnMut(isize, i32) -> Vec<Item>, mut frame: impl FnMut() -> bool) -> u32 {
    if items.is_empty() {
        return 0;
    }
    register();
    unsafe {
        MOVES.store(moves, Ordering::Relaxed);
        let _ = SetForegroundWindow(owner); // the keys come to it
        let front = GetForegroundWindow();
        let Some(first) = Level::new(items, RECT { left: at.x, top: at.y, right: at.x, bottom: at.y }, false, t) else { return 0 };
        let root = first.window;
        FIRST.store(root.0 as isize, Ordering::Relaxed);
        let mut levels = vec![first];
        areas(&levels);
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(pressed), GetModuleHandleW(None).unwrap_or_default(), 0);
        SetTimer(root, 1, 60, None);
        // The row the pointer rests on, and since when.
        let mut rests: Option<(usize, usize, Instant)> = None;
        let mut chosen = 0;
        let mut message = MSG::default();
        loop {
            let mut arriving = false;
            for l in levels.iter().filter(|l| l.began.elapsed().as_secs_f32() < motion::seconds(0.2)) {
                arriving |= l.float();
            }
            let others = frame();
            if arriving && !others {
                let _ = DwmFlush();
            }
            if arriving || others {
                if !PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    continue;
                }
            } else {
                let _ = GetMessageW(&mut message, None, 0, 0);
            }
            if message.message == WM_QUIT {
                PostQuitMessage(message.wParam.0 as i32); // the main loop has to hear it too
                break;
            }
            let on = levels.iter().position(|l| l.window == message.hwnd);
            let point = POINT { x: message.lParam.0 as i16 as i32, y: (message.lParam.0 >> 16) as i16 as i32 };
            // The row whose own menu opens now, and whether its first entry is lit.
            let mut opens: Option<(usize, usize, bool)> = None;
            match (message.message, on) {
                (AWAY, _) => break,
                (WM_TIMER, Some(0)) => {
                    if GetForegroundWindow() != front {
                        break; // somebody went to another window
                    }
                    if let Some((level, row, _)) = rests.filter(|r| r.2.elapsed().as_millis() > 170) {
                        rests = None;
                        opens = Some((level, row, false));
                    }
                }
                (WM_MOUSEMOVE, Some(l)) => {
                    let row = levels[l].hit(point);
                    if row.is_some() && row != levels[l].lit {
                        levels[l].lit = row;
                        levels[l].renew(t);
                        rests = row.map(|r| (l, r, Instant::now()));
                    }
                }
                (WM_LBUTTONUP | WM_RBUTTONUP, Some(l)) => {
                    if let Some(i) = levels[l].hit(point).filter(|&i| !levels[l].items[i].off) {
                        if !levels[l].items[i].opens() {
                            chosen = levels[l].items[i].id;
                            break;
                        }
                        opens = Some((l, i, false));
                    }
                }
                (WM_MOUSEWHEEL, _) => {
                    // The wheel goes to the window with the keys, so look where the pointer is.
                    if let Some(l) = levels.iter().rposition(|l| inside(l.area(), point.x, point.y)) {
                        let turn = (message.wParam.0 >> 16) as i16 as i32;
                        let by = -turn * levels[l].canvas.px(ROW * 2) / 120;
                        levels.truncate(l + 1);
                        levels[l].roll_by(by);
                        levels[l].renew(t);
                        areas(&levels);
                    }
                }
                (WM_KEYDOWN | WM_SYSKEYDOWN, _) => {
                    let last = levels.len() - 1;
                    let lit = levels[last].lit;
                    match VIRTUAL_KEY(message.wParam.0 as u16) {
                        VK_ESCAPE | VK_LEFT if last > 0 => {
                            levels.pop();
                            areas(&levels);
                            rests = None;
                        }
                        VK_ESCAPE | VK_MENU | VK_F10 => break,
                        VK_LEFT => {}
                        VK_DOWN => levels[last].step(1),
                        VK_UP => levels[last].step(-1),
                        key @ (VK_RIGHT | VK_RETURN) => {
                            if let Some(i) = lit.filter(|&i| !levels[last].items[i].off) {
                                if levels[last].items[i].opens() {
                                    opens = Some((last, i, true));
                                } else if key == VK_RETURN {
                                    chosen = levels[last].items[i].id;
                                    break;
                                }
                            }
                        }
                        key => levels[last].letter(key.0),
                    }
                    if let Some(l) = levels.last_mut() {
                        l.renew(t);
                    }
                }
                (WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR, _) => {}
                _ => {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                    if !IsWindow(root).as_bool() {
                        break;
                    }
                }
            }
            // Another menu beside the row, instead of the one that was there.
            if let Some((level, row, first_lit)) = opens.filter(|o| o.0 < levels.len()) {
                levels.truncate(level + 1);
                let item = &levels[level].items[row];
                let more = match &item.more {
                    _ if item.off => vec![],
                    More::None => vec![],
                    More::Ready(items) => items.clone(),
                    More::Theirs(menu, place) => fill(*menu, *place),
                };
                let beside = levels[level].row_on_screen(row);
                if let Some(mut l) = (!more.is_empty()).then(|| Level::new(more, beside, true, t)).flatten() {
                    if first_lit {
                        l.step(1);
                        l.renew(t);
                    }
                    levels.push(l);
                }
                areas(&levels);
            }
        }
        let _ = KillTimer(root, 1);
        if let Ok(hook) = hook {
            let _ = UnhookWindowsHookEx(hook);
        }
        chosen
    }
}

/// For the film: how large it is drawn, whatever the screen here is.
#[cfg(test)]
pub static DPI: AtomicU32 = AtomicU32::new(0);

/// What a menu looks like, for the tests and the pictures of the README.
#[cfg(test)]
pub fn picture(items: Vec<Item>, lit: Option<usize>, t: &Theme) -> (i32, i32, Vec<u32>) {
    register();
    let mut l = Level::new(items, RECT::default(), false, t).unwrap();
    unsafe {
        let _ = ShowWindow(l.window, SW_HIDE);
    }
    l.lit = lit;
    l.draw(t);
    let (w, h) = (l.canvas.width, l.canvas.height);
    (w, h, l.canvas.pixels().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drawn with every kind of entry, and kept when LUCIDESK_DUMP names a folder.
    #[test]
    fn draws_a_menu() {
        let words = ">View|1=Medium icons|<|>Sort by|1=Name|<|19=Refresh\tF5|-|9=Paste\tCtrl+V|12=New folder|20=Open a terminal here|*40=With a tick|-|13=Next aura|21=Display settings|22=Lock the screen|15=Setup…";
        for aura in 0..crate::theme::AURAS.len() {
            let mut items = crate::menu::read_own(words);
            items[4].off = true;
            let (w, h, pixels) = picture(items, Some(2), &crate::theme::theme(aura));
            assert!(w > 150 && h > 300 && pixels[(h / 2 * w + w / 2) as usize] >> 24 > 200 && pixels[0] >> 24 < 40);
            crate::gpu::tests::keep(&format!("menu{aura}"), w, h, &pixels);
        }
    }

    #[test]
    fn lines_only_between_things() {
        let (l, i) = (Item::line, |n| Item::new(n, "x"));
        let mut all = vec![l(), i(1), l(), l(), i(2), l()];
        tidy(&mut all);
        assert_eq!(all.iter().map(|i| i.id).collect::<Vec<_>>(), [1, 0, 2]);
        let copy = Item::new(3, "Copy\tCtrl+C");
        assert_eq!((copy.text.as_str(), copy.keys.as_str()), ("Copy", "Ctrl+C"));
    }
}
