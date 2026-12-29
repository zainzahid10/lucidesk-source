//! Draws the launch film with the real program and made-up data: nothing of your own computer
//! is in it. See `test/film.py`, which adds the sound.
use super::*;
use canvas::Font;
use pages::Mood;
use std::path::Path;

const EMMA: i32 = 7;
const MICHAEL: i32 = 6;
const GEORGE: i32 = 9;
/// Who says what: a narrator, somebody at the computer, and the assistant. What the assistant
/// says is what the program says ("Lucy desk" is how Lucidesk sounds); its answer about being tired came from the real model.
const SAID: [(&str, i32, &str); 16] = [
    ("n1", EMMA, "This is Windows."),
    ("n2", EMMA, "With a new face. And someone to talk to."),
    ("u1", MICHAEL, "/həlˈoʊ dʒˈɑːɹvɪs."),
    ("j1", GEORGE, "At your service. What do you need?"),
    ("u2", MICHAEL, "Open YouTube in Chrome, with my work profile."),
    ("j2", GEORGE, "Right away. YouTube for Work."),
    ("u3", MICHAEL, "I am tired today."),
    ("j3", GEORGE, "I'm sorry to hear that. Take a deep breath and rest a bit."),
    ("u4", MICHAEL, "/ʃˈʌt dˈaʊn, dʒˈɑːɹvɪs."),
    ("j4", GEORGE, "Call me when you need me."),
    ("n3", EMMA, "Every menu is new, and keeps what your own programs add."),
    ("n4", EMMA, "So are your drives and files."),
    ("n5", EMMA, "Type, and it finds it."),
    ("n6", EMMA, "Four colour moods. Even the lock screen follows."),
    ("n7", EMMA, "The assistant runs on your own computer. And one press gives you your old Windows back."),
    ("n8", EMMA, "Lucy desk. Free, and open source."),
];

/// Makes the voices, into the folder LUCIDESK_FILM.
#[test]
fn film_voices() {
    let Ok(folder) = std::env::var("LUCIDESK_FILM") else { return };
    if std::env::var("LUCIDESK_FILM_DRAW").is_ok() {
        return;
    }
    let only = std::env::var("LUCIDESK_FILM_ONLY").unwrap_or_default();
    let said: Vec<_> = SAID.into_iter().filter(|s| only.is_empty() || only.split(',').any(|o| o == s.0)).collect();
    let sounds = speaker::film(&said.iter().map(|s| (s.1, s.2)).collect::<Vec<_>>());
    for ((name, _, text), sound) in said.iter().zip(sounds) {
        println!("VOICE {name} {:.2} s  {text}", (sound.len() - 44) as f32 / 48000.0);
        std::fs::write(format!("{folder}/voice/{name}.wav"), sound).unwrap();
    }
}

const W: i32 = 1920;
const H: i32 = 1080;
const FPS: f32 = 30.0;
const LONG: f32 = 53.0;
/// The upper edge of the bar.
const BAR: i32 = H - 84;
/// Who speaks when: also in `film.py`.
const VOICES: [(&str, f32); 16] = [
    ("n1", 0.5), ("n2", 3.6), ("u1", 7.0), ("j1", 8.7), ("u2", 11.0), ("j2", 14.3), ("u3", 17.3), ("j3", 19.6), ("u4", 23.4), ("j4", 24.9),
    ("n3", 27.4), ("n4", 31.6), ("n5", 34.4), ("n6", 38.9), ("n7", 44.4), ("n8", 49.3),
];
/// When the colours change
const TURNS: [f32; 4] = [38.4, 39.1, 39.8, 40.5];

