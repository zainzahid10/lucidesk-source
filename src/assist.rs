//! The assistant at work: it takes what was typed or heard, does it, and answers.
use super::*;
use ai::{Ask, Told};
use command::Action;
use habits::Habits;
use pages::Mood;
use speaker::Who;
use voice::{Listen, Sound};

/// Open the talk panel, and the microphone with it when it can hear.
pub fn call() {
    if with(|s| s.panel.kind).flatten() == Some(Kind::Talk) {
        return listen();
    }
    with(|s| s.orb.leave());
    show_panel(Kind::Talk);
    with(|s| {
        s.talk.hears = ai::can_hear();
        // Load what will be needed while the first words are said.
        let _ = s.ask.send(Ask::Warm { model: s.talk.model, name: s.talk.name.clone(), ears: s.talk.hears });
    });
    if with(|s| s.talk.hears) == Some(true) {
        listen();
    }
}

/// Somebody said only its name: it says something back. The question at the end opens the
/// microphone as soon as it is spoken (see `news`).
pub fn greet() {
    appear();
    with(|s| {
        s.talk.hears = ai::can_hear();
        s.talk.spoken = true;
        let _ = s.ask.send(Ask::Warm { model: s.talk.model, name: s.talk.name.clone(), ears: s.talk.hears });
    });
    if with(|s| s.talk.aloud) == Some(true) {
        speaker::warm();
        answer(vary(&GREETINGS).into());
    } else if with(|s| s.talk.mood) != Some(Mood::Listening) {
        listen();
    }
}

/// Somebody called it: it drops in from above and takes no window and no key away. The
/// panel is for typing; when it is open, that is where the talk goes on.
fn appear() {
    let window = with(|s| {
        let come = s.panel.kind != Some(Kind::Talk);
        if come {
            s.orb.come();
        }
        come.then_some(s.orb.window)
    });
    if let Some(w) = window.flatten() {
        orb::show(w, true);
        wake();
    }
}

/// Stop talking, stop listening, go away.
pub fn hush() {
    voice::say(String::new(), 0, 0);
    with(|s| {
        s.talk.mood = Mood::Rest;
        s.talk.saying = None;
        s.talk.spoken = false;
        s.orb.leave();
        let _ = s.listen.send(s.at_rest());
    });
    wake();
}

/// It has to end with a question mark.
const GREETINGS: [&str; 5] = ["At your service. What do you need?", "I am here. What shall we do?", "Good to hear you. What is next?", "Always. What can I do?", "Yes, boss?"];
const FAREWELLS: [&str; 3] = ["Very well.", "Call me when you need me.", "I will be around."];
/// While it thinks. An answer cuts it short.
const MOMENTS: [&str; 4] = ["One moment.", "Let me think.", "On it.", "Let me see."];
const ALWAYS: [&str; 13] = [GREETINGS[0], GREETINGS[1], GREETINGS[2], GREETINGS[3], GREETINGS[4], FAREWELLS[0], FAREWELLS[1], FAREWELLS[2], MOMENTS[0], MOMENTS[1], MOMENTS[2], MOMENTS[3], "Time is up."];

/// Not the same words every time.
fn vary<'a>(all: &[&'a str]) -> &'a str {
    static TURN: AtomicUsize = AtomicUsize::new(0);
    all[TURN.fetch_add(1, Ordering::Relaxed) % all.len()]
}

/// Say something nobody asked for. It does not open the microphone afterwards.
pub fn remark(text: &str) {
    if with(|s| s.talk.aloud && s.talk.mood == Mood::Rest) == Some(true) {
        voice::say(text.into(), 0, 0);
    }
}

/// A word when the desktop is up.
pub fn welcome() {
    if with(|s| s.talk.aloud && !s.setup.first && s.talk.model.is_some()) != Some(true) {
        return;
    }
    let hour = unsafe { GetLocalTime() }.wHour;
    remark(match hour {
        5..=11 => "Good morning. Everything is ready.",
        12..=16 => "Good afternoon. Everything is ready.",
        17..=22 => "Good evening. Everything is ready.",
        _ => "You are up late. Everything is ready.",
    });
}

