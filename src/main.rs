#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(test, allow(clippy::chunks_exact_to_as_chunks, clippy::precedence, clippy::useless_format))]
//! Lucidesk: a desktop of light that runs on top of Windows.
//!
//! While it runs it borrows a strip of the screen the way Windows offers to any app (an
//! "app bar"); when it stops, Windows takes it back. Windows settings change only when a
//! switch in the Control panel is pressed.
mod ai;
mod assist;
mod bar;
mod browser;
mod calc;
mod canvas;
mod clip;
mod command;
mod desk;
mod files;
mod fx;
mod gpu;
mod habits;
mod hands;
mod hub;
mod lock;
mod menu;
mod motion;
mod open;
mod orb;
mod pages;
mod panel;
mod pc;
mod popup;
mod rank;
mod speaker;
mod system;
mod theme;
mod voice;
mod watch;
mod web;
mod worker;

use bar::{Life, Middle, Spot};
use calc::Answer;
use canvas::{inside, Canvas, Image};
use files::{Files, Part, Place, Way};
use fx::{Fx, Play, Sheet};
use gpu::{Gpu, Stage};
use hub::{Hit, Hub};
use panel::{Day, Kind, Panel, Touch};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::{atomic::*, mpsc::Sender},
    time::{Duration, Instant},
};
use system::{Now, Order};
use windows::{
    core::*,
    Win32::{
        Foundation::*, Globalization::*, Graphics::Dwm::*, Graphics::Gdi::*, Media::Audio::Endpoints::IAudioMeterInformation, System::Com::*, System::Diagnostics::Debug::MessageBeep,
        System::LibraryLoader::GetModuleHandleW, System::Shutdown::LockWorkStation, System::Power::*, System::SystemInformation::GetLocalTime, System::Threading::*, UI::Accessibility::*, UI::Controls::WM_MOUSELEAVE,
        UI::HiDpi::*, UI::Input::KeyboardAndMouse::*, UI::Shell::*, UI::WindowsAndMessaging::*,
    },
};
use worker::{Change, Done, Job, Why};

const WM_APPBAR: u32 = WM_APP + 1;
const WM_DONE: u32 = WM_APP + 2;
/// For the live test: where is part `wParam`, and how did the last movement run?
const WM_WHERE: u32 = WM_APP + 3;
const WM_FRAMES: u32 = WM_APP + 4;
const WM_NOW: u32 = WM_APP + 5;
const WM_TALK: u32 = WM_APP + 6;
const WM_DESKTOP: u32 = WM_APP + 7;
const WM_MENU: u32 = WM_APP + 8;
const TESTED: [Touch; 17] = [Touch::Aura, Touch::Volume, Touch::Timer(5), Touch::StopTimer, Touch::MonthOn, Touch::MoreNets, Touch::Page(1), Touch::Want(0), Touch::PickAura(1), Touch::PickAura(0), Touch::ToSetup, Touch::PickModel(1), Touch::Close, Touch::Want(3), Touch::Want(4), Touch::Transform, Touch::GiveBack];
const TIMER_CLOCK: usize = 1;
const TIMER_WINDOWS: usize = 2;
const TIMER_SECOND: usize = 3;
const TIMER_BEAT: usize = 4;
const TIMER_PEEK: usize = 5;
const TIMER_REST: usize = 6;
const HOTKEY: i32 = 1;
const HOTKEY_TALK: i32 = 2;
const CMD_QUIT: usize = 1;
const CMD_EDGE: usize = 2;
const CMD_MINIMIZE: usize = 3;
const CMD_CLOSE: usize = 4;
const CMD_OPEN: usize = 5;
const CMD_REVEAL: usize = 6;
const CMD_COPY: usize = 7;
const CMD_CUT: usize = 8;
const CMD_PASTE: usize = 9;
const CMD_RENAME: usize = 10;
const CMD_DELETE: usize = 11;
const CMD_NEW: usize = 12;
const CMD_AURA: usize = 13;
const CMD_FILES: usize = 14;
const CMD_SETUP: usize = 15;
const CMD_ASK: usize = 16;
const CMD_RESTORE: usize = 17;
const CMD_EMPTY: usize = 18;
const CMD_REFRESH: usize = 19;
const CMD_TERMINAL: usize = 20;
const CMD_SCREEN: usize = 21;
const CMD_LOCK: usize = 22;
const CMD_LIVE: usize = 23;
const CMD_SORT: usize = 40; // and the next ones, see files::ORDERS
const CMD_SIZE: usize = 50; // and the next ones, see desk::SIZES
const CMD_WINDOW: usize = 100;

struct State {
    bar: HWND,
    bar_canvas: Canvas,
    bar_still: bar::Still,
    /// Something it shows is new.
    bar_stale: bool,
    /// Seconds since the panel was drawn, for what only lives in it.
    panel_age: f32,
    bar_at: POINT,
    spots: Vec<(Spot, RECT)>,
    life: Life,
    gpu: Option<Rc<Gpu>>,
    fx: Fx,
    hub_window: HWND,
    hub_stage: Option<Stage>,
    hub: Hub,
    hub_open: bool,
    before_hub: HWND,
    panel_window: HWND,
    panel: Panel,
    panel_canvas: Canvas,
    panel_at: POINT,
    peek: HWND,
    orb: orb::Orb,
    desk_window: HWND,
    desk: desk::Desk,
    talk: pages::Talk,
    setup: pages::Setup,
    /// The settings of Windows we changed: dark apps, no taskbar.
    wrap: (bool, bool),
    guard: Option<std::process::Child>,
    ask: ai::Helpers,
    listen: Sender<voice::Listen>,
    peek_canvas: Canvas,
    peek_live: Option<isize>, // the live picture Windows draws into it
    windows: Vec<open::Window>,
    icons: HashMap<isize, Option<Image>>,
    active: isize,
    files: HashMap<isize, Files>,
    places: Vec<Place>,
    /// Pictures of windows that were asked to close, in case they do.
    doomed: HashMap<isize, (Image, RECT, Instant)>,
    now: Now,
    orders: Sender<Order>,
    meter: Option<IAudioMeterInformation>,
    beat: f32,
    timer: Option<(Instant, u64)>,
    /// Shown for a moment in the middle of the bar.
    flash: Option<(Middle, Instant)>,
    awake: bool,
    win_key: Option<HHOOK>,
    aura: usize,
    theme: theme::Theme,
    may_move: bool,
    bottom: bool,
    /// How folders are ordered: a place in files::ORDERS.
    order: usize,
    /// The lock screen wears our picture.
    lock: bool,
    half: Option<u16>, // first half of a character that arrives in two parts
    jobs: Sender<Job>,
    pictures: Sender<Job>,
    changes: Sender<Job>,
    explorer_back: u32,
    pointer: POINT, // where the mouse was last seen over the hub
    waiting: bool, // a refresh of the windows is on its way
    /// Something moves: draw a frame with every refresh of the screen.
    moving: bool,
    began: Instant,
    last_frame: Instant,
    /// Since it last started to move: frames, work in seconds, longest wait between two.
    frames: (u32, f32, f32),
}

impl State {
    /// What the microphone does when nobody talks to the assistant.
    fn at_rest(&self) -> voice::Listen {
        if self.talk.always { voice::Listen::Always } else { voice::Listen::No }
    }
}

thread_local!(static STATE: RefCell<Option<State>> = const { RefCell::new(None) });

/// Borrow the state for a moment. Windows may call us back while it handles a call of
/// ours, so nothing in `f` may move, show or activate a window.
fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

/// The same for one Files window.
fn file<T>(w: HWND, f: impl FnOnce(&mut Files, theme::Theme, &[Place]) -> T) -> Option<T> {
    with(|s| s.files.get_mut(&(w.0 as isize)).map(|x| f(x, s.theme, &s.places))).flatten()
}

/// The choices that stay, in a small file beside the program.
fn choices() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_extension("ini"))
}