/// How loud a sound is, thirty times a second.
fn loudness(file: &str) -> Vec<f32> {
    let all = std::fs::read(file).unwrap();
    let rate = u32::from_le_bytes(all[24..28].try_into().unwrap()) as usize;
    let at = all.windows(4).position(|w| w == b"data").unwrap() + 8;
    let sound: Vec<f32> = all[at..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
    let each: Vec<f32> = sound.chunks(rate / FPS as usize).map(|p| (p.iter().map(|x| x * x).sum::<f32>() / p.len() as f32).sqrt()).collect();
    let most = each.iter().copied().fold(0.001, f32::max);
    each.iter().map(|x| (x / most).sqrt()).collect()
}

fn picture(c: &mut Canvas) -> Image {
    Image { width: c.width, height: c.height, pixels: c.pixels().to_vec() }
}

/// Words as a picture, on a plate or not.
fn words(text: &str, font: Font, dpi: i32, color: u32, plate: bool, t: &theme::Theme) -> Image {
    let mut c = Canvas::new(8, 8, dpi).unwrap();
    let wide = c.text_width(text, font) + c.px(48);
    let mut c = Canvas::new(wide, c.px(if matches!(font, Font::Huge) { 96 } else { 44 }), dpi).unwrap();
    c.clear(None);
    let all = RECT { left: 0, top: 0, right: c.width, bottom: c.height };
    if plate {
        let r = RECT { left: c.px(6), top: c.px(5), right: c.width - c.px(6), bottom: c.height - c.px(5) };
        let cut = c.px(11);
        c.plate(r, cut, t, canvas::mix(t.back, t.field, 120), 0.94, 0.5);
    }
    c.text(text, all, font, color, DT_CENTER);
    picture(&mut c)
}

#[test]
fn film() {
    let Ok(folder) = std::env::var("LUCIDESK_FILM") else { return };
    if std::env::var("LUCIDESK_FILM_DRAW").is_err() {
        return;
    }
    use std::io::Write;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    // The sky moves in the film: View, Moving wallpaper.
    desk::LIVE.store(true, Ordering::Relaxed);
    let loud: Vec<(&str, f32, Vec<f32>)> = VOICES.iter().map(|(n, at)| (*n, *at, loudness(&format!("{folder}/voice/{n}.wav")))).collect();
    let heard = |who: char, now: f32| loud.iter().filter(|v| v.0.starts_with(who) && now >= v.1).find_map(|v| v.2.get(((now - v.1) * FPS) as usize)).copied();

    // Only programs that come with Windows, so that nothing personal is seen.
    let known = ["Calculator", "Camera", "Character Map", "Clock", "Command Prompt", "Control Panel", "Event Viewer", "File Explorer", "Media Player", "Microsoft Edge", "Microsoft Store", "Notepad", "Paint", "Photos", "Registry Editor", "Remote Desktop Connection", "Resource Monitor", "Run", "Services", "Settings", "Snipping Tool", "Sound Recorder", "Sticky Notes", "System Information", "Task Manager", "Task Scheduler", "Terminal", "Weather", "Windows PowerShell"];
    let apps: Vec<worker::App> = worker::list_apps().unwrap().into_iter().filter(|a| known.contains(&a.name.as_str())).collect();
    let icon = |name: &str| apps.iter().find(|a| a.name == name).and_then(|a| worker::app_icon(&a.id, 72).ok());
    println!("{} apps", apps.len());

    let gpu = Gpu::new().unwrap();
    let mut t = theme::theme(0);
    let entry = |name: &str, folder: bool| files::Entry { name: name.into(), path: format!("C:\\Demo\\{name}").into(), folder, ..Default::default() };
    let place = |path: &str, size: u64| files::Entry { name: pc::name(Path::new(path)).unwrap().into(), path: path.into(), folder: true, size, ..Default::default() };
    let mut on_desk = vec![place(pc::THIS_PC, 0), place(pc::NETWORK, 0), place(pc::BIN, 3)];
    on_desk.extend(["Projects", "Photos", "Music"].map(|n| entry(n, true)));
    let shown: Vec<&str> = ["Microsoft Edge", "Notepad", "Paint", "Calculator", "Terminal", "Settings"].into_iter().filter(|n| icon(n).is_some()).collect();
    on_desk.extend(shown.iter().map(|n| entry(n, false)));
    let mut desk = desk::tests::film(&gpu, on_desk, shown.iter().map(|n| (format!("C:\\Demo\\{n}").into(), icon(n))).collect());

    let mut bar = Canvas::new(W, 84, 144).unwrap();
    let (mut life, mut still) = (Life::default(), bar::Still::default());
    let windows = vec![open::Window { id: 1, title: "Microsoft Edge".into(), files: false }, open::Window { id: 2, title: "Notepad".into(), files: false }];
    let mut with_files = windows.clone();
    with_files.push(open::Window { id: 3, title: "This PC".into(), files: true });
    let icons: HashMap<isize, Option<Image>> = [(1, icon("Microsoft Edge")), (2, icon("Notepad"))].into();
    let now = Now {
        battery: Some(system::Battery { percent: 81, charging: true, left: None }),
        volume: Some(0.4), light: Some(0.7), wifi: Some(true), bluetooth: Some(true), network: Some("Home".into()), cpu: 0.18, memory: 0.42,
        media: Some(system::Media { title: "Night drive".into(), artist: "A demo song".into(), playing: false }),
        ..Default::default()
    };

    // This PC, with made-up drives
    let places: Vec<Place> = [("Home", "\u{e80f}"), ("Desktop", "\u{e7f4}"), ("Documents", "\u{e8a5}"), ("Downloads", "\u{e896}"), ("Pictures", "\u{e91b}"), ("Music", "\u{e8d6}"), ("Videos", "\u{e714}")].iter().enumerate().map(|(i, (name, icon))| Place { name: name.to_string(), path: format!("C:\\Demo\\{name}").into(), icon, color: t.heat(i as f32 / 6.0), full: None }).collect();
    let drive = |name: &str, full: f32, about: &str| files::Entry { name: name.into(), path: format!("{}\\", &name[name.len() - 3..name.len() - 1]).into(), folder: true, full: Some(full), about: about.into(), ..Default::default() };
    let mut inside = vec![drive("Windows (C:)", 0.62, "181 GB free of 476 GB\nLocal disk  ·  NTFS"), drive("Work (D:)", 0.41, "549 GB free of 931 GB\nLocal disk  ·  NTFS"), drive("Camera (E:)", 0.08, "58 GB free of 64 GB\nRemovable  ·  exFAT")];
    for (name, mark) in [("Home", "\u{e80f}"), ("Desktop", "\u{e7f4}"), ("Documents", "\u{e8a5}"), ("Downloads", "\u{e896}"), ("Pictures", "\u{e91b}"), ("Music", "\u{e8d6}"), ("Videos", "\u{e714}")] {
        inside.push(files::Entry { mark, ..entry(name, true) });
    }
    inside.extend([place(pc::NETWORK, 0), place(pc::BIN, 3)]);
    let mut pc = Files::new(pc::THIS_PC.into(), Canvas::new(1290, 816, 126).unwrap());
    pc.arrive(pc::THIS_PC.into(), Ok(inside), t, &places, false);
    pc.ready = true;
    let mut notes = Files::new("C:\\Demo\\Projects".into(), Canvas::new(1000, 620, 120).unwrap());
    notes.arrive("C:\\Demo\\Projects".into(), Ok(["Website", "Garden", "Holiday", "Recipes", "Music", "Budget"].map(|n| entry(n, true)).into()), t, &places, false);
    notes.ready = true;
    notes.draw(t, &places);

    let stage = Stage::new(&gpu, gpu::tests::hidden(), W, H).unwrap();
    let mut hub = Hub::default();
    hub.apps = Some(apps.iter().map(|a| worker::App { name: a.name.clone(), id: a.id.clone() }).collect());
    hub.helper = "Jarvis".into();
    (hub.size, hub.scale, hub.core) = ((W as f32, H as f32), 1.5, (57.0, H as f32 - 42.0));
    for a in &apps {
        hub.icons.insert(a.id.clone(), worker::app_icon(&a.id, 72).ok());
    }

    let mut orb = orb::Orb::new(HWND::default());
    let mut talk = pages::Talk { model: Some(2), hears: true, always: true, ..Default::default() };
    let setup = pages::Setup::default();
    let mut panel = Panel::default();
    let mut board = Canvas::new(630, 930, 144).unwrap();

    // Said, from, until, how high, font, size, on a plate
    let white = 0xffffff;
    let quiet = 0xc9c2dc;
    let small = Font::Bold;
    let lines: Vec<(Image, f32, f32, i32, i32)> = [
        ("This is Windows.", -1.0, 2.3, W / 2, 540, Font::Huge, 170, white, false),
        ("With a new face.", 3.6, 6.4, 1130, 520, Font::Huge, 130, white, false),
        ("“Hello Jarvis.”", 7.0, 8.4, W / 2, 925, small, 190, t.aura[2], true),
        ("“Open YouTube in Chrome, with my work profile.”", 11.0, 14.1, W / 2, 925, small, 190, t.aura[2], true),
        ("“I am tired today.”", 17.3, 19.0, W / 2, 925, small, 190, t.aura[2], true),
        ("Answered by a model on this laptop. Waiting time shortened.", 19.6, 23.1, W / 2, 925, small, 140, quiet, true),
        ("“Shut down, Jarvis.”", 23.4, 24.8, W / 2, 925, small, 190, t.aura[2], true),
        ("Every right-click menu, with all your programs add to it", 27.4, 31.0, W / 2, 945, small, 170, white, true),
        ("Drives and files in the same design", 31.5, 34.0, W / 2, 938, small, 170, white, true),
        ("Type to find an app, do a sum, start a timer", 34.8, 37.4, W / 2, 1010, small, 170, white, true),
        ("Four colour moods, one press", 38.3, 40.9, 700, 900, small, 190, white, true),
        ("The lock screen follows", 41.3, 43.9, W / 2, 980, small, 170, white, true),
        ("Lucidesk", 44.3, 99.0, W / 2, 370, Font::Huge, 210, white, false),
        ("Free and open source. Written in Rust.", 44.8, 99.0, W / 2, 545, Font::Large, 260, white, false),
        ("The AI runs on your own PC. No account. No ads.", 45.3, 99.0, W / 2, 630, Font::Large, 200, quiet, false),
        ("One press gives you the old Windows back.", 46.6, 99.0, W / 2, 700, Font::Large, 200, quiet, false),
    ].into_iter().map(|(text, from, to, x, y, font, dpi, color, plate)| (words(text, font, dpi, color, plate, &t), from, to, x, y)).collect();

    // The menu, one picture for every row the pointer passes, and the one that opens from it.
    popup::DPI.store(176, Ordering::Relaxed);
    let menu = |words: &str, signs: &[&'static str], lit: Option<usize>| {
        let mut items = menu::read_own(words);
        items.iter_mut().filter(|i| !i.line).zip(signs).for_each(|(i, s)| i.sign = s);
        let (width, height, pixels) = popup::picture(items, lit, &t);
        Image { width, height, pixels }
    };
    let own = format!(">View|1=x|<|>Sort by|1=x|<|{CMD_REFRESH}=Refresh\tF5|-|{CMD_NEW}=New folder|>New|1=x|<|-|{CMD_FILES}=Open the desktop in Files|{CMD_TERMINAL}=Open a terminal here|-|{CMD_AURA}=Next aura|{CMD_SCREEN}=Display settings|{CMD_ASK}=Ask the assistant|{CMD_LOCK}=Lock the screen|{CMD_SETUP}=Setup…");
    let menus: Vec<Image> = [None, Some(0), Some(1), Some(2), Some(4), Some(5)].into_iter().map(|lit| menu(&own, &[], lit)).collect();
    let subs: Vec<Image> = [None, Some(0), Some(1), Some(3)].into_iter().map(|lit| menu("201=Folder|202=Shortcut|-|203=Text Document|204=Bitmap image|205=Compressed folder", &["\u{e8b7}", "\u{e71b}", "\u{e8a5}", "\u{e91b}", "\u{f012}"], lit)).collect();
    // A window of the browser, only hinted at: what is in it belongs to others.
    let page = {
        let mut p = Canvas::new(1080, 560, 144).unwrap();
        p.clear(None);
        p.plate(RECT { left: 12, top: 12, right: 1068, bottom: 548 }, 26, &t, t.side, 1.0, 0.6);
        p.text("Chrome  ·  Work", RECT { left: 44, top: 28, right: 500, bottom: 72 }, Font::Bold, t.text, DT_LEFT);
        p.round(RECT { left: 40, top: 82, right: 1040, bottom: 126 }, 20, t.over, 24);
        p.text("youtube.com", RECT { left: 66, top: 82, right: 900, bottom: 126 }, Font::Text, t.quiet, DT_LEFT);
        for i in 0..8 {
            let (x, y) = (40 + i % 4 * 252, 150 + i / 4 * 190);
            p.round(RECT { left: x, top: y, right: x + 236, bottom: y + 130 }, 14, t.heat(i as f32 / 7.0), 70);
            p.round(RECT { left: x, top: y + 142, right: x + 190, bottom: y + 154 }, 6, t.over, 60);
        }
        picture(&mut p)
    };
    let sky = Image { width: W, height: H, pixels: lock::sky(&gpu, W, H, 0).unwrap() };
    let (clock, day) = (words("9:41", Font::Huge, 300, white, false, &t), words("Monday, 28 December", Font::Large, 210, white, false, &t));

    let only: Option<Vec<usize>> = std::env::var("LUCIDESK_FILM_ONLY").ok().map(|s| s.split(',').map(|x| (x.parse::<f32>().unwrap() * FPS) as usize).collect());
    let mut out = only.is_none().then(|| {
        std::process::Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", "1920x1080", "-r", "30", "-i", "-", "-vf", "format=yuv420p", "-c:v", "libx264", "-preset", "fast", "-crf", "15", "-colorspace", "bt709", &format!("{folder}/silent.mp4")]).stdin(std::process::Stdio::piped()).spawn().unwrap()
    });
    let mut c = Canvas::new(W, H, 144).unwrap();
    let rise = |now: f32, from: f32, to: f32| motion::smooth((now - from) / 0.45) * (1.0 - motion::smooth((now - to + 0.3) / 0.3));
    let (mut glow, mut hub_on, mut panel_on) = (0.0f32, false, false);
    let mut last = vec![];
    let dt = 1.0 / FPS;
    for n in 0..(LONG * FPS) as usize {
        let s = n as f32 * dt;
        let at = |moment: f32| n == (moment * FPS).round() as usize;
        let see = only.as_ref().is_none_or(|o| o.contains(&n));
        // The colours change on the beat.
        for (i, moment) in TURNS.into_iter().enumerate() {
            if at(moment) {
                t = theme::theme((i + 1) % 4);
                desk::tests::film_colours(&mut desk);
            }
        }
        if s >= 2.3 {
            last = desk::tests::film_frame(&mut desk, dt, &t, (1200.0 + 500.0 * (s * 0.35).sin(), 500.0 + 200.0 * (s * 0.5).cos()));
        }
        c.clear(Some(0x07050d));
        if s >= 2.3 {
            c.pixels().copy_from_slice(&last);
        }

        // The bar comes from below.
        let has_files = (31.2..36.2).contains(&s);
        let middle = bar::Middle::Clock;
        let all = if has_files { &with_files } else { &windows };
        life.step(dt, all, if has_files { 3 } else { 1 }, &now, bar::middle_width(&middle) * 3 / 2, |x| x * 3 / 2);
        bar::draw(&mut bar, &bar::View { theme: t, windows: all, icons: &icons, active: if has_files { 3 } else { 1 }, open: None, time: "9:41 am", date: "Mon 28 Dec", now: &now, life: &life, middle: &middle, clock: s, beat: glow * 0.6, ear: true }, &mut still);
        let up = motion::smooth((s - 3.0) / 0.7);
        let strip = picture(&mut bar);
        if up > 0.0 {
            c.image(&strip, W as f32 / 2.0, BAR as f32 + 42.0 + (1.0 - up) * 84.0, W as f32, 1.0);
        }

        // Files
        let open = rise(s, 31.2, 34.0);
        if open > 0.0 {
            pc.step(dt, t, &places);
            pc.draw(t, &places);
            let sheet = picture(&mut pc.canvas);
            c.image(&sheet, W as f32 / 2.0, 450.0 + (1.0 - open) * 60.0, 1290.0 * if open > 0.999 { 1.0 } else { 0.9 + 0.1 * open }, open);
        }

        // The browser
        let open = rise(s, 14.7, 17.1);
        if open > 0.0 {
            c.image(&page, W as f32 / 2.0, 585.0 + (1.0 - open) * 50.0, 1080.0, open);
        }

        // The menus
        let open = rise(s, 27.1, 31.1);
        if open > 0.0 {
            let row = [27.7, 27.95, 28.2, 28.45, 28.7].iter().filter(|m| s >= **m).count();
            let put = |c: &mut Canvas, i: &Image, x: f32, y: f32, k: f32| c.image(i, x + i.width as f32 / 2.0, y + i.height as f32 / 2.0 + (1.0 - k) * 12.0, i.width.max(i.height) as f32, k);
            put(&mut c, &menus[row], 600.0, 70.0, open);
            let more = rise(s, 28.9, 31.1);
            if more > 0.0 {
                let row = [29.4, 29.7, 30.0].iter().filter(|m| s >= **m).count();
                put(&mut c, &subs[row], 600.0 + menus[0].width as f32 - 34.0, 338.0, more);
            }
        }

        // The hub takes the whole screen.
        if at(34.0) {
            hub.start(gpu.texture(W, H, c.pixels(), true).ok(), &[open::Window { id: 1, title: "Projects".into(), files: true }, open::Window { id: 3, title: "This PC".into(), files: true }]);
            hub.picture(&gpu, 1, Some(picture(&mut notes.canvas)), None, true, &t);
            hub.picture(&gpu, 3, Some(picture(&mut pc.canvas)), None, true, &t);
            hub.opening = true;
            hub_on = true;
        }
        for (i, moment) in [35.1, 35.3, 35.5, 35.7].into_iter().enumerate() {
            if at(moment) {
                hub.query = "calc"[..=i].into();
                hub.search();
            }
        }
        if at(37.3) {
            hub.opening = false;
        }
        if hub_on {
            hub_on = hub.step(dt);
            if hub_on && see {
                hub.draw(&stage, &t);
                let seen = stage.read().unwrap();
                c.pixels().copy_from_slice(&seen);
                stage.end(false).unwrap();
            }
        }

        // The panel
        if at(38.0) {
            panel.open(Kind::Control);
            panel_on = true;
        }
        let open = rise(s, 38.0, 41.2);
        if panel_on && open > 0.0 {
            for i in 0..2 {
                panel.remember_load(&Now { cpu: 0.2 + 0.15 * (s * 3.0 + i as f32).sin(), memory: 0.42, ..Default::default() });
            }
            panel.step(dt, &now);
            board.clear(None);
            let aura = TURNS.iter().filter(|m| s >= **m).count() % 4;
            panel.draw(&mut board, &panel::Show { talk: &talk, setup: &setup, aura_at: aura, clock: s, now: &now, art: None, theme: t, awake: false, win_key: true, aura: theme::AURAS[aura].0, time: "9:41 am", seconds: 33.0, today: panel::Day { year: 2026, month: 12, day: 28 }, timer: None });
            let sheet = picture(&mut board);
            c.image(&sheet, W as f32 - 330.0, 530.0 + (1.0 - open) * 50.0, 930.0, open);
        }

        // The assistant
        for (moment, mood, mine, said) in [
            (8.4, Mood::Speaking, false, "At your service. What do you need?"),
            (10.7, Mood::Listening, false, ""),
            (13.8, Mood::Thinking, true, "Open YouTube in Chrome, with my work profile."),
            (14.3, Mood::Speaking, false, "Right away. YouTube for Work."),
            (16.6, Mood::Listening, false, ""),
            (18.6, Mood::Thinking, true, "I am tired today."),
            (19.6, Mood::Speaking, false, "I'm sorry to hear that. Take a deep breath and rest a bit."),
            (23.1, Mood::Listening, false, ""),
            (24.9, Mood::Speaking, false, "Call me when you need me."),
        ] {
            if at(moment) {
                talk.mood = mood;
                if !said.is_empty() {
                    talk.add(mine, said);
                }
                orb.come();
            }
        }
        if at(26.6) {
            orb.leave();
        }
        let to = heard('j', s).map(|l| 0.25 + 0.75 * l).or(heard('u', s).map(|l| 0.18 + 0.8 * l)).unwrap_or(0.2 + 0.08 * (s * 4.0).sin());
        glow += (to - glow) * 0.45;
        if let Some((light, down, alpha)) = orb::tests::film(&mut orb, dt, &t, &talk, s, glow).filter(|_| see) {
            c.image(&light, W as f32 / 2.0, light.height as f32 / 2.0 + down, light.width as f32, alpha);
        }

        // The lock screen
        let locked = motion::smooth((s - 41.1) / 0.5) * (1.0 - motion::smooth((s - 43.8) / 0.5));
        if locked > 0.0 {
            c.image(&sky, W as f32 / 2.0, H as f32 / 2.0, W as f32, locked);
            c.image(&clock, W as f32 / 2.0, 250.0, clock.width as f32, locked);
            c.image(&day, W as f32 / 2.0, 385.0, day.width as f32, locked);
        }

        // It gets dark for the last words.
        let dark = motion::smooth((s - 43.9) / 0.7);
        if dark > 0.0 {
            let keep = 256 - (dark * 176.0) as u32;
            c.pixels().iter_mut().for_each(|p| *p = 0xff000000 | (*p & 0xff00ff) * keep >> 8 & 0xff00ff | (*p & 0xff00) * keep >> 8 & 0xff00);
        }
        for (image, from, to, x, y) in &lines {
            let show = rise(s, *from, *to);
            if show > 0.0 {
                c.image(image, *x as f32, *y as f32 + ((1.0 - show) * 14.0).round(), image.width.max(image.height) as f32, show);
            }
        }
        if let Some(out) = &mut out {
            let bytes: Vec<u8> = c.pixels().iter().flat_map(|p| p.to_le_bytes()).collect();
            out.stdin.as_mut().unwrap().write_all(&bytes).unwrap();
        } else if see {
            std::fs::write(format!("{folder}/stills/f{:05}-{W}x{H}.raw", (s * 100.0) as u32), c.pixels().iter().flat_map(|p| (p | 0xff000000).to_le_bytes()).collect::<Vec<_>>()).unwrap();
        }
    }
    if let Some(mut out) = out {
        drop(out.stdin.take());
        assert!(out.wait().unwrap().success());
    }
}