/// Looks after the battery, once each time it gets low.
pub fn mind_battery() {
    static TOLD: AtomicBool = AtomicBool::new(false);
    let Some(Some(b)) = with(|s| s.now.battery) else { return };
    if b.charging || b.percent > 25 {
        TOLD.store(false, Ordering::Relaxed);
    } else if b.percent <= 20 && !TOLD.swap(true, Ordering::Relaxed) {
        let text = format!("{} percent battery left. A charger would be a good idea.", b.percent);
        flash(Middle::Note(text.clone()), 6);
        remark(&text);
    }
}

/// What is said again and again is made once, so it comes without a wait.
pub fn ready_voice() {
    if with(|s| s.talk.aloud) == Some(true) {
        speaker::prepare(&ALWAYS);
    }
}

/// The microphone: on, or off when it is on.
pub fn listen() {
    voice::say(String::new(), 0, 0); // it stops talking when you want to
    let done = with(|s| {
        s.talk.hears = ai::can_hear();
        if !s.talk.hears {
            s.talk.add(false, "I cannot hear yet. Setup can fetch my ears; until then, type to me.");
            return;
        }
        let on = s.talk.mood != Mood::Listening;
        s.talk.mood = if on { Mood::Listening } else { Mood::Rest };
        let _ = s.listen.send(if on { Listen::Once } else { s.at_rest() });
    });
    if done.is_some() {
        wake();
    }
}

/// Somebody typed or said this.
pub fn asked(said: String, spoken: bool) {
    let said = said.trim().to_string();
    if spoken && command::nothing(&said) {
        return with(|s| s.orb.leave()).unwrap_or_default();
    }
    if said.is_empty() {
        return;
    }
    if command::dismissed(&said) {
        answer(vary(&FAREWELLS).into());
        with(|s| s.talk.spoken = false); // no more listening until somebody greets it
        return;
    }
    // The second yes for something that ends the day
    if let Some((power, at)) = with(|s| s.talk.pending.take()).flatten() {
        if at.elapsed().as_secs() < 30 && command::yes(&said) {
            with(|s| (s.talk.spoken, _) = (false, s.talk.add(true, said.clone())));
            answer("As you wish. See you soon.".into());
            return power.go();
        }
        if said.split_whitespace().count() <= 4 {
            return answer("Then we carry on.".into());
        }
    }
    let Some(found) = with(|s| {
        s.talk.add(true, said.clone());
        s.talk.spoken = spoken;
        let names: Vec<&str> = s.hub.apps.iter().flatten().map(|a| a.name.as_str()).collect();
        command::understand(&said, &names)
    }) else {
        return;
    };
    let look = found.iter().flatten().find_map(|a| if let Action::Look(l) = a { Some(l.clone()) } else { None });
    if let Some(what) = look {
        // Whatever else was asked is done while it looks.
        let more: Vec<String> = found.into_iter().flatten().filter(|a| !matches!(a, Action::Look(_))).map(act).collect();
        if !web::on() {
            return answer(format!("{} {OFFLINE}", more.join(" ")).trim().into());
        }
        let now = facts(&said);
        with(|s| {
            s.talk.mood = Mood::Thinking;
            let _ = s.ask.send(Ask::Look { model: s.talk.model, name: s.talk.name.clone(), said, now, what });
        });
        return wake();
    }
    if let Some(actions) = found {
        let answers: Vec<String> = actions.into_iter().map(act).collect();
        return answer(answers.join(" "));
    }
    let now = facts(&said);
    let waits = with(|s| {
        let model = s.talk.model?;
        s.talk.mood = Mood::Thinking;
        s.ask.send(Ask::Think { model, name: s.talk.name.clone(), said, now }).ok()
    });
    // Something to hear while the model works.
    if waits == Some(Some(())) && spoken && with(|s| s.talk.aloud) == Some(true) {
        let word = vary(&MOMENTS);
        if speaker::ready_made(word).is_some() {
            voice::say(word.into(), 0, 0);
        }
    }
    if waits.flatten().is_none() {
        answer("That is beyond my commands. Setup can give me a mind that understands it.".into());
    }
    wake();
}