fn save_choices() {
    if let (Some(path), Some(text)) = (choices(), with(|s| format!("aura={}\nbottom={}\nwinkey={}\ndesktop={}\nname={}\naloud={}\nlanguage={}\nalways={}\nmodel={}\nbefore={}\ndark={}\nhide={}\nsetup={}\nweb={}\nvoice={}\nlive={}\nlock={}\norder={}\nicons={}\ncity={}\n", s.aura, s.bottom as u8, s.win_key.is_some() as u8, s.desk.on as u8, s.talk.name, s.talk.aloud as u8, s.talk.language, s.talk.always as u8, s.talk.model.map_or(0, |m| m + 1), s.setup.before, s.wrap.0 as u8, s.wrap.1 as u8, !s.setup.first as u8, web::on() as u8, speaker::chosen(), desk::LIVE.load(Ordering::Relaxed) as u8, s.lock as u8, s.order, s.desk.size_at, web::CITY.lock().unwrap()))) {
        let _ = std::fs::write(path, text);
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--menu") => std::process::exit(menu::serve(&args[1..])),
        Some("--speaker") => return { speaker::serve(args.get(1).and_then(|n| n.parse().ok())); Ok(()) },
        Some("--guard") => return { habits::stand_guard(&args[1..]); Ok(()) },
        _ => {}
    }
    unsafe {
        let _one = CreateMutexW(None, true, w!("Lucidesk.One"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        std::thread::spawn(gpu::compiled);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        system::ALWAYS_LEAN.store(args.iter().any(|a| a == "--lean"), Ordering::Relaxed);
        if args.iter().any(|a| a == "--slow") {
            motion::SLOW.store(8, Ordering::Relaxed);
        }
        let kept = choices().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let word = |name: &str| kept.lines().find_map(|l| Some(l.strip_prefix(name)?.strip_prefix('=')?.trim().to_string()));
        let choice = |name: &str| word(name).and_then(|w| w.parse::<usize>().ok()).unwrap_or(0);
        let module = GetModuleHandleW(None)?;
        let class = |name, style, proc| {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style,
                lpfnWndProc: Some(proc),
                hInstance: module.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: name,
                ..Default::default()
            })
        };
        class(w!("LucideskBar"), Default::default(), bar_proc);
        class(w!("LucideskHub"), Default::default(), hub_proc);
        class(w!("LucideskPanel"), Default::default(), panel_proc);
        class(w!("LucideskPeek"), Default::default(), peek_proc);
        class(w!("LucideskFx"), Default::default(), plain_proc);
        class(w!("LucideskOrb"), Default::default(), orb_proc);
        class(w!("LucideskDesktop"), CS_DBLCLKS, desk::desk_proc);
        class(w!("LucideskFiles"), CS_DBLCLKS, files_proc);
        let top = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let make = |style, name, title| CreateWindowExW(style, name, title, WS_POPUP, 0, 0, 0, 0, None, None, module, None);
        let bar = make(top | WS_EX_LAYERED | WS_EX_NOACTIVATE, w!("LucideskBar"), w!("Lucidesk"))?;
        let panel_window = make(top | WS_EX_LAYERED, w!("LucideskPanel"), w!("Lucidesk Panel"))?;
        let hub_window = make(top | WS_EX_NOREDIRECTIONBITMAP, w!("LucideskHub"), w!("Lucidesk Hub"))?;
        let peek = make(top | WS_EX_NOACTIVATE, w!("LucideskPeek"), w!(""))?;
        let fx = make(top | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP, w!("LucideskFx"), w!(""))?;
        let orb = make(top | WS_EX_LAYERED | WS_EX_NOACTIVATE, w!("LucideskOrb"), w!(""))?;
        let desk_window = make(WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, w!("LucideskDesktop"), w!("Lucidesk Desktop"))?;
        for w in [desk_window, hub_window, fx] {
            // They are as large as the screen but are not a film or a game.
            let _ = SetPropW(w, w!("NonRudeHWND"), HANDLE(1 as _));
        }
        let _ = SetLayeredWindowAttributes(fx, COLORREF(0), 255, LWA_ALPHA);
        let _ = DwmSetWindowAttribute(peek, DWMWA_WINDOW_CORNER_PREFERENCE, (&DWMWCP_ROUNDSMALL as *const DWM_WINDOW_CORNER_PREFERENCE).cast(), 4);

        let aura = choice("aura") % theme::AURAS.len();
        let talk = pages::Talk {
            name: word("name").filter(|n| !n.is_empty() && n.chars().count() <= 20).unwrap_or(pages::NAMES[0].into()),
            aloud: word("aloud").as_deref() != Some("0"),
            model: choice("model").checked_sub(1).filter(|&m| m < ai::MODELS.len() && ai::has(m)).or_else(|| (0..ai::MODELS.len()).rev().find(|&m| ai::has(m))),
            hears: ai::can_hear(),
            language: choice("language") % pages::LANGUAGES.len(),
            always: choice("always") == 1 && ai::can_hear(),
            ..Default::default()
        };
        speaker::choose(choice("voice"));
        desk::LIVE.store(choice("live") == 1, Ordering::Relaxed);
        web::ON.store(choice("web") == 1, Ordering::Relaxed);
        *web::CITY.lock().unwrap() = word("city").unwrap_or_default();
        let worker = || worker::start(bar.0 as isize, WM_DONE);
        let state = State {
            bar,
            bar_canvas: Canvas::new(1, 1, 96)?,
            bar_still: Default::default(),
            bar_stale: true,
            panel_age: 0.0,
            bar_at: POINT::default(),
            spots: vec![],
            life: Life::default(),
            gpu: None,
            fx: Fx::new(fx),
            hub_window,
            hub_stage: None,
            hub: Hub::default(),
            hub_open: false,
            before_hub: HWND::default(),
            panel_window,
            panel: Panel::default(),
            panel_canvas: Canvas::new(1, 1, 96)?,
            panel_at: POINT::default(),
            peek,
            orb: orb::Orb::new(orb),
            peek_canvas: Canvas::new(1, 1, 96)?,
            peek_live: None,
            desk_window,
            desk: desk::Desk::new(choice("icons")),
            wrap: (choice("dark") == 1, choice("hide") == 1),
            guard: None,
            ask: ai::start(bar.0 as isize, WM_TALK),
            listen: voice::start(bar.0 as isize, WM_TALK),
            talk,
            setup: pages::Setup { first: choice("setup") == 0, before: choice("before"), ..Default::default() },
            windows: vec![],
            icons: HashMap::new(),
            active: 0,
            files: HashMap::new(),
            places: vec![],
            doomed: HashMap::new(),
            now: Now::default(),
            orders: system::start(bar.0 as isize, WM_NOW),
            meter: None,
            beat: 0.0,
            timer: None,
            flash: None,
            awake: false,
            win_key: None,
            aura,
            theme: theme::theme(aura),
            may_move: theme::may_move(),
            bottom: word("bottom").as_deref() != Some("0") || args.iter().any(|a| a == "--bottom"),
            lock: choice("lock") == 1,
            order: choice("order") % files::ORDERS.len(),
            half: None,
            jobs: worker(),
            pictures: worker(),
            changes: worker(),
            explorer_back: RegisterWindowMessageW(w!("TaskbarCreated")),
            pointer: POINT::default(),
            waiting: false,
            moving: false,
            began: Instant::now(),
            last_frame: Instant::now(),
            frames: (0, 0.0, 0.0),
        };
        let _ = state.jobs.send(Job::Places);
        let _ = state.jobs.send(Job::ListApps);
        STATE.with(|s| *s.borrow_mut() = Some(state));

        SHAppBarMessage(ABM_NEW, &mut app_bar(bar));
        place_bar();
        refresh_windows();
        let _ = ShowWindow(bar, SW_SHOWNOACTIVATE);
        let _ = RegisterHotKey(bar, HOTKEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_SPACE.0 as u32);
        if choice("winkey") == 1 {
            use_win_key(true);
        }
        let _ = RegisterHotKey(bar, HOTKEY_TALK, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'J' as u32);
        with(|s| s.listen.send(s.at_rest()));
        browser::look();
        assist::ready_voice();
        assist::welcome();
        if choice("lock") == 1 && !lock::dressed() {
            lock::dress();
        }
        worker::watch_desktop(bar.0 as isize, WM_DESKTOP);
        assist::wrap();
        if choice("desktop") == 1 {
            desk::show(true);
        }
        if choice("setup") == 0 || args.iter().any(|a| a == "--setup") {
            show_panel(Kind::Setup);
        }
        // Windows tells us when windows change, so nothing runs in between.
        let hooks = [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE), (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)]
            .map(|(from, to)| SetWinEventHook(from, to, None, Some(changed), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS));
        if let Some(path) = args.iter().position(|a| a == "--open").and_then(|i| args.get(i + 1)) {
            open_files(Some(path.into()));
        }

        run();
        for hook in hooks {
            let _ = UnhookWinEvent(hook);
        }
        use_win_key(false);
        STATE.with(|s| s.borrow_mut().take());
    }
    Ok(())
}

unsafe fn run() {
    let mut message = MSG::default();
    loop {
        if with(|s| s.moving) == Some(true) {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if !tick() {
                let _ = DwmFlush(); // wait until the screen has shown it
            }
        } else {
            if !GetMessageW(&mut message, None, 0, 0).as_bool() {
                return;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// Something will move: the main loop draws frames until all of it has come to rest.
fn wake() {
    with(|s| {
        s.bar_stale = true;
        if !std::mem::replace(&mut s.moving, true) {
            s.last_frame = Instant::now();
            s.frames = (0, 0.0, 0.0);
        }
    });
}

/// One frame of everything that moves. True when the graphics card already waited for the
/// screen.
fn tick() -> bool {
    let began = Instant::now();
    // However many previews arrived, draw them once.
    let stale: Vec<isize> = with(|s| s.files.iter_mut().filter_map(|(id, f)| std::mem::take(&mut f.stale).then_some(*id)).collect()).unwrap_or_default();
    for id in stale {
        draw_files(HWND(id as _));
    }
    let Some(((files, bar, panel, hub, closed), show, covered, dt, orb)) = with(|s| {
        let wait = (began - s.last_frame).as_secs_f32();
        s.frames.2 = s.frames.2.max(wait);
        s.last_frame = began;
        let dt = if s.may_move { wait.min(0.05) / motion::seconds(1.0) } else { 1000.0 };
        let dpi = s.bar_canvas.dpi;
        let middle = bar::middle_width(&middle(s)) * dpi / 96;
        let bar = s.life.step(dt, &s.windows, s.active, &s.now, middle, |n| n * dpi / 96);
        let to = voice::LEVEL.load(Ordering::Relaxed) as f32 / 1000.0;
        motion::approach(&mut s.talk.level, to, dt, 16.0, 0.002);
        let clock = s.began.elapsed().as_secs_f32();
        let was = s.orb.seen();
        let orb = (was, s.orb.step(dt, wait.min(0.05), &s.talk, clock));
        let moves = s.panel.kind.is_some() && s.panel.step(dt, &s.now);
        let lives = s.panel.kind.is_some() && s.may_move && s.panel.lives(&s.talk, &s.setup);
        // Its orb is slow and soft: a few pictures a second are enough.
        s.panel_age += wait;
        let due = lives && s.panel_age > if system::lean() { 0.09 } else { 0.045 };
        let show = std::mem::take(&mut s.panel.stale) || moves || due;
        if show {
            s.panel_age = 0.0;
        }
        let panel = moves || lives;
        let hub = s.hub_open && s.hub.step(dt);
        let closed = s.hub_open && !hub;
        let mut files = Vec::new();
        for (id, f) in &mut s.files {
            let on = f.step(dt, s.theme, &s.places);
            if std::mem::replace(&mut f.lively, on) || on {
                files.push(*id);
            }
        }
        ((files, bar, panel, hub, closed), show, s.hub_open && s.hub.open > 0.1, dt, orb)
    }) else {
        return false;
    };
    // The bar costs as much as all the rest, so it is drawn only when it moves.
    if !covered && (with(|s| std::mem::take(&mut s.bar_stale)) == Some(true) || bar) {
        draw_bar();
    }
    if show {
        draw_panel();
    }
    if orb.1 {
        with(|s| {
            let top = if s.bottom { 0 } else { s.bar_at.y + s.bar_canvas.height };
            s.orb.draw(s.bar_canvas.dpi, s.hub.size.0 as i32, top, &s.theme, &s.talk, s.began.elapsed().as_secs_f32());
        });
    } else if orb.0 {
        with(|s| s.orb.window).into_iter().for_each(|w| orb::show(w, false));
    }
    for &id in &files {
        show_files(HWND(id as _));
    }
    let mut waited = false;
    let desk = !covered && desk::step(dt);
    if desk {
        waited = with(|s| !s.hub_open && !s.fx.busy()) == Some(true);
        // Slow the sky down only when nobody could see it in something else that moves.
        if !desk::draw(waited, !bar && !show && !orb.1 && files.is_empty()) {
            lost_card();
            waited = false;
        }
    }
    if hub {
        waited = draw_hub(true);
    } else if closed {
        end_hub();
    }
    if with(|s| s.fx.busy()) == Some(true) {
        let landed = with(|s| s.fx.frame(gpu::aura(s.theme.aura), !waited)).flatten();
        waited = true;
        if let Some(landed) = landed {
            for w in landed {
                arrive(w);
            }
            if with(|s| s.fx.sweep()) == Some(true) {
                end_fx();
            }
        } else {
            lost_card();
        }
    }
    with(|s| {
        s.moving = bar || panel || orb.1 || hub || desk || !files.is_empty() || s.fx.busy();
        s.frames.0 += 1;
        s.frames.1 += if waited { 0.0 } else { began.elapsed().as_secs_f32() };
    });
    waited
}

/// The graphics card, made when it is first needed.
fn card() -> Option<Rc<Gpu>> {
    with(|s| {
        if s.gpu.is_none() {
            s.gpu = Gpu::new().inspect_err(|_e| {
                #[cfg(debug_assertions)]
                eprintln!("no graphics card: {_e:?}");
            }).ok();
        }
        s.gpu.clone()
    })
    .flatten()
}

/// The driver was updated or the card was taken away: show everything and start over.
fn lost_card() {
    land();
    end_hub();
    with(|s| {
        s.hub_stage = None;
        s.hub.lost_card();
        s.gpu = None;
    });
    desk::lost_card();
}

/// Play an effect over `full`. `hide` runs once its first picture covers the window.
fn play(sheet: Option<Sheet>, full: RECT, what: Play, hide: impl FnOnce()) {
    let then = if let Play::Assemble { then, .. } = what { Some(then) } else { None };
    let covers = matches!(what, Play::Collapse { .. });
    let started = with(|s| s.may_move) == Some(true) && card().is_some_and(|gpu| !gpu.soft && with(|s| s.fx.start(&gpu, sheet, full, what, gpu::aura(s.theme.aura))) == Some(true));
    if started {
        unsafe {
            if let Some(fx) = with(|s| s.fx.window) {
                let _ = SetWindowPos(fx, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            if covers {
                let _ = DwmFlush();
                let _ = DwmFlush();
            }
        }
        wake();
    }
    hide();
    if let Some(w) = then.filter(|_| !started) {
        arrive(w);
    }
}

fn end_fx() {
    if let Some((fx, bar)) = with(|s| (s.fx.window, s.bar)) {
        unsafe {
            let _ = ShowWindow(fx, SW_HIDE);
            SetTimer(bar, TIMER_REST, 8000, None);
        }
    }
}

/// End all effects: the real windows take the place of their pictures.
fn land() {
    for w in with(|s| s.fx.stop()).unwrap_or_default() {
        arrive(w);
    }
    end_fx();
}

fn arrive(w: HWND) {
    if with(|s| s.panel_window == w) == Some(true) {
        with(|s| s.panel_canvas.float(s.panel_window, s.panel_at.x, s.panel_at.y, 1.0));
        return;
    }
    unsafe {
        let _ = ShowWindow(w, if IsIconic(w).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(w);
        let _ = UpdateWindow(w);
        let _ = DwmFlush();
    }
    refresh_soon();
}

fn app_bar(bar: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: bar, uCallbackMessage: WM_APPBAR, ..Default::default() }
}

/// Ask Windows for a strip along the edge, then sit exactly there.
fn place_bar() {
    let Some((bar, bottom)) = with(|s| (s.bar, s.bottom)) else { return };
    unsafe {
        let dpi = GetDpiForWindow(bar).max(96) as i32;
        let height = bar::HEIGHT * dpi / 96;
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let mut data = app_bar(bar);
        data.uEdge = if bottom { ABE_BOTTOM } else { ABE_TOP };
        data.rc = if bottom { RECT { left: 0, top: h - height, right: w, bottom: h } } else { RECT { left: 0, top: 0, right: w, bottom: height } };
        SHAppBarMessage(ABM_QUERYPOS, &mut data);
        if bottom {
            data.rc.top = data.rc.bottom - height;
        } else {
            data.rc.bottom = data.rc.top + height;
        }
        SHAppBarMessage(ABM_SETPOS, &mut data);
        let r = data.rc;
        with(|s| {
            if s.bar_canvas.dpi != dpi {
                s.icons.clear();
                s.hub.icons.clear();
            }
            if (s.bar_canvas.width, s.bar_canvas.height, s.bar_canvas.dpi) != (r.right - r.left, height, dpi) {
                if let Ok(canvas) = Canvas::new(r.right - r.left, height, dpi) {
                    s.bar_canvas = canvas;
                }
            }
            s.bar_at = POINT { x: r.left, y: r.top };
            // Windows also asks for a new place when the Hub covers the screen: only a
            // different size may take its picture away.
            let size = (w as f32, h as f32);
            if s.hub.size != size {
                s.hub_stage = None;
            }
            (s.hub.size, s.hub.scale) = (size, dpi as f32 / 96.0);
        });
        desk::fit();
        let _ = SetWindowPos(bar, HWND_TOPMOST, r.left, r.top, r.right - r.left, height, SWP_NOACTIVATE);
    }
    draw_bar();
}

/// What the middle of the bar shows right now.
fn middle(s: &State) -> Middle {
    if let Some((what, _)) = s.flash.as_ref().filter(|f| f.1 > Instant::now()) {
        return match what {
            Middle::Volume(_) => Middle::Volume(s.now.volume.unwrap_or(0.0)),
            other => other.clone(),
        };
    }
    if let Some((left, part)) = timer_left(s) {
        return Middle::Timer(left, part);
    }
    match &s.now.media {
        Some(m) if m.playing => Middle::Music(if m.artist.is_empty() { m.title.clone() } else { format!("{}  ·  {}", m.title, m.artist) }),
        _ => Middle::Clock,
    }
}

fn timer_left(s: &State) -> Option<(u64, f32)> {
    let (end, all) = s.timer?;
    let left = end.saturating_duration_since(Instant::now()).as_secs_f32();
    Some((left.ceil() as u64, left / all.max(1) as f32))
}

fn time_text(style: PCWSTR) -> String {
    let mut text = [0u16; 64];
    let n = unsafe { if style.is_null() { GetTimeFormatEx(None, TIME_NOSECONDS, None, None, Some(&mut text)) } else { GetDateFormatEx(None, Default::default(), None, style, Some(&mut text), None) } };
    String::from_utf16_lossy(&text[..(n.max(1) - 1) as usize])
}

fn draw_bar() {
    show_bar(false);
}

/// `beat`: nothing but the music has moved since it was last drawn.
fn show_bar(beat: bool) {
    let (time, date) = (time_text(PCWSTR::null()), time_text(w!("ddd d MMM")));
    with(|s| {
        let middle = middle(s);
        let open = match s.panel.kind {
            Some(Kind::Control) => Some(Spot::Rings),
            Some(Kind::Time) => Some(Spot::Time),
            Some(Kind::Talk) => Some(Spot::Voice),
            Some(Kind::Setup) => Some(Spot::Core),
            None => None,
        };
        let view = bar::View {
            theme: s.theme,
            windows: &s.windows,
            icons: &s.icons,
            active: s.active,
            open,
            time: &time,
            date: &date,
            now: &s.now,
            life: &s.life,
            middle: &middle,
            clock: s.began.elapsed().as_secs_f32() / motion::seconds(1.0),
            beat: s.beat,
            ear: s.talk.always || s.talk.mood == pages::Mood::Listening,
        };
        if let Some(part) = if beat { bar::beat(&mut s.bar_canvas, &view, &s.spots, &s.bar_still) } else { None } {
            return s.bar_canvas.float_part(s.bar, part);
        }
        s.spots = bar::draw(&mut s.bar_canvas, &view, &mut s.bar_still);
        s.bar_canvas.float(s.bar, s.bar_at.x, s.bar_at.y, 1.0);
    });
}

/// Where a button of the bar is on the screen.
fn on_screen(spot: impl Fn(&State, Spot) -> bool) -> RECT {
    with(|s| {
        let r = s.spots.iter().find(|p| spot(s, p.0)).or(s.spots.iter().find(|p| p.0 == Spot::Files)).map_or(RECT::default(), |p| p.1);
        RECT { left: r.left + s.bar_at.x, top: r.top + s.bar_at.y, right: r.right + s.bar_at.x, bottom: r.bottom + s.bar_at.y }
    })
    .unwrap_or_default()
}

fn flash(what: Middle, seconds: u64) {
    with(|s| s.flash = Some((what, Instant::now() + Duration::from_millis(seconds * 1000 - 100))));
    every_second();
    wake();
}

/// A tick each second, only while something counts.
fn every_second() {
    with(|s| {
        let needed = s.timer.is_some() || s.flash.is_some() || s.panel.kind == Some(Kind::Time);
        unsafe {
            if needed {
                SetTimer(s.bar, TIMER_SECOND, 1000, None);
            } else {
                let _ = KillTimer(s.bar, TIMER_SECOND);
            }
        }
    });
}

fn second_passed() {
    let done = with(|s| {
        s.flash.take_if(|f| f.1 <= Instant::now());
        s.timer.take_if(|t| t.0 <= Instant::now()).is_some()
    });
    if done == Some(true) {
        unsafe {
            let _ = MessageBeep(MB_ICONASTERISK);
        }
        flash(Middle::Note("Time is up".into()), 8);
        assist::remark("Time is up.");
        let at = on_screen(|_, p| p == Spot::Time);
        let far = with(|s| s.hub.size.0 * 0.8).unwrap_or(1000.0);
        play(None, at, Play::Pulse(far), || ());
    }
    with(|s| s.panel.stale = true);
    every_second();
    wake();
}

fn start_timer(seconds: u64) {
    with(|s| s.timer = Some((Instant::now() + Duration::from_secs(seconds), seconds)));
    every_second();
    wake();
}

/// The computer has something new to say.
fn news() {
    let Some(new) = system::NOW.lock().unwrap().clone() else { return };
    let seen = with(|s| {
        s.panel.remember_load(&new);
        s.panel.stale = true;
        // What the closed panel would show is no reason to draw.
        let (old, bar) = (&s.now, |n: &Now| (n.battery.map(|b| (b.percent, b.charging)), n.volume, n.muted, n.media.clone(), bar::steps(n.cpu)));
        let seen = s.panel.kind.is_some() || bar(old) != bar(&new);
        let playing = new.media.as_ref().is_some_and(|m| m.playing) && !system::lean();
        s.now = new;
        // The bar dances only while there is music.
        unsafe {
            if playing && s.meter.is_none() {
                s.meter = system::meter().ok();
                SetTimer(s.bar, TIMER_BEAT, 40, None);
            } else if !playing && s.meter.take().is_some() {
                let _ = KillTimer(s.bar, TIMER_BEAT);
                s.beat = 0.0;
            }
        }
        seen
    });
    assist::mind_battery();
    if seen == Some(true) {
        wake();
    }
}

fn feel_the_beat() {
    let alone = with(|s| {
        let loud = s.meter.as_ref().and_then(|m| unsafe { m.GetPeakValue() }.ok()).unwrap_or(0.0).sqrt();
        s.beat = if loud > s.beat { loud } else { s.beat * 0.86 + loud * 0.14 };
        !s.moving
    });
    if alone == Some(true) {
        show_bar(true);
    }
}

fn order(o: Order) {
    with(|s| {
        s.panel.stale = true;
        // Show it at once; the computer corrects it a moment later if it did not work.
        match &o {
            Order::Volume(v) => (s.now.volume, s.now.muted) = (Some(*v), *v <= 0.0),
            Order::Mute(on) => s.now.muted = *on,
            Order::Light(v) => s.now.light = Some(*v),
            Order::Wifi(on) => s.now.wifi = Some(*on),
            Order::Bluetooth(on) => s.now.bluetooth = Some(*on),
            Order::Play => {
                if let Some(m) = &mut s.now.media {
                    m.playing = !m.playing;
                }
            }
            _ => {}
        }
        let _ = s.orders.send(o);
    });
    wake();
}

// ---------------------------------------------------------------- the panels

fn draw_panel() {
    let time = time_text(PCWSTR::null());
    let t = unsafe { GetLocalTime() };
    with(|s| {
        let art = system::ART.lock().unwrap();
        let show = panel::Show {
            now: &s.now,
            art: art.as_ref(),
            theme: s.theme,
            awake: s.awake,
            win_key: s.win_key.is_some(),
            aura: theme::AURAS[s.aura].0,
            time: &time,
            seconds: t.wSecond as f32,
            today: Day { year: t.wYear as i32, month: t.wMonth as i32, day: t.wDay as i32 },
            timer: timer_left(s),
            talk: &s.talk,
            setup: &s.setup,
            aura_at: s.aura,
            clock: s.began.elapsed().as_secs_f32() / motion::seconds(1.0),
        };
        s.panel.draw(&mut s.panel_canvas, &show);
        let (c, w) = (&mut s.panel_canvas, s.panel_window);
        let coming = s.fx.brings(w);
        if coming {
            s.fx.update(w, || Sheet { pixels: c.pixels().to_vec(), width: c.width, height: c.height });
        }
        // It already takes the keyboard while its picture assembles, only unseen.
        c.float(w, s.panel_at.x, s.panel_at.y, if coming { 0.0 } else { 1.0 });
    });
}

fn panel_sheet() -> Option<(Sheet, RECT)> {
    with(|s| {
        let (c, at) = (&mut s.panel_canvas, s.panel_at);
        (Sheet { pixels: c.pixels().to_vec(), width: c.width, height: c.height }, RECT { left: at.x, top: at.y, right: at.x + c.width, bottom: at.y + c.height })
    })
}

fn spot_of(kind: Kind) -> Spot {
    match kind {
        Kind::Time => Spot::Time,
        Kind::Control => Spot::Rings,
        Kind::Talk => Spot::Voice,
        Kind::Setup => Spot::Core,
    }
}

fn show_panel(kind: Kind) {
    hide_panel();
    if kind == Kind::Setup {
        assist::prepare();
    }
    let at = on_screen(|_, p| p == spot_of(kind));
    let Some(w) = with(|s| {
        s.panel.open(kind);
        let (dpi, now) = (s.bar_canvas.dpi, s.now.clone());
        s.panel.step(1000.0, &now);
        let (width, height) = (s.panel.width() * dpi / 96, s.panel.height() * dpi / 96);
        if let Ok(c) = Canvas::new(width, height, dpi) {
            s.panel_canvas = c;
        }
        let (gap, wide) = (4 * dpi / 96, s.hub.size.0 as i32);
        let x = ((at.left + at.right - width) / 2).clamp(gap, (wide - width - gap).max(gap));
        s.panel_at = POINT { x, y: if s.bottom { at.top - gap - height } else { at.bottom + gap } };
        if kind == Kind::Setup {
            s.panel_at = POINT { x: (wide - width) / 2, y: (s.hub.size.1 as i32 - height) / 2 };
        }
        let _ = s.orders.send(Order::Watch(true));
        s.panel_window
    }) else {
        return;
    };
    draw_panel();
    let Some((sheet, full)) = panel_sheet() else { return };
    play(Some(sheet), full, Play::Assemble { small: at, then: w }, || unsafe {
        draw_panel();
        let _ = SetWindowPos(w, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(w);
    });
    every_second();
    wake();
}

fn hide_panel() {
    let Some(kind) = with(|s| s.panel.kind).flatten() else { return };
    land();
    let sheet = panel_sheet();
    let Some(w) = with(|s| {
        s.panel.kind = None;
        let _ = s.orders.send(Order::Watch(false));
        s.panel_window
    }) else {
        return;
    };
    let hide = || unsafe {
        let _ = ShowWindow(w, SW_HIDE);
    };
    match sheet {
        Some((sheet, full)) => play(Some(sheet), full, Play::Collapse { small: on_screen(|_, p| p == spot_of(kind)) }, hide),
        None => hide(),
    }
    wake();
}

fn toggle_panel(kind: Kind) {
    if with(|s| s.panel.kind).flatten() == Some(kind) {
        hide_panel();
    } else {
        show_panel(kind);
    }
}

fn slide(what: Touch, x: i32) {
    if let Some(v) = with(|s| s.panel.along(what, x)).flatten() {
        order(if what == Touch::Volume { Order::Volume(v) } else { Order::Light(v) });
    }
}

fn touch(what: Touch) {
    let Some(now) = with(|s| s.now.clone()) else { return };
    match what {
        Touch::Wifi if now.wifi.is_some() => order(Order::Wifi(now.wifi != Some(true))),
        Touch::Bluetooth if now.bluetooth.is_some() => order(Order::Bluetooth(now.bluetooth != Some(true))),
        Touch::Airplane if now.wifi.is_some() || now.bluetooth.is_some() => {
            let on = !now.airplane();
            with(|s| {
                if on {
                    s.now.wifi = s.now.wifi.map(|_| false);
                    s.now.bluetooth = s.now.bluetooth.map(|_| false);
                }
            });
            order(Order::Airplane(on));
        }
        Touch::Wifi | Touch::Bluetooth | Touch::Airplane | Touch::Volume | Touch::Light => {}
        Touch::Mute => order(Order::Mute(!now.muted)),
        Touch::Previous => order(Order::Previous),
        Touch::Play => order(Order::Play),
        Touch::Next => order(Order::Next),
        Touch::MoreNets => drop(with(|s| s.panel.nets = !s.panel.nets)),
        Touch::Net(i) => {
            if let Some(n) = now.nets.and_then(|n| n.ok()?.get(i).cloned()).filter(|n| !n.connected) {
                if n.known {
                    order(Order::Connect(n.name));
                } else {
                    // Passwords are for Windows itself to ask.
                    with(|s| s.jobs.send(Job::Open("ms-availablenetworks:".into())));
                }
            }
        }
        Touch::Awake => drop(with(|s| {
            s.awake = !s.awake;
            unsafe {
                SetThreadExecutionState(if s.awake { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS });
            }
        })),
        Touch::WinKey => {
            use_win_key(with(|s| s.win_key.is_none()) == Some(true));
            save_choices();
        }
        Touch::Aura => set_aura(with(|s| s.aura + 1).unwrap_or(0)),
        Touch::MonthBack => drop(with(|s| s.panel.month -= 1)),
        Touch::MonthOn => drop(with(|s| s.panel.month += 1)),
        Touch::Timer(minutes) => start_timer(minutes as u64 * 60),
        Touch::StopTimer => drop(with(|s| s.timer = None)),
        other => assist::pressed(other),
    }
    draw_panel();
    wake();
}

fn set_aura(to: usize) {
    let files: Vec<isize> = with(|s| {
        s.aura = to % theme::AURAS.len();
        s.theme = theme::theme(s.aura);
        s.files.keys().copied().collect()
    })
    .unwrap_or_default();
    for id in files {
        draw_files(HWND(id as _));
    }
    desk::new_colours();
    if with(|s| s.lock) == Some(true) {
        lock::dress();
    }
    save_choices();
}

/// The Windows key pressed alone opens the Hub instead of Start.
fn use_win_key(on: bool) {
    with(|s| unsafe {
        if let Some(hook) = s.win_key.take() {
            let _ = UnhookWindowsHookEx(hook);
        }
        if on {
            s.win_key = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_pressed), GetModuleHandleW(None).unwrap_or_default(), 0).ok();
        }
    });
}

/// Looks at one thing only: was the Windows key let go without another key in between?
unsafe extern "system" fn key_pressed(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    static ALONE: AtomicBool = AtomicBool::new(false);
    let key = &*(lp.0 as *const KBDLLHOOKSTRUCT);
    if code >= 0 && !key.flags.contains(LLKHF_INJECTED) {
        let win = key.vkCode == VK_LWIN.0 as u32 || key.vkCode == VK_RWIN.0 as u32;
        let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if down {
            ALONE.store(win, Ordering::Relaxed);
        } else if win && ALONE.swap(false, Ordering::Relaxed) {
            // A key that does nothing in between keeps Start closed.
            let press = |k: u16, up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(k), dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } } };
            SendInput(&[press(0xe8, false), press(0xe8, true), press(key.vkCode as u16, true)], size_of::<INPUT>() as i32);
            if let Some(bar) = with(|s| s.bar) {
                let _ = PostMessageW(bar, WM_HOTKEY, WPARAM(HOTKEY as usize), LPARAM(0));
            }
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

// ---------------------------------------------------------------- the hub

fn draw_hub(wait: bool) -> bool {
    let shown = with(|s| {
        let stage = s.hub_stage.as_ref()?;
        let missing = s.hub.draw(stage, &s.theme);
        let size = (hub::ICON as f32 * s.hub.scale) as i32;
        for id in missing {
            s.hub.icons.insert(id.clone(), None); // ask once
            let _ = s.pictures.send(Job::AppIcon(id, size));
        }
        Some(stage.end(wait).is_ok())
    });
    if shown.flatten() != Some(true) {
        lost_card();
        return false;
    }
    wait
}

/// The screen as it is now.
fn photo(w: i32, h: i32) -> Option<Canvas> {
    let mut c = Canvas::new(w, h, 96).ok()?;
    unsafe {
        let screen = GetDC(None);
        let done = BitBlt(c.dc(), 0, 0, w, h, screen, 0, 0, SRCCOPY);
        ReleaseDC(None, screen);
        done.ok()?;
    }
    c.pixels().iter_mut().for_each(|p| *p |= 0xff000000);
    Some(c)
}

fn show_hub() {
    hide_panel();
    land();
    hide_peek();
    let Some(gpu) = card() else { return flash(Middle::Note("No graphics card for the Hub".into()), 4) };
    let core = on_screen(|_, p| p == Spot::Core);
    let Some(window) = with(|s| {
        let (w, h) = (s.hub.size.0 as i32, s.hub.size.1 as i32);
        unsafe {
            let _ = SetWindowPos(s.hub_window, HWND_TOPMOST, 0, 0, w, h, SWP_NOACTIVATE);
            s.before_hub = GetForegroundWindow();
            let _ = GetCursorPos(&mut s.pointer);
        }
        if s.hub_stage.is_none() {
            s.hub_stage = Stage::new(&gpu, s.hub_window, w, h).ok();
        }
        let desk = photo(w, h).and_then(|mut c| gpu.texture(w, h, c.pixels(), true).ok());
        s.hub.core = ((core.left + core.right) as f32 / 2.0, (core.top + core.bottom) as f32 / 2.0);
        s.hub.helper = s.talk.name.clone();
        s.hub.start(desk, &s.windows);
        s.hub_open = true;
        for w in &s.windows {
            let _ = s.pictures.send(Job::Capture(w.id, 760, Why::Hub));
        }
        let _ = s.jobs.send(Job::ListApps); // new apps show up the next moment
        s.hub_window
    }) else {
        return;
    };
    draw_hub(false); // still exactly the desktop, so nothing jumps
    if with(|s| s.hub_open) != Some(true) {
        return;
    }
    unsafe {
        let _ = SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(window);
    }
    wake();
}

/// The desktop comes back to the front.
fn hide_hub(give_back: bool) {
    let Some((true, before)) = with(|s| (s.hub_open && std::mem::replace(&mut s.hub.opening, false), s.before_hub)) else { return };
    unsafe {
        if give_back && IsWindow(before).as_bool() {
            let _ = SetForegroundWindow(before);
        }
    }
    wake();
}

fn end_hub() {
    let Some((true, window)) = with(|s| (std::mem::replace(&mut s.hub_open, false), s.hub_window)) else { return };
    unsafe {
        let _ = ShowWindow(window, SW_HIDE);
    }
    with(|s| {
        s.hub.rest();
        s.hub_stage = None;
        unsafe {
            SetTimer(s.bar, TIMER_REST, 8000, None);
        }
    });
    refresh_soon();
}

fn toggle_hub() {
    if with(|s| s.hub_open && s.hub.opening) == Some(true) {
        hide_hub(true);
    } else if with(|s| s.hub_open) == Some(false) {
        show_hub();
    }
}

fn pick(what: Hit) {
    match what {
        Hit::App(i) => {
            let sent = with(|s| {
                s.hub.at = i;
                s.hub.chosen().is_some_and(|a| s.jobs.send(Job::Launch(a.id.clone())).is_ok())
            });
            if sent == Some(true) {
                hide_hub(false);
            }
        }
        Hit::Card(i) => {
            if let Some(id) = with(|s| s.hub.card(i)).flatten() {
                hide_hub(false);
                bring(id);
            }
        }
        Hit::CloseCard(i) => {
            if let Some(id) = with(|s| s.hub.card(i)).flatten() {
                unsafe {
                    let _ = PostMessageW(HWND(id as _), WM_CLOSE, WPARAM(0), LPARAM(0)); // the app may ask to save first
                }
            }
        }
        Hit::Answer => match with(|s| (s.hub.answer.clone(), s.bar)) {
            Some((Some(Answer::Timer(seconds)), _)) => {
                start_timer(seconds);
                hide_hub(true);
            }
            Some((Some(Answer::Sum(n)), bar)) => {
                let done = clip::set_text(bar, &n).is_ok();
                hide_hub(true);
                flash(Middle::Note(if done { format!("{n} copied") } else { "The clipboard is busy".into() }), 3);
            }
            _ => {}
        },
    }
}

// ---------------------------------------------------------------- a look at a window

fn show_peek() {
    let Some((peek, id, at)) = with(|s| {
        let Some(Spot::Window(i)) = s.life.glow.on else { return None };
        let r = s.spots.iter().find(|p| p.0 == Spot::Window(i))?.1;
        Some((s.peek, s.windows.get(i)?.id, ((r.left + r.right) / 2 + s.bar_at.x, if s.bottom { s.bar_at.y } else { s.bar_at.y + r.bottom })))
    })
    .flatten() else {
        return hide_peek();
    };
    hide_peek();
    unsafe {
        let live = DwmRegisterThumbnail(peek, HWND(id as _)).ok();
        let size = live.and_then(|l| DwmQueryThumbnailSourceSize(l).ok()).unwrap_or(SIZE { cx: 16, cy: 10 });
        let away = IsIconic(HWND(id as _)).as_bool();
        let Some((x, y, w, h)) = with(|s| {
            let dpi = s.bar_canvas.dpi;
            let px = |n: i32| n * dpi / 96;
            let scale = (px(340) as f32 / size.cx.max(1) as f32).min(px(220) as f32 / size.cy.max(1) as f32);
            let (tw, th) = if away { (px(220), 0) } else { (((size.cx as f32 * scale) as i32).max(px(160)), (size.cy as f32 * scale) as i32) };
            let (pad, name) = (px(6), px(30));
            let (w, h) = (tw + 2 * pad, th + pad + name);
            let mut c = Canvas::new(w, h, dpi).ok()?;
            let t = s.theme;
            c.clear(Some(t.back));
            c.shade(RECT { left: 0, top: 0, right: w, bottom: px(2) }, |x, _| (t.heat(x / w as f32), 1.0));
            let title = s.windows.iter().find(|w| w.id == id).map_or(String::new(), |w| if away { format!("{}  ·  put away", w.title) } else { w.title.clone() });
            c.text(&title, RECT { left: px(12), top: h - name, right: w - px(12), bottom: h }, canvas::Font::Small, t.text, DT_LEFT);
            s.peek_canvas = c;
            s.peek_live = live;
            if let Some(live) = live.filter(|_| !away) {
                let to = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY, rcDestination: RECT { left: pad, top: pad, right: pad + tw, bottom: pad + th }, opacity: 255, fVisible: TRUE, ..Default::default() };
                let _ = DwmUpdateThumbnailProperties(live, &to);
            }
            let x = (at.0 - w / 2).clamp(px(4), (s.hub.size.0 as i32 - w - px(4)).max(px(4)));
            Some((x, if s.bottom { at.1 - h - px(6) } else { at.1 + px(12) }, w, h))
        })
        .flatten() else {
            return;
        };
        let _ = SetWindowPos(peek, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(peek, None, false);
    }
}

fn hide_peek() {
    if let Some((peek, live)) = with(|s| (s.peek, s.peek_live.take())) {
        unsafe {
            let _ = ShowWindow(peek, SW_HIDE);
            if let Some(live) = live {
                let _ = DwmUnregisterThumbnail(live);
            }
        }
    }
}

// ---------------------------------------------------------------- windows

unsafe extern "system" fn changed(_: HWINEVENTHOOK, event: u32, window: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 || window.is_invalid() {
        return;
    }
    with(|s| {
        // Buttons, menus and tooltips inside apps change all the time and are not ours to show.
        let known = s.windows.iter().any(|w| w.id == window.0 as isize);
        let matters = match event {
            EVENT_SYSTEM_FOREGROUND => true,
            EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED => !known && GetAncestor(window, GA_ROOT) == window,
            EVENT_OBJECT_NAMECHANGE => known || (GetAncestor(window, GA_ROOT) == window && open::listed(window).is_some()),
            _ => known,
        };
        // Many changes come together: wait a moment and handle them once.
        if matters && !std::mem::replace(&mut s.waiting, true) {
            SetTimer(s.bar, TIMER_WINDOWS, 80, None);
        }
    });
}

fn refresh_soon() {
    with(|s| {
        if !std::mem::replace(&mut s.waiting, true) {
            unsafe {
                SetTimer(s.bar, TIMER_WINDOWS, 80, None);
            }
        }
    });
}

fn frame_of(w: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut r as *mut RECT).cast(), size_of::<RECT>() as u32);
    }
    r
}

/// Films, games and full-screen pages get the whole screen. Windows says so too, but not
/// always while its own taskbar is hidden, so this looks for itself.
fn make_room() {
    let Some((bar, ours)) = with(|s| (s.bar, s.hub_open)) else { return };
    unsafe {
        let hide = !ours && open::fills_screen(GetForegroundWindow(), bar);
        if hide == IsWindowVisible(bar).as_bool() {
            let _ = ShowWindow(bar, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE });
            if hide {
                hide_peek();
            } else {
                let _ = SetWindowPos(bar, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                with(|s| s.bar_stale = true);
                wake();
            }
        }
    }
}

/// A window can also grow while it stays in front, when a film in a page goes full screen.
/// Only the program in front is watched for that.
fn watch_front() {
    thread_local!(static WATCHED: RefCell<(u32, HWINEVENTHOOK)> = Default::default());
    unsafe {
        let mut process = 0;
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process));
        WATCHED.with(|w| {
            let mut w = w.borrow_mut();
            if w.0 != thread {
                if !w.1.is_invalid() {
                    let _ = UnhookWinEvent(w.1);
                }
                *w = (thread, if thread == 0 { HWINEVENTHOOK::default() } else { SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(moved), process, thread, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) });
            }
        });
    }
}