const OFFLINE: &str = "I am not allowed on the internet yet. The globe in my panel switches it on.";

/// What is true right now, for the model: only what the question is about, or it tells the
/// time to somebody who asked for a joke.
fn facts(said: &str) -> String {
    let said = said.to_lowercase();
    let about = |any: &[&str]| said.split(|c: char| !c.is_alphanumeric()).any(|w| any.contains(&w));
    with(|s| {
        let mut all = Vec::new();
        if about(&["time", "clock", "hour", "date", "day", "today", "tonight", "tomorrow", "yesterday", "week", "month", "year", "now", "current", "last", "next", "until", "when", "baje", "waqt", "aaj", "kal", "tareekh", "din"]) {
            all.push(format!("It is {} on {}.", time_text(PCWSTR::null()), time_text(w!("dddd, d MMMM yyyy"))));
        }
        if let Some(b) = s.now.battery.filter(|_| about(&["battery", "charge", "charging", "power"])) {
            all.push(format!("Battery {}%{}.", b.percent, if b.charging { ", charging" } else { "" }));
        }
        if let Some(v) = s.now.volume.filter(|_| about(&["volume", "sound", "loud", "louder", "quiet", "quieter", "awaz"])) {
            all.push(format!("Volume {:.0}%.", v * 100.0));
        }
        if about(&["chrome", "browser", "profile", "profiles", "edge", "brave", "tab", "website"]) {
            all.push(format!("Browser profiles: {}.", browser::known().join(", ")));
        }
        let english = if pages::LANGUAGES[s.talk.language].0 == "en" { ai::ENGLISH } else { "" };
        format!("{}{english}", all.join(" "))
    })
    .unwrap_or_default()
}

fn answer(text: String) {
    if text.is_empty() {
        return;
    }
    let speak = with(|s| {
        s.talk.add(false, text.clone());
        s.talk.mood = Mood::Rest;
        (s.talk.aloud, s.bar.0 as isize, s.panel.kind == Some(Kind::Talk) || s.orb.here)
    });
    let Some((aloud, bar, seen)) = speak else { return };
    if !seen {
        flash(Middle::Note(text.clone()), 5);
    }
    if aloud {
        voice::say(text, bar, WM_TALK);
    }
    wake();
}

fn said_opening(name: &str) -> String {
    vary(&["Opening {}.", "{}, coming up.", "Right away. {}.", "{} it is."]).replace("{}", name)
}

/// The keys are for the window behind our panel.
fn let_go() {
    if with(|s| s.panel.kind).flatten() == Some(Kind::Talk) {
        hide_panel();
    }
}

/// One more sentence of an answer that is still being made.
fn said_part(part: String) {
    let begin = with(|s| {
        if !s.talk.aloud {
            return None;
        }
        if let Some((more, n)) = &mut s.talk.saying {
            *n += 1;
            let _ = more.send(part.clone());
            return None;
        }
        // Somebody sent it away or asked something else meanwhile.
        if s.talk.mood != Mood::Thinking {
            return None;
        }
        let (more, parts) = std::sync::mpsc::channel();
        let _ = more.send(part.clone());
        s.talk.saying = Some((more, 1));
        Some((parts, s.bar.0 as isize))
    });
    if let Some((parts, bar)) = begin.flatten() {
        voice::say_parts(parts, false, bar, WM_TALK);
    }
}

/// Do one thing and say what was done.
fn act(a: Action) -> String {
    let Some(now) = with(|s| s.now.clone()) else { return String::new() };
    let percent = |v: i32| (v as f32 / 100.0).clamp(0.0, 1.0);
    let switch = |have: Option<bool>, on: bool, name: &str, what: Touch| match have {
        None => format!("This computer has no {name}."),
        Some(is) => {
            if is != on {
                touch(what);
            }
            format!("{name} is {}.", if on { "on" } else { "off" })
        }
    };
    match a {
        Action::OpenApp(what) => {
            let found = with(|s| {
                let apps = s.hub.apps.as_ref()?;
                let app = &apps[command::best(&what, &apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>())?];
                s.jobs.send(Job::Launch(app.id.clone())).ok()?;
                Some(app.name.clone())
            });
            found.flatten().map_or(format!("I cannot find {what} here."), |n| said_opening(&n))
        }
        Action::OpenFolder(what) => match with(|s| s.places.iter().find(|p| p.name.eq_ignore_ascii_case(what.trim())).map(|p| (p.name.clone(), p.path.clone()))).flatten() {
            Some((name, path)) => {
                open_files(Some(path));
                format!("Here is {name}.")
            }
            None => format!("I do not know the folder {what}."),
        },
        Action::CloseWindow(what) => {
            let found = with(|s| command::best(&what, &s.windows.iter().map(|w| w.title.as_str()).collect::<Vec<_>>()).map(|i| (s.windows[i].id, s.windows[i].title.clone()))).flatten();
            match found {
                Some((id, title)) => {
                    close_window(id);
                    format!("Closing {title}.")
                }
                None => format!("I see no window called {what}."),
            }
        }
        Action::Browse(page) => match browser::open(&page) {
            Ok(name) => said_opening(&name),
            Err(why) => why,
        },
        Action::Press(key) => {
            let_go();
            hands::press(key);
            "Done.".into()
        }
        Action::Write(text) => {
            let_go();
            hands::write(&text);
            "Written.".into()
        }
        Action::Place(place) => {
            let_go();
            let window = with(|s| s.windows.iter().find(|w| w.id == s.active).or(s.windows.first()).map(|w| w.id)).flatten();
            if window.is_some_and(|w| hands::put(HWND(w as _), place)) { "Done.".into() } else { "I see no window for that.".into() }
        }
        Action::Screenshot => {
            let_go();
            hands::screenshot();
            "Got it. It is in Pictures, Screenshots.".into()
        }
        Action::Settings(what) => {
            with(|s| s.jobs.send(Job::Open(hands::settings(&what))));
            "Here are the settings.".into()
        }
        Action::FindFile(what) => {
            let home = std::env::var("USERPROFILE").unwrap_or_default();
            with(|s| s.jobs.send(Job::Open(format!("search-ms:query={}&crumb=location:{}", web::escape(&what), web::escape(&home)))));
            format!("Looking for {what} on this computer.")
        }
        Action::Power(power) => {
            with(|s| s.talk.pending = Some((power, Instant::now())));
            power.question().into()
        }
        Action::Search(what) => {
            let words = web::escape(&what);
            with(|s| s.jobs.send(Job::Open(format!("https://duckduckgo.com/?q={words}"))));
            format!("Looking for {what}.")
        }
        Action::Look(_) => OFFLINE.into(),
        Action::Volume(v) => {
            order(Order::Volume(percent(v)));
            format!("Volume {v}.")
        }
        Action::VolumeBy(by) => {
            let v = ((now.volume.unwrap_or(0.0) * 100.0).round() as i32 + by).clamp(0, 100);
            order(Order::Volume(percent(v)));
            format!("Volume {v}.")
        }
        Action::Mute(on) => {
            order(Order::Mute(on));
            if on { "Quiet.".into() } else { "Sound is back.".into() }
        }
        Action::Light(_) | Action::LightBy(_) if now.light.is_none() => "This screen does not let me change its light.".into(),
        Action::Light(v) => {
            order(Order::Light(percent(v)));
            format!("Brightness {v}.")
        }
        Action::LightBy(by) => {
            let v = ((now.light.unwrap_or(0.5) * 100.0).round() as i32 + by).clamp(5, 100);
            order(Order::Light(percent(v)));
            format!("Brightness {v}.")
        }
        Action::Wifi(on) => switch(now.wifi, on, "Wi-Fi", Touch::Wifi),
        Action::Bluetooth(on) => switch(now.bluetooth, on, "Bluetooth", Touch::Bluetooth),
        Action::Airplane(on) => switch(now.wifi.or(now.bluetooth).map(|_| now.airplane()), on, "Airplane mode", Touch::Airplane),
        Action::Awake(on) => switch(with(|s| s.awake), on, "Stay awake", Touch::Awake),
        Action::Play | Action::Next | Action::Previous if now.media.is_none() => "Nothing is playing.".into(),
        Action::Play => {
            order(Order::Play);
            "Done.".into()
        }
        Action::Next => {
            order(Order::Next);
            "Next one.".into()
        }
        Action::Previous => {
            order(Order::Previous);
            "Back one.".into()
        }
        Action::Timer(seconds) => {
            start_timer(seconds);
            let part = |n: u64, name: &str| if n == 0 { String::new() } else { format!(" {n} {name}{}", if n == 1 { "" } else { "s" }) };
            format!("Timer for{}{}{}.", part(seconds / 3600, "hour"), part(seconds / 60 % 60, "minute"), part(seconds % 60, "second"))
        }
        Action::StopTimer => {
            with(|s| s.timer = None);
            "The timer is off.".into()
        }
        Action::Aura => {
            touch(Touch::Aura);
            with(|s| format!("{}.", theme::AURAS[s.aura].0)).unwrap_or_default()
        }
        Action::ShowDesktop => {
            unsafe {
                if let Ok(shell) = CoCreateInstance::<_, IShellDispatch>(&Shell, None, CLSCTX_INPROC_SERVER) {
                    let _ = shell.MinimizeAll();
                }
            }
            "Here is your desktop.".into()
        }
        Action::Lock => {
            unsafe {
                let _ = LockWorkStation();
            }
            "Locked.".into()
        }
        Action::Hub => {
            show_hub();
            String::new()
        }
        Action::Control | Action::Calendar | Action::Setup => {
            show_panel(match a {
                Action::Control => Kind::Control,
                Action::Calendar => Kind::Time,
                _ => Kind::Setup,
            });
            String::new()
        }
        Action::TellTime => format!("It is {}, {}.", time_text(PCWSTR::null()), time_text(w!("dddd d MMMM"))),
        Action::TellBattery => match now.battery {
            Some(b) => format!("{} percent{}.", b.percent, if b.charging { ", and charging" } else { "" }),
            None => "This computer runs on mains power.".into(),
        },
    }
}