unsafe extern "system" fn moved(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && child == 0 && window == GetForegroundWindow() {
        make_room();
    }
}

fn refresh_windows() {
    watch_front();
    make_room();
    desk::front_changed(unsafe { GetForegroundWindow() });
    if with(|s| s.wrap.1) == Some(true) {
        habits::hide_taskbars(true); // Windows shows them again now and then
    }
    let Some((changed, new, gone)) = with(|s| {
        let windows = open::update(&s.windows);
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        let ours = [s.bar, s.panel_window, s.hub_window].iter().any(|w| w.0 as isize == front);
        let front = if ours { s.active } else { front };
        if windows == s.windows && front == s.active {
            return (false, vec![], vec![]);
        }
        s.icons.retain(|id, _| windows.iter().any(|w| w.id == *id));
        let size = s.bar_canvas.px(44); // twice as large: the Hub shows them too
        for w in windows.iter().filter(|w| !w.files) {
            if let std::collections::hash_map::Entry::Vacant(e) = s.icons.entry(w.id) {
                e.insert(None);
                let _ = s.pictures.send(Job::WindowIcon(w.id, size));
            }
        }
        // The first look at the desktop finds many windows that are not new.
        let started = s.began.elapsed().as_secs() >= 2;
        let new: Vec<isize> = windows.iter().filter(|w| started && !w.files && !s.windows.iter().any(|o| o.id == w.id)).map(|w| w.id).collect();
        s.doomed.retain(|_, d| d.2.elapsed().as_secs() < 3);
        let gone: Vec<_> = s.doomed.keys().copied().filter(|id| !windows.iter().any(|w| w.id == *id)).collect();
        let gone: Vec<_> = gone.into_iter().filter_map(|id| s.doomed.remove(&id)).collect();
        if s.hub_open {
            s.hub.windows_changed(&windows);
        }
        s.windows = windows;
        s.active = front;
        (true, new, gone)
    }) else {
        return;
    };
    let (quiet, scale) = with(|s| (s.hub_open, s.hub.scale)).unwrap_or((true, 1.0));
    for id in new.into_iter().filter(|_| !quiet) {
        play(None, frame_of(HWND(id as _)), Play::Pulse(110.0 * scale), || ());
    }
    for (image, frame, _) in gone.into_iter().filter(|_| !quiet) {
        play(Some(Sheet { pixels: image.pixels, width: image.width, height: image.height }), frame, Play::Dust, || ());
    }
    if changed {
        wake();
    }
}