/// News from the threads that think, hear and speak.
pub fn news(what: usize) {
    match what {
        0 => fetched(),
        3 => drop(with(|s| s.talk.mood = Mood::Speaking)),
        4 => {
            let again = with(|s| {
                if s.talk.mood == Mood::Speaking {
                    s.talk.mood = Mood::Rest;
                }
                // Called by its name it goes on listening after each answer, until it is sent away
                // or nobody says anything. In the panel only after a question.
                let asks = s.talk.lines.last().is_some_and(|l| !l.0 && l.1.ends_with(['?', '؟']));
                s.talk.spoken && s.talk.mood == Mood::Rest && (s.orb.here || s.panel.kind == Some(Kind::Talk) && asks)
            });
            if again == Some(true) {
                listen();
            }
        }
        _ => {}
    }
    for told in std::mem::take(&mut *ai::TOLD.lock().unwrap()) {
        match told {
            Told::Heard { said, called } => heard(said, called),
            Told::Part(part) => said_part(part),
            Told::Reply(say, actions) if with(|s| s.talk.saying.is_some()) == Some(true) => {
                debug_assert!(actions.is_empty());
                // What was not said yet; dropping the sender ends it.
                with(|s| {
                    if let Some((more, n)) = s.talk.saying.take() {
                        for rest in speaker::sentences(&say).into_iter().skip(n) {
                            let _ = more.send(rest);
                        }
                    }
                    s.talk.add(false, say);
                });
            }
            Told::Reply(say, actions) => {
                // What was done says it better than what was meant to be done.
                let failed: Vec<String> = actions.into_iter().map(act).filter(|a| a.starts_with("I ") || a.starts_with("This ") || a.starts_with("It is") || a == OFFLINE || a.contains("percent") || a.contains("Shall I?") || a.contains("not on this computer") || a.contains("does not start")).collect();
                answer(if failed.is_empty() { say } else { failed.join(" ") });
            }
            Told::Trouble(why) => {
                with(|s| s.talk.saying = None);
                answer(why);
            }
        }
    }
    for sound in std::mem::take(&mut *voice::SOUNDS.lock().unwrap()) {
        if matches!(sound, Sound::Sentence(_, false)) {
            speaker::warm(); // it will be needed when the words are understood
        }
        with(|s| match sound {
            Sound::Perhaps(sound) => {
                let _ = s.ask.send(Ask::Guess { sound, name: s.talk.name.clone(), language: pages::LANGUAGES[s.talk.language].0, apps: s.hub.apps.iter().flatten().map(|a| a.name.clone()).collect() });
            }
            Sound::Sentence(sound, called) => {
                if !called {
                    s.talk.mood = Mood::Thinking;
                    let _ = s.listen.send(s.at_rest());
                }
                let _ = s.ask.send(Ask::Hear { sound, name: s.talk.name.clone(), called, language: pages::LANGUAGES[s.talk.language].0, apps: s.hub.apps.iter().flatten().map(|a| a.name.clone()).collect() });
            }
            Sound::Silence => {
                s.talk.mood = Mood::Rest;
                s.orb.leave();
                let _ = s.listen.send(s.at_rest());
            }
            Sound::Trouble(why) => {
                s.talk.mood = Mood::Rest;
                s.talk.always = false;
                s.talk.add(false, why);
            }
        });
    }
    wake();
}