/// A picture of a window is ready for what it was made for.
fn captured(id: isize, image: Option<Image>, frame: RECT, why: Why) {
    let w = HWND(id as _);
    match why {
        Why::Hub => drop(with(|s| {
            if let Some(gpu) = s.gpu.clone().filter(|_| s.hub_open) {
                let icon = s.icons.get(&id).and_then(|i| i.as_ref());
                s.hub.picture(&gpu, id, image, icon, s.files.contains_key(&id), &s.theme);
            }
        })),
        Why::Minimize => {
            let away = || unsafe {
                let _ = ShowWindowAsync(w, SW_MINIMIZE);
            };
            match image {
                Some(i) => play(Some(Sheet { pixels: i.pixels, width: i.width, height: i.height }), frame, Play::Collapse { small: button_of(id) }, away),
                None => away(),
            }
        }
        Why::Close => {
            if let Some(i) = image {
                with(|s| s.doomed.insert(id, (i, frame, Instant::now())));
            }
            unsafe {
                let _ = PostMessageW(w, WM_CLOSE, WPARAM(0), LPARAM(0)); // the app may ask to save first
            }
        }
    }
}

fn take_results() {
    let done = std::mem::take(&mut *worker::DONE.lock().unwrap());
    let mut touched = Vec::new();
    for d in done {
        match d {
            Done::Apps(apps) => drop(with(|s| {
                if s.hub.apps.as_ref() != Some(&apps) {
                    s.hub.apps = Some(apps);
                    s.hub.search();
                }
            })),
            Done::AppIcon(id, icon) => drop(with(|s| s.hub.icons.insert(id, icon))),
            Done::WindowIcon(id, icon) => drop(with(|s| s.icons.insert(id, icon))),
            Done::Failed(id) => {
                let name = with(|s| s.hub.apps.iter().flatten().find(|a| a.id == id).map(|a| a.name.clone())).flatten().unwrap_or(id);
                flash(Middle::Note(format!("Windows could not open {name}")), 5);
            }
            Done::Places(places) => drop(with(|s| {
                s.places = places;
                touched.extend(s.files.keys().copied());
            })),
            Done::Preview(id, path, image) => {
                with(|s| s.files.get_mut(&id).filter(|f| f.holds(&path)).map(|f| f.icons.insert(path, image)));
                if !touched.contains(&id) {
                    touched.push(id);
                }
            }
            Done::Desktop(entries) => desk::arrived(entries),
            Done::DeskIcon(path, image) => desk::icon_arrived(path, image),
            Done::Listed(id, path, entries) => listed(HWND(id as _), path, entries),
            Done::Capture(id, image, frame, why) => captured(id, image, frame, why),
            Done::Changed(result) => {
                let open: Vec<isize> = with(|s| {
                    for f in s.files.values_mut() {
                        match &result {
                            Ok(name) => f.expect = name.clone(),
                            Err(why) => f.note = Some(why.clone()),
                        }
                    }
                    s.files.keys().copied().collect()
                })
                .unwrap_or_default();
                with(|s| s.desk.on.then(|| s.jobs.send(Job::Desktop))); // the Recycle Bin may look different
                for id in open {
                    read_again(HWND(id as _));
                    touched.push(id);
                }
            }
        }
    }
    with(|s| {
        for id in touched {
            if let Some(f) = s.files.get_mut(&id) {
                f.stale = true;
            }
        }
    });
    wake(); // the next frame shows all of it
}

/// A new Files window. It stays hidden until its folder has been read.
fn open_files(path: Option<PathBuf>) {
    let Some((home, dpi, count)) = with(|s| (s.places.iter().find(|p| p.name == "Home").map(|p| p.path.clone()), s.bar_canvas.dpi, s.files.len() as i32)) else { return };
    let path = path.or(home).or(std::env::var_os("USERPROFILE").map(PathBuf::from)).unwrap_or("C:\\".into());
    unsafe {
        let mut area = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&mut area as *mut RECT).cast()), Default::default());
        let (aw, ah) = (area.right - area.left, area.bottom - area.top);
        let (w, h) = ((980 * dpi / 96).min(aw * 9 / 10), (620 * dpi / 96).min(ah * 9 / 10));
        let shift = count % 5 * 28 * dpi / 96;
        let (x, y) = ((area.left + (aw - w) / 2 + shift).min(area.right - w), (area.top + (ah - h) / 2 + shift).min(area.bottom - h));
        let Ok(canvas) = Canvas::new(w, h, dpi) else { return };
        let mut f = Files::new(path.clone(), canvas);
        let title = HSTRING::from(f.title());
        f.kept = RECT { left: x, top: y, right: x + w, bottom: y + h };
        let style = WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
        let Ok(window) = CreateWindowExW(WS_EX_APPWINDOW, w!("LucideskFiles"), &title, style, x, y, w, h, None, None, GetModuleHandleW(None).unwrap_or_default(), None) else { return };
        // Ours are the only animations of this window.
        let _ = DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, (&TRUE as *const BOOL).cast(), 4);
        let _ = DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, (&DWMWCP_ROUND as *const DWM_WINDOW_CORNER_PREFERENCE).cast(), 4);
        with(|s| {
            let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&TRUE as *const BOOL).cast(), 4);
            s.files.insert(window.0 as isize, f);
            let _ = s.jobs.send(Job::List(window.0 as isize, path));
        });
        let _ = SetWindowPos(window, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
}

fn note_open_folders() {
    let open: Vec<PathBuf> = with(|s| s.files.values().map(|f| f.path.clone()).collect()).unwrap_or_default();
    *worker::OPEN.lock().unwrap() = open;
}