fn heard(said: String, called: bool) {
    if !called {
        with(|s| s.talk.mood = Mood::Rest);
        return asked(said, true);
    }
    // Everything without the name in it is forgotten right here.
    match with(|s| command::called(&said, &s.talk.name)).flatten() {
        Some(rest) if rest.trim().chars().filter(|c| c.is_alphanumeric()).count() < 2 => greet(),
        Some(rest) => {
            appear();
            asked(rest, true);
        }
        None => {}
    }
}

/// The download moved on, or is over.
fn fetched() {
    let now = ai::PROGRESS.lock().unwrap().clone();
    let ready = with(|s| {
        let was = std::mem::replace(&mut s.setup.progress, now.clone());
        s.panel.stale = true;
        if !was.running || now.running {
            return None;
        }
        look_again(&mut s.setup);
        if now.trouble.is_some() {
            return Some(false);
        }
        s.talk.model = Some(s.setup.model);
        s.talk.hears = ai::can_hear();
        let _ = s.ask.send(Ask::Warm { model: s.talk.model, name: s.talk.name.clone(), ears: true });
        Some(true)
    });
    match ready.flatten() {
        Some(true) => {
            save_choices();
            let name = with(|s| s.talk.name.clone()).unwrap_or_default();
            answer(format!("Hello, I am {name}. I live on this computer now. What shall we do?"));
        }
        Some(false) => flash(Middle::Note("The download stopped".into()), 4),
        None => {}
    }
}

fn look_again(k: &mut pages::Setup) {
    k.spec = ai::Spec::read();
    k.advice = k.spec.advice();
    k.here = std::array::from_fn(ai::has);
}

/// The setup opens: look at this computer first.
pub fn prepare() {
    let (habits, starts) = (Habits::read(), habits::starts());
    with(|s| {
        let k = &mut s.setup;
        if !k.first {
            k.wants = [s.desk.on, habits.dark(), s.wrap.1, s.win_key.is_some(), starts, s.lock];
        } else {
            k.wants = [true; 6];
        }
        k.page = 0;
        look_again(k);
        if !k.progress.running {
            k.progress.trouble = None;
            k.model = s.talk.model.or(k.advice).unwrap_or(0);
        }
    });
}

/// Make Windows look the way the switches say.
fn transform() {
    let Some((wants, before)) = with(|s| (s.setup.wants, s.setup.before)) else { return };
    let old = Habits::read();
    with(|s| {
        if before == 0 {
            s.setup.before = old.pack();
        }
        (s.setup.first, s.setup.page) = (false, 2);
    });
    // The first state is kept on disk before anything changes.
    save_choices();
    with(|s| s.wrap = (wants[1], wants[2]));
    wrap();
    use_win_key(wants[3]);
    if habits::starts() != wants[4] {
        habits::set_starts(wants[4]);
    }
    desk::show(wants[0]);
    if with(|s| std::mem::replace(&mut s.lock, wants[5])) != Some(wants[5]) {
        if wants[5] {
            lock::dress();
        } else {
            lock_back();
        }
    }
    save_choices();
}

/// Put Windows into its new clothes, as chosen in the setup.
pub fn wrap() {
    let Some(((dark, hide), Some(before), alone)) = with(|s| (s.wrap, Habits::unpack(s.setup.before), s.guard.is_none())) else { return };
    if alone && (dark || hide) {
        // The way back stands ready before anything changes.
        let guard = habits::guard(before.pack());
        with(|s| s.guard = guard);
    }
    Habits { apps_light: before.apps_light && !dark, windows_light: before.windows_light && !dark, tucked: before.tucked || hide }.apply();
    habits::hide_taskbars(hide);
}

/// Look at everything once, for the last page of the setup.
fn check() {
    let voices = voice::voices();
    let mic = voice::microphone();
    with(|s| {
        let model = s.talk.model.filter(|m| ai::has(*m));
        let said = |yes: bool, a: &str, b: &str| if yes { a.to_string() } else { b.to_string() };
        let hidden = habits::taskbars_hidden();
        s.setup.checks = vec![
            ("Desktop", s.desk.on, said(s.desk.on, "wallpaper and icons are ours", "the one of Windows")),
            ("Windows taskbar", hidden, said(hidden, "hidden", "still shown")),
            ("Windows key", s.win_key.is_some(), said(s.win_key.is_some(), "opens the Hub", "opens Start")),
            ("Start with Windows", habits::starts(), said(habits::starts(), "yes", "no")),
            ("Mind", model.is_some(), model.map_or("not downloaded".into(), |m| ai::MODELS[m].name.into())),
            ("Ears", ai::can_hear(), said(ai::can_hear(), "Whisper is here", "not downloaded")),
            ("Microphone", mic.is_some(), mic.unwrap_or("none found".into())),
            ("Voice", speaker::who() != Who::Windows || !voices.is_empty(), if speaker::who() != Who::Windows { format!("{}, a natural voice", speaker::who().name()) } else { said(!voices.is_empty(), &voices.join(", "), "Windows has none") }),
        ];
    });
}

/// The lock screen as it was. Spotlight can only be chosen by hand, so its page is opened.
fn lock_back() {
    if !lock::give_back() {
        with(|s| s.jobs.send(worker::Job::Open("ms-settings:lockscreen".into())));
        flash(Middle::Note("Choose Windows Spotlight here to have it back".into()), 8);
    }
}