/// A folder has been read: the first one of a window, the next one, or the same again.
fn listed(w: HWND, path: PathBuf, mut entries: std::result::Result<Vec<files::Entry>, String>) {
    if let (Ok(all), false) = (&mut entries, pc::is_ours(&path)) {
        files::put_in_order(all, with(|s| files::ORDERS[s.order].1).unwrap_or_default());
    }
    let Some(first) = with(|s| {
        let may_move = s.may_move && !s.fx.brings(w);
        let f = s.files.get_mut(&(w.0 as isize))?;
        let first = f.entries.is_none();
        if first || f.going.as_ref().is_some_and(|g| g.0 == path) {
            f.arrive(path, entries, s.theme, &s.places, may_move);
        } else if f.path != path || f.going.is_some() || !f.reload(entries) {
            return None; // no longer wanted, or nothing new
        }
        Some(first)
    })
    .flatten() else {
        return;
    };
    note_open_folders();
    if let Some(title) = file(w, |f, _, _| f.title()) {
        unsafe {
            let _ = SetWindowTextW(w, &HSTRING::from(title));
        }
    }
    draw_files(w);
    if first {
        file(w, |f, _, _| f.ready = true);
        unfold(w, on_screen(|_, p| p == Spot::Files));
    }
    refresh_soon();
    wake();
}

fn draw_files(w: HWND) {
    with(|s| {
        let Some(f) = s.files.get_mut(&(w.0 as isize)) else { return };
        f.draw(s.theme, &s.places);
        s.fx.update(w, || sheet(f));
    });
    show_files(w);
}

fn show_files(w: HWND) {
    with(|s| {
        let Some(f) = s.files.get_mut(&(w.0 as isize)) else { return };
        let missing = f.missing();
        if f.icons.len() > 800 && !missing.is_empty() {
            f.icons.clear(); // a very large folder: keep only what is on screen
        }
        let size = f.canvas.px(files::ICON);
        for (path, online_only) in missing {
            f.icons.insert(path.clone(), None); // ask once
            let _ = s.pictures.send(Job::Preview(w.0 as isize, path, size, online_only));
        }
    });
    unsafe {
        let _ = InvalidateRect(w, None, false);
    }
}

fn sheet(f: &mut Files) -> Sheet {
    let radius = if f.maximized { 0 } else { f.canvas.px(8) };
    Sheet { pixels: f.canvas.sheet(radius), width: f.canvas.width, height: f.canvas.height }
}

fn unfold(w: HWND, small: RECT) {
    let Some((sheet, full)) = file(w, |f, _, _| (sheet(f), f.kept)) else { return };
    play(Some(sheet), full, Play::Assemble { small, then: w }, || ());
}

fn button_of(id: isize) -> RECT {
    on_screen(|s, p| matches!(p, Spot::Window(i) if s.windows[i].id == id))
}

/// Take a Files window apart, then put it away or close it.
fn fold(w: HWND, close: bool) {
    if with(|s| s.fx.brings(w)) == Some(true) {
        land();
    }
    let small = button_of(w.0 as isize);
    unsafe {
        let gone = !IsWindowVisible(w).as_bool() || IsIconic(w).as_bool();
        let (mut r, mut at) = (RECT::default(), POINT::default());
        let _ = GetClientRect(w, &mut r);
        let _ = ClientToScreen(w, &mut at);
        let full = RECT { left: at.x, top: at.y, right: at.x + r.right, bottom: at.y + r.bottom };
        let sheet = if gone { None } else { file(w, |f, _, _| {
            f.kept = full;
            sheet(f)
        }) };
        let away = || {
            if close {
                let _ = DestroyWindow(w);
            } else {
                let _ = ShowWindow(w, SW_MINIMIZE);
            }
        };
        match sheet {
            Some(sheet) => play(Some(sheet), full, Play::Collapse { small }, away),
            None => away(),
        }
    }
    refresh_soon();
}

/// Copy, cut, paste, delete or a new folder.
fn change_item(w: HWND, what: usize) {
    let Some((chosen, here)) = file(w, |f, _, _| (f.chosen().map(|e| e.path.clone()), f.path.clone())) else { return };
    let mut said = None;
    let send = |c| drop(with(|s| s.changes.send(Job::Change(c))));
    if pc::is_ours(&here) {
        // Drives, computers and deleted things are not files to move around.
        match (what, chosen) {
            (CMD_RESTORE, Some(path)) => send(Change::Restore(path)),
            (CMD_EMPTY, _) => send(Change::EmptyBin),
            _ => file(w, |f, _, _| f.note = Some("That does not work here".into())).unwrap_or_default(),
        }
        return draw_files(w);
    }
    match (what, chosen) {
        (CMD_COPY | CMD_CUT, Some(path)) => {
            let cut = what == CMD_CUT;
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            said = Some(match clip::set_file(w, &path, cut) {
                Ok(()) => format!("{name} is ready to be {}", if cut { "moved" } else { "copied" }),
                Err(_) => "The clipboard is busy, try again".into(),
            });
        }
        (CMD_DELETE, Some(path)) => send(Change::Delete(path)),
        (CMD_NEW, _) => send(Change::NewFolder(here)),
        (CMD_PASTE, _) => match clip::files(w) {
            Ok((files, true)) => {
                clip::clear(w);
                send(Change::Move(files, here));
            }
            Ok((files, false)) => send(Change::Copy(files, here)),
            Err(_) => said = Some("There are no files on the clipboard".into()),
        },
        _ => {}
    }
    file(w, |f, _, _| f.note = said);
    draw_files(w);
}

/// A key while a new name is typed.
fn rename_by(w: HWND, unit: u16) {
    let go = with(|s| {
        let f = s.files.get_mut(&(w.0 as isize))?;
        match unit {
            27 => f.rename = None,
            13 => {
                let new = f.rename.take()?.trim().trim_end_matches('.').to_string();
                let old = f.chosen()?;
                if new.is_empty() || new == old.name {
                    return None;
                }
                if new.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
                    f.note = Some("A name cannot have any of \\ / : * ? \" < > |".into());
                    return None;
                }
                return Some(Change::Rename(old.path.clone(), new));
            }
            unit => type_unit(f.rename.as_mut()?, &mut s.half, unit),
        }
        None
    })
    .flatten();
    if let Some(c) = go {
        with(|s| s.changes.send(Job::Change(c)));
    }
    draw_files(w);
}

fn go(w: HWND, path: PathBuf, way: Way, from: Option<RECT>) {
    with(|s| {
        if let Some(f) = s.files.get_mut(&(w.0 as isize)) {
            if f.path == path {
                return;
            }
            f.going = Some((path.clone(), way, from));
            let _ = s.jobs.send(Job::List(w.0 as isize, path));
        }
    });
}

fn read_again(w: HWND) {
    with(|s| s.files.get(&(w.0 as isize)).map(|f| s.jobs.send(Job::List(w.0 as isize, f.path.clone()))));
}

fn step_back(w: HWND, way: Way) {
    let to = file(w, |f, _, _| match way {
        Way::Back => f.back.last().cloned(),
        Way::Forward => f.forward.last().cloned(),
        _ => pc::up(&f.path),
    });
    if let Some(path) = to.flatten() {
        go(w, path, way, None);
    }
}

fn open_item(w: HWND) {
    let Some(Some((entry, from))) = file(w, |f, _, _| f.chosen().cloned().map(|e| (e, f.picked.and_then(|i| f.place_of(Part::Item(i)))))) else { return };
    if file(w, |f, _, _| pc::is(&f.path, pc::BIN)) == Some(true) {
        file(w, |f, _, _| f.note = Some("Right-click it to put it back where it was".into()));
        draw_files(w);
    } else if entry.folder {
        go(w, entry.path, Way::Open, from);
    } else {
        with(|s| s.jobs.send(Job::Open(entry.path.to_string_lossy().into_owned())));
    }
}

fn press(w: HWND, part: Part) {
    match part {
        Part::Back => step_back(w, Way::Back),
        Part::Forward => step_back(w, Way::Forward),
        Part::Up => step_back(w, Way::Up),
        Part::Crumb(i) => {
            if let Some(Some(path)) = file(w, |f, _, _| files::steps(&f.path).get(i).map(|s| s.1.clone())) {
                go(w, path, Way::Up, None);
            }
        }
        Part::Place(i) => {
            if let Some((Some(path), from)) = file(w, |f, _, places| (places.get(i).map(|p| p.path.clone()), f.place_of(part))) {
                go(w, path, Way::Open, from);
            }
        }
        Part::Item(_) => {} // chosen when it was pressed
        Part::Minimize => fold(w, false),
        Part::Close => fold(w, true),
        Part::Maximize => unsafe {
            let _ = ShowWindow(w, if IsZoomed(w).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
        },
    }
}

/// Bring a window to the front, whatever state it is in.
fn bring(id: isize) {
    let w = HWND(id as _);
    let ours = with(|s| s.files.contains_key(&id)) == Some(true);
    unsafe {
        let away = IsIconic(w).as_bool();
        if away && ours {
            return unfold(w, button_of(id));
        }
        if away {
            let _ = ShowWindowAsync(w, SW_RESTORE);
        }
        let _ = SetForegroundWindow(w);
    }
}

fn put_away(id: isize) {
    if with(|s| s.files.contains_key(&id)) == Some(true) {
        fold(HWND(id as _), false);
    } else {
        with(|s| s.pictures.send(Job::Capture(id, i32::MAX, Why::Minimize)));
    }
}

/// A click on a window's button: bring it forward, or put it away when it is in front.
fn switch_to(id: isize) {
    let w = HWND(id as _);
    unsafe {
        if GetForegroundWindow() == w && !IsIconic(w).as_bool() {
            put_away(id);
        } else {
            bring(id);
        }
    }
}

fn close_window(id: isize) {
    if with(|s| s.files.contains_key(&id)) == Some(true) {
        fold(HWND(id as _), true);
    } else {
        with(|s| s.pictures.send(Job::Capture(id, i32::MAX, Why::Close)));
    }
}

fn click(x: i32, button: u32) {
    let Some((bar, spot, windows, bottom)) = with(|s| (s.bar, bar::hit(&s.spots, x, s.bar_canvas.px(2)), s.windows.clone(), s.bottom)) else { return };
    hide_peek();
    match (spot, button) {
        (Some(Spot::Core), WM_LBUTTONUP) => toggle_hub(),
        (Some(Spot::Files), WM_LBUTTONUP) => open_files(None),
        (Some(Spot::Rings), WM_LBUTTONUP) => toggle_panel(Kind::Control),
        (Some(Spot::Voice), WM_LBUTTONUP) => match with(|s| s.panel.kind).flatten() {
            Some(Kind::Talk) => hide_panel(),
            _ => assist::call(),
        },
        (Some(Spot::Time), WM_LBUTTONUP) => toggle_panel(Kind::Time),
        (Some(Spot::Window(i)), WM_LBUTTONUP) => switch_to(windows[i].id),
        (Some(Spot::Window(i)), WM_MBUTTONUP) => close_window(windows[i].id),
        (Some(Spot::More(from)), WM_LBUTTONUP | WM_RBUTTONUP) => {
            let items: Vec<_> = windows.iter().enumerate().skip(from).map(|(i, w)| (CMD_WINDOW + i, w.title.as_str())).collect();
            if let Some(w) = popup(bar, &items).checked_sub(CMD_WINDOW).and_then(|i| windows.get(i)) {
                switch_to(w.id);
            }
        }
        (Some(Spot::Window(i)), WM_RBUTTONUP) => match popup(bar, &[(CMD_MINIMIZE, "Put away"), (CMD_CLOSE, "Close window")]) {
            CMD_MINIMIZE => put_away(windows[i].id),
            CMD_CLOSE => close_window(windows[i].id),
            _ => {}
        },
        (_, WM_RBUTTONUP) => match popup(bar, &[(CMD_EDGE, if bottom { "Move to the top" } else { "Move to the bottom" }), (CMD_SETUP, "Setup…"), (CMD_QUIT, "Quit Lucidesk")]) {
            CMD_SETUP => show_panel(Kind::Setup),
            CMD_EDGE => {
                with(|s| s.bottom = !bottom);
                place_bar();
                save_choices();
            }
            CMD_QUIT => unsafe {
                let _ = DestroyWindow(bar);
            },
            _ => {}
        },
        _ => {}
    }
}

/// The menu of a file or folder, or of the free room in one. The answer comes as WM_MENU.
fn file_menu(w: HWND, path: PathBuf, spec: &str, within: bool) {
    menu::ask(w, WM_MENU, path, spec.into(), within, with(|s| s.aura).unwrap_or(0));
}

fn order_words(now: Option<usize>) -> String {
    let all: Vec<String> = files::ORDERS.iter().enumerate().map(|(i, (name, _))| format!("{}{}={name}", if now == Some(i) { "*" } else { "" }, CMD_SORT + i)).collect();
    format!(">Sort by|{}|<", all.join("|"))
}

/// Paste is offered only when there are files to paste.
fn paste_word() -> String {
    if clip::has_files() { format!("{CMD_PASTE}=Paste\tCtrl+V|") } else { String::new() }
}

/// Windows Terminal when it is there, else PowerShell.
fn terminal(folder: Option<PathBuf>) {
    let Some(folder) = folder.filter(|f| f.is_dir()) else { return };
    let new = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join(r"Microsoft\WindowsApps\wt.exe")).filter(|p| std::fs::symlink_metadata(p).is_ok());
    let started = new.is_some_and(|p| std::process::Command::new(p).arg("-d").arg(&folder).spawn().is_ok());
    if !started {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("powershell.exe").current_dir(&folder).creation_flags(0x10).spawn(); // a console window of its own
    }
}

/// One of our own menus at the pointer. Everything else goes on moving behind it.
fn popup(owner: HWND, items: &[(usize, &str)]) -> usize {
    let items = items.iter().map(|(id, text)| menu::own(*id, text, false)).collect();
    unsafe {
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let Some((look, moves)) = with(|s| (s.theme, s.may_move)) else { return 0 };
        popup::track(owner, items, at, &look, moves, |_, _| vec![], || {
            let moving = with(|s| s.moving) == Some(true);
            if moving && !tick() {
                let _ = DwmFlush();
            }
            moving
        }) as usize
    }
}

fn low(l: LPARAM) -> i32 {
    l.0 as i16 as i32
}
fn high(l: LPARAM) -> i32 {
    (l.0 >> 16) as i16 as i32
}

/// Tell us when the pointer leaves this window.
fn track(w: HWND) {
    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: w, dwHoverTime: 0 };
    unsafe {
        let _ = TrackMouseEvent(&mut track);
    }
}

fn hover(spot: Option<Spot>) {
    if with(|s| s.life.glow.set(spot)) != Some(true) {
        return;
    }
    wake();
    let Some((bar, shown)) = with(|s| (s.bar, s.peek_live.is_some())) else { return };
    unsafe {
        let _ = KillTimer(bar, TIMER_PEEK);
        match spot {
            Some(Spot::Window(_)) => drop(SetTimer(bar, TIMER_PEEK, if shown { 60 } else { 350 }, None)),
            _ => hide_peek(),
        }
    }
}

/// A press on the assistant sends it away.
unsafe extern "system" fn orb_proc(w: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => {
            assist::hush();
            LRESULT(0)
        }
        _ => DefWindowProcW(w, message, wp, lp),
    }
}

unsafe extern "system" fn plain_proc(w: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(w, message, wp, lp)
}

unsafe extern "system" fn peek_proc(w: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(w, &mut p);
            with(|s| s.peek_canvas.show(dc));
            let _ = EndPaint(w, &p);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(w, message, wp, lp),
    }
}

unsafe extern "system" fn bar_proc(w: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            track(w);
            hover(with(|s| bar::hit(&s.spots, low(lp), s.bar_canvas.px(2))).flatten());
        }
        WM_MOUSELEAVE => hover(None),
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => click(low(lp), message),
        WM_MOUSEWHEEL => {
            let turn = (wp.0 >> 16) as i16 as f32 / 120.0;
            if let Some(v) = with(|s| s.now.volume.map(|v| if s.now.muted { 0.0 } else { v })).flatten() {
                order(Order::Volume((v + turn * 0.04).clamp(0.0, 1.0)));
                flash(Middle::Volume(0.0), 2);
            }
        }
        WM_HOTKEY if wp.0 == HOTKEY_TALK as usize => assist::call(),
        WM_HOTKEY => toggle_hub(),
        WM_TALK => assist::news(wp.0),
        WM_DESKTOP => drop(with(|s| if s.desk.on { s.jobs.send(Job::Desktop).is_ok() } else { false })),
        WM_DONE => take_results(),
        WM_NOW => news(),
        // For the tests: as if somebody had said its name.
        WM_WHERE if wp.0 == 1001 => assist::greet(),
        WM_WHERE if wp.0 == 1000 => return LRESULT(with(|s| s.now.volume).flatten().map_or(-1, |v| (v * 1000.0).round() as isize)),
        WM_WHERE => {
            let r = with(|s| s.spots.get(wp.0).map(|p| p.1)).flatten().unwrap_or_default();
            return LRESULT((((r.top + r.bottom) / 2) << 16 | ((r.left + r.right) / 2)) as isize);
        }
        WM_FRAMES => {
            let (n, work, wait) = with(|s| s.frames).unwrap_or_default();
            let micros = |s: f32| ((s * 1e6) as isize).min(0xffffff);
            return LRESULT(n as isize | (micros(work / n.max(1) as f32) << 16) | (micros(wait) << 40));
        }
        WM_TIMER => match wp.0 {
            TIMER_WINDOWS => {
                let _ = KillTimer(w, TIMER_WINDOWS);
                with(|s| s.waiting = false);
                refresh_windows();
            }
            TIMER_SECOND => second_passed(),
            TIMER_BEAT => feel_the_beat(),
            TIMER_PEEK => {
                let _ = KillTimer(w, TIMER_PEEK);
                show_peek();
            }
            TIMER_REST => {
                let _ = KillTimer(w, TIMER_REST);
                // Nothing moves any more: give the graphics card its memory back.
                with(|s| {
                    if !s.hub_open && !s.fx.busy() {
                        s.fx.rest();
                        // Our desktop keeps it: its picture lives there.
                        if !s.desk.on {
                            s.gpu = None;
                        }
                    }
                });
            }
            _ => {
                draw_bar();
                with(|s| s.desk.stale = true);
                wake();
                clock_timer(w);
            }
        },
        WM_TIMECHANGE => {
            draw_bar();
            clock_timer(w);
        }
        WM_CREATE => clock_timer(w),
        WM_DEVICECHANGE => {
            // A stick was plugged in or taken out.
            let open = with(|s| {
                let _ = s.jobs.send(Job::Places);
                s.files.iter().filter(|(_, f)| pc::is(&f.path, pc::THIS_PC)).map(|(id, _)| *id).collect::<Vec<_>>()
            });
            open.unwrap_or_default().into_iter().for_each(|id| read_again(HWND(id as _)));
        }
        WM_SETTINGCHANGE => {
            with(|s| s.may_move = theme::may_move());
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            end_hub();
            place_bar();
            refresh_windows();
        }
        WM_APPBAR if wp.0 as u32 == ABN_POSCHANGED => place_bar(),
        WM_APPBAR if wp.0 as u32 == ABN_FULLSCREENAPP => {
            make_room();
        }
        WM_ENDSESSION if wp.0 != 0 => drop(SHAppBarMessage(ABM_REMOVE, &mut app_bar(w))),
        WM_DESTROY => {
            SHAppBarMessage(ABM_REMOVE, &mut app_bar(w));
            let _ = UnregisterHotKey(w, HOTKEY);
            let _ = UnregisterHotKey(w, HOTKEY_TALK);
            PostQuitMessage(0);
        }
        _ => {
            if with(|s| s.explorer_back) == Some(message) {
                // Explorer started again and has forgotten our strip.
                SHAppBarMessage(ABM_NEW, &mut app_bar(w));
                place_bar();
            }
            return DefWindowProcW(w, message, wp, lp);
        }
    }
    LRESULT(0)
}

unsafe extern "system" fn panel_proc(w: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let on = |lp: LPARAM| with(|s| s.panel.hit(low(lp), high(lp))).flatten();
    match message {
        // The setup stays while you look at something else.
        WM_ACTIVATE if wp.0 & 0xffff == 0 => {
            if with(|s| s.panel.kind).flatten() != Some(Kind::Setup) {
                hide_panel();
            }
        }
        WM_CLOSE => hide_panel(),
        WM_CHAR if wp.0 == 27 => hide_panel(),
        WM_CHAR if with(|s| s.panel.kind).flatten() == Some(Kind::Talk) => {
            if wp.0 == 13 {
                assist::asked(with(|s| std::mem::take(&mut s.talk.field)).unwrap_or_default(), false);
            } else {
                with(|s| type_unit(&mut s.talk.field, &mut s.half, wp.0 as u16));
            }
            with(|s| s.panel.stale = true);
            wake();
        }
        WM_WHERE => {
            let r = with(|s| s.panel.spots.iter().find(|p| Some(&p.0) == TESTED.get(wp.0)).map(|p| p.1)).flatten().unwrap_or_default();
            return LRESULT((((r.top + r.bottom) / 2) << 16 | ((r.left + r.right) / 2)) as isize);
        }
        WM_MOUSEMOVE => {
            track(w);
            match with(|s| s.panel.dragged).flatten() {
                Some(what) => slide(what, low(lp)),
                None => {
                    let what = on(lp);
                    if with(|s| s.panel.glow.set(what)) == Some(true) {
                        wake();
                    }
                }
            }
        }
        WM_MOUSELEAVE => {
            if with(|s| s.panel.glow.set(None)) == Some(true) {
                wake();
            }
        }
        WM_LBUTTONDOWN => {
            if let Some(what @ (Touch::Volume | Touch::Light)) = on(lp) {
                with(|s| s.panel.dragged = Some(what));
                SetCapture(w);
                slide(what, low(lp));
            }
        }
        WM_CAPTURECHANGED => drop(with(|s| s.panel.dragged = None)),
        WM_LBUTTONUP => {
            if with(|s| s.panel.dragged.take()).flatten().is_some() {
                let _ = ReleaseCapture();
            } else if let Some(what) = on(lp) {
                touch(what);
            }
        }
        _ => return DefWindowProcW(w, message, wp, lp),
    }
    LRESULT(0)
}

unsafe extern "system" fn hub_proc(w: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        WM_ACTIVATE if wp.0 & 0xffff == 0 => hide_hub(false),
        WM_CLOSE => hide_hub(true),
        WM_WHERE => {
            let (x, y) = with(|s| s.hub.where_is(wp.0)).unwrap_or_default();
            return LRESULT((y << 16 | x) as isize);
        }
        WM_KEYDOWN => {
            let (x, y) = match VIRTUAL_KEY(wp.0 as u16) {
                VK_RIGHT => (1, 0),
                VK_LEFT => (-1, 0),
                VK_DOWN => (0, 1),
                VK_UP => (0, -1),
                VK_NEXT => (6, 0),
                VK_PRIOR => (-6, 0),
                VK_HOME => (-999, -9),
                VK_END => (999, 9),
                _ => return LRESULT(0),
            };
            with(|s| s.hub.move_by(x, y));
        }
        WM_CHAR => match wp.0 as u16 {
            13 => {
                let lost = with(|s| (s.hub.answer.is_none() && s.hub.found.is_empty()).then(|| s.hub.query.clone())).flatten().filter(|q| !q.trim().is_empty());
                if let Some(said) = lost {
                    // No app has that name: it was meant for the assistant.
                    hide_hub(false);
                    show_panel(Kind::Talk);
                    assist::asked(said, false);
                } else if let Some((answer, at)) = with(|s| (s.hub.answer.is_some(), s.hub.at)) {
                    pick(if answer { Hit::Answer } else { Hit::App(at) });
                }
            }
            27 => hide_hub(true),
            unit => drop(with(|s| {
                type_unit(&mut s.hub.query, &mut s.half, unit);
                s.hub.search();
                s.hub.hover = None;
            })),
        },
        WM_MOUSEMOVE => {
            // Windows also sends this when the hub opens under a pointer that rests:
            // only a real move may change the choice.
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            with(|s| {
                if std::mem::replace(&mut s.pointer, at) != at {
                    let (x, y) = (low(lp) as f32, high(lp) as f32);
                    s.hub.lean = (x / s.hub.size.0 * 2.0 - 1.0, y / s.hub.size.1 * 2.0 - 1.0);
                    s.hub.hover = s.hub.hit(x, y);
                    if let Some(Hit::App(i)) = s.hub.hover {
                        s.hub.at = i;
                    }
                }
            });
        }
        WM_MOUSEWHEEL => {
            let turn = (wp.0 >> 16) as i16 as f32 / 120.0;
            with(|s| {
                s.hub.turn_by(-turn * 2.0);
                s.hub.hover = None;
            });
        }
        WM_LBUTTONUP => match with(|s| s.hub.hit(low(lp) as f32, high(lp) as f32)).flatten() {
            Some(what) => pick(what),
            None => hide_hub(true),
        },
        WM_MBUTTONUP => {
            if let Some(Some(Hit::Card(i) | Hit::CloseCard(i))) = with(|s| s.hub.hit(low(lp) as f32, high(lp) as f32)) {
                pick(Hit::CloseCard(i));
            }
        }
        _ => return DefWindowProcW(w, message, wp, lp),
    }
    LRESULT(0)
}