/// Everything as it was before the first setup.
pub fn give_back() {
    let (before, guard) = with(|s| {
        s.wrap = (false, false);
        (std::mem::take(&mut s.setup.before), s.guard.take())
    })
    .unwrap_or_default();
    if let Some(mut g) = guard {
        let _ = g.kill();
    }
    habits::hide_taskbars(false);
    if let Some(h) = Habits::unpack(before) {
        h.apply();
    }
    if habits::starts() {
        habits::set_starts(false);
    }
    use_win_key(false);
    desk::show(false);
    flash(Middle::Note("Your Windows is as it was".into()), 5);
    if with(|s| std::mem::take(&mut s.lock)) == Some(true) {
        lock_back();
    }
    save_choices();
}

/// The buttons of the talk panel and the setup.
pub fn pressed(what: Touch) {
    match what {
        Touch::Mic => listen(),
        Touch::Aloud => {
            // Every voice that is here, then none.
            voice::say(String::new(), 0, 0);
            with(|s| {
                let next = (0..Who::ALL.len()).filter(|_| !s.talk.aloud).chain(speaker::who() as usize + 1..Who::ALL.len()).find(|&i| Who::ALL[i].here());
                s.talk.aloud = next.is_some();
                speaker::choose(next.unwrap_or(0));
                let said = match next.map(|i| Who::ALL[i]) {
                    Some(Who::George) => "George speaks now. He takes a moment longer.".into(),
                    Some(who) => format!("{} speaks now.", who.name()),
                    None => "I am silent now.".into(),
                };
                s.talk.add(false, said);
            });
            ready_voice();
            save_choices();
        }
        Touch::Web => {
            let on = !web::ON.fetch_xor(true, Ordering::Relaxed);
            with(|s| {
                s.talk.add(false, if on { "I may look things up now: weather, news, rates of money and Wikipedia. Only the words I look for leave this computer." } else { "Offline again." });
                // It has to learn what it can do before the next question.
                let _ = s.ask.send(Ask::Warm { model: s.talk.model, name: s.talk.name.clone(), ears: false });
            });
            save_choices();
        }
        Touch::Always => {
            with(|s| {
                s.talk.hears = ai::can_hear();
                if s.talk.hears {
                    s.talk.always = !s.talk.always;
                    let _ = s.listen.send(s.at_rest());
                } else {
                    s.talk.add(false, "I cannot hear yet. Setup can fetch my ears.");
                }
            });
            save_choices();
        }
        Touch::Name => {
            with(|s| {
                let at = pages::NAMES.iter().position(|n| *n == s.talk.name).map_or(0, |i| (i + 1) % pages::NAMES.len());
                s.talk.name = pages::NAMES[at].into();
                s.talk.add(false, format!("Call me {}.", s.talk.name));
                s.desk.stale = true;
            });
            save_choices();
        }
        Touch::Language => {
            with(|s| s.talk.language = (s.talk.language + 1) % pages::LANGUAGES.len());
            save_choices();
        }
        Touch::ToSetup => {
            show_panel(Kind::Setup);
            with(|s| s.setup.page = 2);
        }
        Touch::PickAura(i) => set_aura(i),
        Touch::Page(i) => {
            if i == 3 {
                check();
            }
            with(|s| s.setup.page = i);
        }
        Touch::Want(i) => drop(with(|s| s.setup.wants[i] = !s.setup.wants[i])),
        Touch::Transform => transform(),
        Touch::GiveBack => {
            hide_panel();
            give_back();
        }
        Touch::PickModel(i) => drop(with(|s| {
            if !s.setup.progress.running {
                s.setup.model = i;
                s.setup.progress.trouble = None;
            }
        })),
        Touch::Download => drop(with(|s| {
            s.setup.progress = ai::Progress { running: true, all: 1, ..Default::default() };
            ai::fetch(s.setup.model, s.setup.spec.clone(), s.bar.0 as isize, WM_TALK);
        })),
        Touch::StopFetch => ai::STOP.store(true, Ordering::Relaxed),
        Touch::Use => {
            with(|s| s.talk.model = Some(s.setup.model));
            save_choices();
            call();
        }
        Touch::Close => {
            hide_panel();
            with(|s| s.setup.first = false);
            save_choices();
        }
        _ => {}
    }
}