fn clock_timer(w: HWND) {
    unsafe {
        let now = windows_time();
        SetTimer(w, TIMER_CLOCK, 60_000 - now + 50, None); // just after the minute changes
    }
}

fn windows_time() -> u32 {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    (ms % 60_000) as u32
}

unsafe extern "system" fn files_proc(w: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let part = |lp: LPARAM| file(w, |f, _, _| f.hit(low(lp), high(lp))).flatten();
    match message {
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(w, &mut p);
            file(w, |f, _, _| f.canvas.show(dc));
            let _ = EndPaint(w, &p);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCCALCSIZE if wp.0 != 0 => {
            // No frame of Windows: all of it is ours. A maximized window would reach past
            // the screen by the width of that frame.
            if IsZoomed(w).as_bool() {
                let dpi = GetDpiForWindow(w);
                let border = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                let (x, y) = (GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + border, GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + border);
                let r = &mut (*(lp.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                *r = RECT { left: r.left + x, top: r.top + y, right: r.right - x, bottom: r.bottom - y };
            }
        }
        WM_WHERE => {
            let r = file(w, |f, _, _| f.place_of(Part::Item(wp.0))).flatten().unwrap_or_default();
            return LRESULT(((((r.top + r.bottom) / 2) << 16) | ((r.left + r.right) / 2)) as isize);
        }
        WM_NCHITTEST => {
            let mut at = POINT { x: low(lp), y: high(lp) };
            let _ = ScreenToClient(w, &mut at);
            let place = file(w, |f, _, _| files::zone(at.x, at.y, &f.canvas, f.maximized, f.hit(at.x, at.y), f.content().top));
            return LRESULT(place.unwrap_or(HTCLIENT) as isize);
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(w).max(96) as i32;
            (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 560 * dpi / 96, y: 360 * dpi / 96 };
        }
        WM_SIZE if wp.0 as u32 != SIZE_MINIMIZED => {
            let dpi = GetDpiForWindow(w).max(96) as i32;
            file(w, |f, _, _| {
                f.maximized = wp.0 as u32 == SIZE_MAXIMIZED;
                let size = (low(lp).max(1), high(lp).max(1));
                if (f.canvas.width, f.canvas.height, f.canvas.dpi) != (size.0, size.1, dpi) {
                    if let Ok(canvas) = Canvas::new(size.0, size.1, dpi) {
                        f.resized(canvas);
                    }
                }
            });
            draw_files(w);
            let _ = UpdateWindow(w);
        }
        WM_DPICHANGED => {
            let r = *(lp.0 as *const RECT);
            file(w, |f, _, _| f.icons.clear());
            let _ = SetWindowPos(w, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        WM_ACTIVATE => {
            if wp.0 & 0xffff != 0 {
                read_again(w); // another app may have changed the folder
            }
            refresh_soon();
        }
        WM_MOUSEMOVE => {
            track(w);
            let on = part(lp);
            if file(w, |f, _, _| f.glow.set(on)) == Some(true) {
                wake();
            }
        }
        WM_MOUSELEAVE => {
            if file(w, |f, _, _| f.glow.set(None)) == Some(true) {
                wake();
            }
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let on = part(lp);
            file(w, |f, _, _| {
                f.pressed = on;
                f.rename = None;
                f.note = None;
                match on {
                    Some(Part::Item(i)) => f.picked = Some(i),
                    None => f.picked = None,
                    _ => {}
                }
            });
            draw_files(w);
        }
        WM_LBUTTONDBLCLK => match part(lp) {
            Some(Part::Item(i)) => {
                file(w, |f, _, _| f.picked = Some(i));
                open_item(w);
            }
            on => drop(file(w, |f, _, _| f.pressed = on)), // a quick second click on a button
        },
        WM_LBUTTONUP => {
            let on = part(lp);
            if let Some(on) = on.filter(|_| file(w, |f, _, _| f.pressed.take()).flatten() == on) {
                press(w, on);
            }
        }
        WM_RBUTTONUP if file(w, |f, _, _| pc::is(&f.path, pc::BIN)) == Some(true) => {
            let items = match part(lp) {
                Some(Part::Item(_)) => (CMD_RESTORE, "Put it back"),
                _ => (CMD_EMPTY, "Empty the Recycle Bin…"),
            };
            if popup(w, &[items]) != 0 {
                change_item(w, items.0);
            }
        }
        WM_RBUTTONUP if file(w, |f, _, _| pc::is_ours(&f.path)) == Some(true) => {
            if let (Some(Part::Item(_)), Some(Some(path))) = (part(lp), file(w, |f, _, _| f.chosen().map(|e| e.path.clone()))) {
                file_menu(w, path, &format!("{CMD_OPEN}=Open|~"), false);
            }
        }
        WM_RBUTTONUP => match part(lp) {
            Some(Part::Item(_)) => {
                let items = &format!("{CMD_OPEN}=Open|~|{CMD_CUT}=Cut\tCtrl+X|{CMD_COPY}=Copy\tCtrl+C|{CMD_RENAME}=Rename\tF2|{CMD_DELETE}=Move to the Recycle Bin\tDel|{CMD_REVEAL}=Show in File Explorer");
                if let Some(Some(path)) = file(w, |f, _, _| f.chosen().map(|e| e.path.clone())) {
                    file_menu(w, path, items, false);
                }
            }
            None if file(w, |f, _, _| inside(f.content(), low(lp), high(lp))) == Some(true) => {
                if let Some(path) = file(w, |f, _, _| f.path.clone()) {
                    let orders = order_words(with(|s| s.order));
                    file_menu(w, path, &format!("{orders}|{CMD_REFRESH}=Refresh\tF5|-|{}{CMD_NEW}=New folder\tCtrl+N|~|{CMD_TERMINAL}=Open a terminal here", paste_word()), true);
                }
            }
            _ => {}
        },
        WM_MENU => match wp.0 {
            0 | CMD_REFRESH => read_again(w), // a program may have changed the folder
            CMD_TERMINAL => terminal(file(w, |f, _, _| f.path.clone())),
            n if (CMD_SORT..CMD_SORT + files::ORDERS.len()).contains(&n) => {
                with(|s| s.order = n - CMD_SORT);
                save_choices();
                let open: Vec<isize> = with(|s| s.files.keys().copied().collect()).unwrap_or_default();
                open.iter().for_each(|id| read_again(HWND(*id as _)));
            }
            CMD_OPEN => open_item(w),
            CMD_REVEAL => {
                if let Some(Some(path)) = file(w, |f, _, _| f.chosen().map(|e| e.path.clone())) {
                    with(|s| s.jobs.send(Job::Reveal(path)));
                }
            }
            CMD_RENAME if file(w, |f, _, _| !pc::is_ours(&f.path)) == Some(true) => {
                file(w, |f, _, _| f.rename = f.chosen().map(|e| e.name.clone()));
                draw_files(w);
            }
            other => change_item(w, other),
        },
        WM_XBUTTONUP => step_back(w, if wp.0 >> 16 & 1 != 0 { Way::Back } else { Way::Forward }),
        WM_MOUSEWHEEL => {
            let turn = (wp.0 >> 16) as i16 as i32;
            file(w, |f, _, _| f.scroll_by((-turn * f.canvas.px(108) / 120) as f32));
            wake();
        }
        WM_SYSKEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
            VK_LEFT => step_back(w, Way::Back),
            VK_RIGHT => step_back(w, Way::Forward),
            VK_UP => step_back(w, Way::Up),
            _ => return DefWindowProcW(w, message, wp, lp),
        },
        WM_KEYDOWN => {
            let typing = file(w, |f, _, _| f.rename.is_some()) == Some(true);
            if typing {
                return LRESULT(0);
            }
            let (x, y) = match VIRTUAL_KEY(wp.0 as u16) {
                VK_RIGHT => (1, 0),
                VK_LEFT => (-1, 0),
                VK_DOWN => (0, 1),
                VK_UP => (0, -1),
                VK_NEXT => (0, 3),
                VK_PRIOR => (0, -3),
                VK_F2 => {
                    file(w, |f, _, _| f.rename = f.chosen().filter(|_| !pc::is_ours(&f.path)).map(|e| e.name.clone()));
                    draw_files(w);
                    return LRESULT(0);
                }
                VK_DELETE => {
                    change_item(w, CMD_DELETE);
                    return LRESULT(0);
                }
                VK_F5 => {
                    read_again(w);
                    return LRESULT(0);
                }
                _ => return LRESULT(0),
            };
            file(w, |f, _, _| f.step_choice(x, y));
            draw_files(w);
            wake();
        }
        WM_CHAR => {
            let unit = wp.0 as u16;
            if file(w, |f, _, _| f.rename.is_some()) == Some(true) {
                rename_by(w, unit);
                return LRESULT(0);
            }
            let empty = file(w, |f, _, _| f.filter.is_empty()).unwrap_or(true);
            match unit {
                3 => change_item(w, CMD_COPY),
                24 => change_item(w, CMD_CUT),
                22 => change_item(w, CMD_PASTE),
                14 => change_item(w, CMD_NEW),
                13 => open_item(w),
                8 if empty => step_back(w, Way::Up),
                _ => {
                    with(|s| {
                        if let Some(f) = s.files.get_mut(&(w.0 as isize)) {
                            f.note = None;
                            if unit == 27 {
                                f.filter.clear();
                            } else {
                                type_unit(&mut f.filter, &mut s.half, unit);
                            }
                            f.apply_filter();
                        }
                    });
                    draw_files(w);
                }
            }
        }
        WM_SYSCOMMAND if wp.0 & 0xfff0 == SC_MINIMIZE as usize => fold(w, false),
        WM_CLOSE => fold(w, true),
        WM_DESTROY => {
            with(|s| s.files.remove(&(w.0 as isize)));
            note_open_folders();
            refresh_soon();
        }
        _ => return DefWindowProcW(w, message, wp, lp),
    }
    LRESULT(0)
}

fn type_unit(query: &mut String, half: &mut Option<u16>, unit: u16) {
    match unit {
        8 => drop(query.pop()),
        127 => {
            // Ctrl+Backspace: the last word
            let end = query.trim_end().rfind(' ').map_or(0, |i| i + 1);
            query.truncate(end);
        }
        0..=31 => {}
        0xd800..=0xdbff => *half = Some(unit),
        _ => {
            let units = [half.take().unwrap_or(0), unit];
            let units = if units[0] == 0 { &units[1..] } else { &units[..] };
            if query.chars().count() < 300 {
                query.extend(char::decode_utf16(units.iter().copied()).flatten());
            }
        }
    }
}

#[cfg(test)]
#[path = "../test/film.rs"]
mod film;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing() {
        let (mut q, mut half) = (String::new(), None);
        for unit in "Zoë کروم 🎉".encode_utf16() {
            type_unit(&mut q, &mut half, unit);
        }
        assert_eq!(q, "Zoë کروم 🎉");
        type_unit(&mut q, &mut half, 8);
        assert_eq!(q, "Zoë کروم ");
        type_unit(&mut q, &mut half, 127);
        assert_eq!(q, "Zoë ");
        type_unit(&mut q, &mut half, 27);
        assert_eq!(q, "Zoë ");
    }
}
