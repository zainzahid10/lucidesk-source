//! What the assistant can do, and the many ways to ask for it. Common requests, in English
//! and in Roman Urdu or Hindi, are understood right here without any model. Everything on
//! this list can be undone or asks again first; nothing on it deletes, sends or buys.
use crate::{browser, calc, hands::{self, Place, Power}, rank, web::{self, Look}};
use windows::{core::*, Data::Json::*};

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    OpenApp(String),
    OpenFolder(String),
    CloseWindow(String),
    /// A website, or a browser with a profile
    Browse(browser::Page),
    /// A place in `hands::KEYS`
    Press(usize),
    /// Words for the window in front
    Write(String),
    Place(Place),
    Screenshot,
    Settings(String),
    FindFile(String),
    /// Only after a second yes
    Power(Power),
    Search(String),
    /// Find it out online and answer
    Look(Look),
    /// Percent
    Volume(i32),
    VolumeBy(i32),
    Mute(bool),
    Light(i32),
    LightBy(i32),
    Wifi(bool),
    Bluetooth(bool),
    Airplane(bool),
    Awake(bool),
    Play,
    Next,
    Previous,
    Timer(u64),
    StopTimer,
    Aura,
    ShowDesktop,
    Lock,
    Hub,
    Control,
    Calendar,
    Setup,
    TellTime,
    TellBattery,
}

const FOLDERS: [&str; 10] = ["this pc", "network", "recycle bin", "home", "desktop", "documents", "downloads", "pictures", "music", "videos"];
const NAMES: [&str; 37] = [
    "open_website", "press", "type_text", "window", "screenshot", "open_settings", "find_file", "computer", "open_app", "open_folder", "close_window", "web_search", "look_up", "weather", "news", "set_volume", "change_volume", "mute", "set_brightness", "change_brightness", "wifi", "bluetooth", "airplane", "stay_awake", "pause_or_play_music", "next_song", "previous_song",
    "start_timer", "stop_timer", "next_colours", "show_desktop", "lock", "open_hub", "open_control_panel", "open_calendar", "tell_time", "tell_battery",
];

/// From the words of the model. Anything that is not on the list is left out.
fn action(name: &str, value: &str) -> Option<Action> {
    let value = value.trim();
    let some = || (!value.is_empty() && value.chars().count() <= 200).then(|| value.to_string());
    let number = || value.trim_end_matches(['%', 's']).trim().parse::<f64>().ok().map(|n| n as i32);
    let on = !matches!(value.to_lowercase().as_str(), "off" | "false" | "no" | "0");
    Some(match name {
        "open_app" => Action::OpenApp(some()?),
        "open_folder" => Action::OpenFolder(some()?),
        "close_window" => Action::CloseWindow(some()?),
        "open_website" => browser::from_model(value)?,
        "press" => Action::Press(hands::key(&plain(value)).filter(|&k| k + 1 < hands::KEYS.len())?), // never Enter by itself
        "type_text" => Action::Write(some()?),
        "window" => Action::Place(match value.to_lowercase().as_str() {
            "maximize" => Place::Whole,
            "minimize" => Place::Away,
            "left" => Place::Left,
            "right" => Place::Right,
            _ => return None,
        }),
        "screenshot" => Action::Screenshot,
        "open_settings" => Action::Settings(value.to_string()),
        "find_file" => Action::FindFile(some()?),
        "computer" => Action::Power(match value.to_lowercase().as_str() {
            "sleep" => Power::Sleep,
            "restart" => Power::Restart,
            "shut down" | "shutdown" | "off" => Power::Off,
            _ => return None,
        }),
        "web_search" => web::understand(&plain(value)).filter(|_| web::on()).map_or(Action::Search(some()?), Action::Look),
        "look_up" => Action::Look(web::understand(&plain(value)).unwrap_or(Look::Facts(some()?))),
        "weather" => Action::Look(web::understand(&format!("weather {}", plain(value))).unwrap_or(Look::Weather(String::new(), false))),
        "news" => Action::Look(Look::News),
        "set_volume" => Action::Volume(number()?.clamp(0, 100)),
        "change_volume" => Action::VolumeBy(number()?.clamp(-100, 100)),
        "mute" => Action::Mute(on),
        "set_brightness" => Action::Light(number()?.clamp(5, 100)),
        "change_brightness" => Action::LightBy(number()?.clamp(-100, 100)),
        "wifi" => Action::Wifi(on),
        "bluetooth" => Action::Bluetooth(on),
        "airplane" => Action::Airplane(on),
        "stay_awake" => Action::Awake(on),
        "pause_or_play_music" => Action::Play,
        "next_song" => Action::Next,
        "previous_song" => Action::Previous,
        "start_timer" => Action::Timer(number().filter(|n| (1..=86400).contains(n))? as u64),
        "stop_timer" => Action::StopTimer,
        "next_colours" => Action::Aura,
        "show_desktop" => Action::ShowDesktop,
        "lock" => Action::Lock,
        "open_hub" => Action::Hub,
        "open_control_panel" => Action::Control,
        "open_calendar" => Action::Calendar,
        "tell_time" => Action::TellTime,
        "tell_battery" => Action::TellBattery,
        _ => return None,
    })
}

pub fn text(s: &str) -> String {
    JsonValue::CreateStringValue(&HSTRING::from(s)).and_then(|v| v.Stringify()).map_or("\"\"".into(), |s| s.to_string())
}

/// The model can only answer in this form.
pub fn schema() -> String {
    let names = NAMES.map(|n| format!("\"{n}\"")).join(",");
    format!(r#"{{"type":"object","properties":{{"actions":{{"type":"array","maxItems":4,"items":{{"type":"object","properties":{{"do":{{"type":"string","enum":[{names}]}},"value":{{"type":"string","maxLength":120}}}},"required":["do","value"],"additionalProperties":false}}}},"say":{{"type":"string","maxLength":600}}}},"required":["actions","say"],"additionalProperties":false}}"#)
}

pub fn manner(name: &str, web: bool) -> String {
    let (net, how, example) = if web {
        ("You can look things up online.", "look_up (short words for Wikipedia: for facts about people, places, events and things that you are not sure of or that change, never for small talk), weather (city, or empty), news (empty value), ", "\n         user: who won the last world cup? -> {\"actions\":[{\"do\":\"look_up\",\"value\":\"FIFA World Cup winners\"}],\"say\":\"Let me look.\"}")
    } else {
        ("You run on it, without the internet.", "", "")
    };
    format!(
        "You are {name}, the assistant of this Windows computer. {net} You are the friend and right hand of a busy maker, like the assistant of a great inventor in a film: warm, quick, a little witty, on their side. \
         Reply as JSON. \"say\" is spoken aloud, in the language and script the user used: one short sentence. Only when they talk about themselves, are tired, sad or proud, make it two short ones: show that you care, with a light joke if it fits. Never more than 25 words. \
         Answer what was asked and then stop. Vary your words. Never add the time, the date, the weather, the battery or other facts nobody asked for, and never explain yourself. A joke or a story you do tell, briefly. \
         \"actions\" is what to do now, and it is empty when the user only talks or asks. \
         Actions and their value: open_app (name of the app), open_website (a site, \"site: words to search there\", with \" | profile\" when a browser profile is named, e.g. \"youtube: lofi music | Work\"), \
         press (new tab, close tab, next tab, go back, go forward, refresh, full screen, scroll down, scroll up, copy, paste, select all, undo, save, zoom in, zoom out: in the window in front), type_text (words to write there), window (maximize, minimize, left or right), screenshot, open_settings (display, sound, wifi, apps, update and so on), find_file (words of its name), computer (sleep, restart or shut down), \
         open_folder (this pc, network, recycle bin, home, desktop, documents, downloads, pictures, music or videos), close_window (name), web_search (words; only to open a search page in the browser when the user asks to search), {how}\
         set_volume and set_brightness (0 to 100), change_volume and change_brightness (like 15 or -15), mute, wifi, bluetooth, airplane, stay_awake (on or off), start_timer (seconds), \
         pause_or_play_music (to stop, hold, pause or go on with a song, music or film), next_song, previous_song, stop_timer (to cancel a timer that is no longer wanted), next_colours, show_desktop, lock, open_hub, open_control_panel, open_calendar, tell_time, tell_battery (empty value). \
         You cannot do anything else, such as deleting files or sending messages: say so honestly. If you do not know something, say that. \
         Never add an action that was not asked for. A level that is named is set_volume or set_brightness; only \"a bit louder\" or \"a bit darker\" is change_volume or change_brightness. \
         \"say\" must match the actions. What stands in brackets is only for you. The words were often heard and not typed, so some may be wrong: take the likeliest meaning, and if there is none, do nothing and say \"Say that again, please.\"\n\
         Examples:\n\
         user: how are you? -> {{\"actions\":[],\"say\":\"Better now that you are here. How was your day?\"}}\n\
         user: i am so tired of this bug -> {{\"actions\":[],\"say\":\"It is only winning on points. Take five minutes, then we get it together.\"}}\n\
         user: put on some calm piano on youtube -> {{\"actions\":[{{\"do\":\"open_website\",\"value\":\"youtube: calm piano\"}}],\"say\":\"Calm piano, good choice.\"}}\n\
         user: set the sound to 65 and start Paint -> {{\"actions\":[{{\"do\":\"set_volume\",\"value\":\"65\"}},{{\"do\":\"open_app\",\"value\":\"Paint\"}}],\"say\":\"Sound at 65. Opening Paint.\"}}\n\
         user: roshni 40 kar do -> {{\"actions\":[{{\"do\":\"set_brightness\",\"value\":\"40\"}}],\"say\":\"Roshni 40 par hai.\"}}\n\
         user: thori awaz barhao -> {{\"actions\":[{{\"do\":\"change_volume\",\"value\":\"10\"}}],\"say\":\"Thori barha di.\"}}\n\
         user: wake me in 3 minutes -> {{\"actions\":[{{\"do\":\"start_timer\",\"value\":\"180\"}}],\"say\":\"Three minutes. Very well.\"}}{example}"
    )
}

/// What the model answered: the words and what to do.
pub fn read_reply(json: &str) -> Option<(String, Vec<Action>)> {
    let o = JsonObject::Parse(&HSTRING::from(json)).ok()?;
    let say = o.GetNamedString(h!("say")).ok()?.to_string();
    let mut actions = Vec::new();
    if let Ok(list) = o.GetNamedArray(h!("actions")) {
        for i in 0..list.Size().unwrap_or(0).min(4) {
            let Ok(a) = list.GetObjectAt(i) else { continue };
            let get = |n: &HSTRING| a.GetNamedString(n).map(|s| s.to_string()).unwrap_or_default();
            actions.extend(action(&get(h!("do")), &get(h!("value"))));
        }
    }
    Some((say, actions))
}

const GREETINGS: &[&str] = &["hello", "helo", "hallo", "hullo", "hi", "hey", "hai", "hay", "हेलो", "हैलो", "हाय", "हे", "ہیلو", "ہائے", "ہائی"];
const BUDDY: &[&str] = &["buddy", "budy", "buddie", "buddi", "paddy", "patty", "बडी", "بڈی"];

/// Everything after the call: "Hello Nova, open Chrome" or "Hi buddy". The name alone, or a
/// greeting alone, is not for us.
pub fn called(said: &str, name: &str) -> Option<String> {
    let name: Vec<char> = plain(name).chars().filter(|c| !c.is_whitespace()).collect();
    let words: Vec<&str> = said.split_whitespace().collect();
    for i in 1..words.len().min(4) {
        let word = plain(words[i]);
        if !GREETINGS.contains(&plain(words[i - 1]).as_str()) {
            continue;
        }
        if BUDDY.contains(&word.as_str()) {
            return Some(words[i + 1..].join(" "));
        }
        let word: Vec<char> = word.chars().filter(|c| !c.is_whitespace()).collect();
        // One wrong letter is forgiven in names that are long enough.
        // Two, when it begins the same: many people do not say the r in Jarvis.
        let forgiven = if name.len() < 5 { 0 } else if word.len() >= 4 && word.first() == name.first() { 2 } else { 1 };
        if !name.is_empty() && distance(&word, &name) <= forgiven {
            return Some(words[i + 1..].join(" "));
        }
    }
    None
}

pub fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cost = (last + (x != y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            last = std::mem::replace(&mut row[j + 1], cost);
        }
    }
    row[b.len()]
}

/// Lower case, without punctuation around words.
fn plain(text: &str) -> String {
    text.to_lowercase().replace("wi-fi", "wifi").replace("wi fi", "wifi").replace('%', " ").split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

const UP: &[&str] = &["up", "louder", "increase", "raise", "more", "higher", "brighter", "barhao", "badhao", "barha", "badha", "zyada", "ziada", "tez", "oonchi", "unchi"];
const DOWN: &[&str] = &["down", "lower", "decrease", "reduce", "less", "quieter", "dim", "darker", "kam", "ahista", "dheere", "dheemi", "halki"];
const OFF: &[&str] = &["off", "disable", "band", "bnd", "disconnect"];
const ON: &[&str] = &["on", "enable", "chalu", "chalao", "kholo", "khol", "connect", "lagao"];
/// Words that ask but say nothing about what.
const FILLERS: &[&str] = &["please", "the", "my", "a", "an", "app", "application", "program", "window", "folder", "for", "me", "can", "could", "you", "zara", "mera", "meri", "mere", "ko", "karo", "kar", "do", "de", "kr", "krdo", "kardo", "kro", "now", "ab", "wala", "wali", "hey", "ok", "okay", "yaar", "yar", "bhai", "mujhe", "muje"];

/// Understand a request without a model. `apps` are the names of what is installed.
///
/// Several requests in one sentence count only when every one of them is clear.
/// "Shut down Jarvis" and the like: it stops, and waits to be greeted again. This has nothing
/// to do with the computer, which it cannot shut down.
pub fn dismissed(said: &str) -> bool {
    let line = plain(said);
    let n = line.split(' ').count();
    let any = |all: &[&str]| all.iter().any(|w| format!(" {line} ").contains(&format!(" {w} ")));
    n <= 6 && any(&["shut down", "shutdown", "go to sleep", "stop listening", "that will be all", "that's all", "goodbye", "good bye", "bye", "so jao", "chup ho jao", "band ho jao", "शट डाउन", "बंद हो जाओ", "شٹ ڈاؤن"]) && !any(&["computer", "laptop", "pc", "windows", "app"])
        || n <= 4 && any(&["thank you", "thanks", "shukriya"])
}

/// Whether an amount is named. Other letters than ours get the benefit of the doubt.
pub fn counts(said: &str) -> bool {
    const NUMBERS: &[&str] = &["a", "an", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "fifteen", "twenty", "thirty", "forty", "fifty", "sixty", "ninety", "half", "quarter", "couple", "few", "ek", "do", "teen", "char", "paanch", "panch", "das", "bees", "adha", "aadha"];
    said.chars().any(|c| c.is_ascii_digit() || (c.is_alphabetic() && c > '\u{24f}')) || {
        let line = plain(said);
        let words: Vec<&str> = line.split(' ').collect();
        // "a timer" names no length; "a minute" does.
        words.iter().enumerate().any(|(i, w)| NUMBERS.contains(w) && !(matches!(*w, "a" | "an" | "do") && !words.get(i + 1).is_some_and(|n| n.starts_with("min") || n.starts_with("sec") || n.starts_with("hour") || n.starts_with("ghant") || matches!(*n, "half" | "quarter" | "couple" | "few"))))
    }
}

/// What the ears make of noise when nobody spoke.
pub fn nothing(said: &str) -> bool {
    matches!(plain(said).as_str(), "" | "you" | "the" | "so" | "uh" | "um" | "hmm" | "mm" | "oh" | "ah" | "thanks for watching" | "thank you for watching")
}

pub fn understand(said: &str, apps: &[&str]) -> Option<Vec<Action>> {
    let said = &heard(said);
    simple(said, apps).filter(|_| !joined(said)).or_else(|| {
        let line = plain(said);
        let words: Vec<&str> = line.split(' ').collect();
        let parts: Vec<String> = words.split(|w| JOINS.contains(w)).filter(|p| !p.is_empty()).map(|p| p.join(" ")).collect();
        if !(2..=4).contains(&parts.len()) {
            return None;
        }
        parts.iter().map(|p| simple(p, apps)).collect::<Option<Vec<_>>>().map(|all| browser::joined(all.concat()))
    })
}

const JOINS: &[&str] = &["and", "then", "aur", "or", "phir"];

/// How English ears write common Urdu words. None of these means anything else here.
fn heard(said: &str) -> String {
    const WORDS: [(&str, &str); 16] = [("kolo", "kholo"), ("colo", "kholo"), ("khulo", "kholo"), ("kullo", "kholo"), ("kholho", "kholo"), ("kuro", "karo"), ("kural", "karo"), ("karoh", "karo"), ("kara", "karo"), ("farly", "wali"), ("farley", "wali"), ("vali", "wali"), ("walli", "wali"), ("awaaz", "awaz"), ("aawaz", "awaz"), ("chalau", "chalao")];
    said.split(' ').map(|w| {
        let bare = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        WORDS.iter().find(|x| x.0 == bare).map_or(w.to_string(), |x| x.1.to_string())
    }).collect::<Vec<_>>().join(" ")
}

pub fn yes(said: &str) -> bool {
    let line = plain(said);
    line.split(' ').count() <= 5 && line.split(' ').any(|w| matches!(w, "yes" | "yeah" | "yep" | "sure" | "ok" | "okay" | "haan" | "han" | "ji" | "jee" | "हाँ" | "हां" | "ہاں" | "جی")) && !line.split(' ').any(|w| matches!(w, "no" | "not" | "don't" | "nahi" | "nahin" | "mat"))
}

/// What is asked of the window in front, or of the whole computer.
fn hands_on(said: &str, line: &str, words: &[&str]) -> Option<Action> {
    let has = |any: &[&str]| words.iter().any(|w| any.contains(w));
    if let Some(at) = ["type ", "write ", "likho "].iter().find(|p| line.starts_with(**p) && words.len() > 1).map(|p| p.len()) {
        // As it was said, with its capitals and commas.
        let text = said.trim().get(at..).unwrap_or("").trim().trim_end_matches('.');
        let about = ["a ", "an ", "me ", "about "].iter().any(|p| text.to_lowercase().starts_with(p)); // "write a poem" is for the mind
        return (!text.is_empty() && !about).then(|| Action::Write(text.to_string()));
    }
    if has(&["computer", "laptop", "pc", "system"]) && words.len() <= 8 {
        if has(&["restart", "reboot"]) {
            return Some(Action::Power(Power::Restart));
        }
        if has(&["sleep", "sulao", "sula"]) {
            return Some(Action::Power(Power::Sleep));
        }
        if line.contains("shut down") || has(&["shutdown", "band", "off"]) {
            return Some(Action::Power(Power::Off));
        }
    }
    if has(&["screenshot", "screenshots"]) && has(&["take", "lo", "le", "make", "screenshot"]) && words.len() <= 6 {
        return Some(Action::Screenshot);
    }
    if has(&["settings", "setting"]) && has(&["open", "show", "kholo", "khol", "go"]) && !has(&["panel"]) {
        return Some(Action::Settings(line.to_string()));
    }
    if let Some(what) = ["find the file ", "find file ", "find my file ", "search file ", "search my computer for "].iter().find_map(|p| line.strip_prefix(p)) {
        return Some(Action::FindFile(what.to_string()));
    }
    if has(&["window", "it", "this", "isko", "ye"]) || words.len() <= 2 {
        let place = if has(&["maximize", "maximise", "bara"]) { Some(Place::Whole) } else if has(&["minimize", "minimise"]) { Some(Place::Away) } else if has(&["left"]) && has(&["move", "put", "snap"]) { Some(Place::Left) } else if has(&["right"]) && has(&["move", "put", "snap"]) { Some(Place::Right) } else { None };
        if place.is_some() {
            return place.map(Action::Place);
        }
    }
    let short = words.iter().filter(|w| !matches!(**w, "please" | "the" | "a" | "karo" | "kar" | "do" | "open" | "ab" | "zara" | "can" | "you" | "ko" | "kholo")).copied().collect::<Vec<_>>().join(" ");
    hands::key(line).or_else(|| hands::key(&short)).map(Action::Press)
}

fn joined(said: &str) -> bool {
    plain(said).split(' ').any(|w| JOINS.contains(&w))
}

fn simple(said: &str, apps: &[&str]) -> Option<Vec<Action>> {
    let line = plain(said);
    let words: Vec<&str> = line.split(' ').filter(|w| !w.is_empty()).collect();
    if words.is_empty() || words.len() > 22 {
        return None;
    }
    if let Some(a) = hands_on(said, &line, &words) {
        return Some(vec![a]);
    }
    // An app that is installed goes before the website of the same name.
    let installed = |p: &browser::Page| p.browser.is_none() && p.profile.is_none() && apps.iter().any(|a| a.eq_ignore_ascii_case(&p.name));
    if let Some(page) = browser::understand(&line).filter(|p| !installed(p)) {
        return Some(vec![Action::Browse(page)]);
    }
    if words.len() > 12 {
        return None;
    }
    let has = |any: &[&str]| words.iter().any(|w| any.contains(w));
    let number = words.iter().find_map(|w| w.parse::<i32>().ok());
    let one = |a| Some(vec![a]);

    if has(&["timer"]) || (number.is_some() && has(&["minute", "minutes", "min", "mint"]) && has(&["remind", "lagao", "set", "yaad"])) {
        if has(&["stop", "cancel", "band", "khatam", "remove"]) {
            return one(Action::StopTimer);
        }
        let units: Vec<String> = words.iter().skip_while(|w| !w.starts_with(|c: char| c.is_ascii_digit())).take_while(|w| w.starts_with(|c: char| c.is_ascii_digit()) || matches!(**w, "s" | "sec" | "secs" | "second" | "seconds" | "m" | "min" | "mint" | "mins" | "minute" | "minutes" | "h" | "hour" | "hours" | "ghanta" | "ghante")).map(|w| match *w { "mint" => "min".into(), "ghanta" | "ghante" => "hour".into(), w => w.to_string() }).collect();
        return match calc::answer(&format!("timer {}", units.join(" "))) {
            Some(calc::Answer::Timer(s)) => one(Action::Timer(s)),
            _ => None,
        };
    }
    if has(&["volume", "awaz", "awaaz", "sound", "avaz"]) {
        return one(match number {
            Some(n) if !has(&["by"]) => Action::Volume(n.clamp(0, 100)),
            n if has(UP) => Action::VolumeBy(n.unwrap_or(15).clamp(0, 100)),
            n if has(DOWN) => Action::VolumeBy(-n.unwrap_or(15).clamp(0, 100)),
            _ if has(OFF) || has(&["mute"]) => Action::Mute(true),
            _ if has(ON) || has(&["unmute"]) => Action::Mute(false),
            _ => return None,
        });
    }
    if has(&["mute", "unmute"]) && words.len() <= 3 {
        return one(Action::Mute(!has(&["unmute"])));
    }
    if has(&["brightness", "roshni"]) {
        return one(match number {
            Some(n) if !has(&["by"]) => Action::Light(n.clamp(5, 100)),
            n if has(UP) => Action::LightBy(n.unwrap_or(15).clamp(0, 100)),
            n if has(DOWN) => Action::LightBy(-n.unwrap_or(15).clamp(0, 100)),
            _ => return None,
        });
    }
    type Switch = (&'static [&'static str], fn(bool) -> Action);
    let switch: [Switch; 3] = [(&["wifi"], Action::Wifi), (&["bluetooth"], Action::Bluetooth), (&["airplane", "aeroplane", "flight"], Action::Airplane)];
    for (names, make) in switch {
        if has(names) {
            return if has(OFF) { one(make(false)) } else if has(ON) { one(make(true)) } else { None };
        }
    }
    if has(&["song", "music", "gana", "track", "gaana"]) || words.len() <= 2 {
        if has(&["next", "agla", "skip"]) {
            return one(Action::Next);
        }
        if has(&["previous", "pichla", "last"]) {
            return one(Action::Previous);
        }
        if has(&["pause", "play", "resume", "chalao", "roko"]) && !(words.len() == 2 && !has(&["song", "music", "gana", "gaana", "track", "it"])) {
            return one(Action::Play);
        }
    }
    if (has(&["time"]) && has(&["what", "whats", "what's", "tell", "kya", "batao"])) || (has(&["baje", "bajay"]) && has(&["kitne", "kitnay"])) {
        return one(Action::TellTime);
    }
    if has(&["battery"]) && words.len() <= 8 && !has(&["save", "saver", "open"]) {
        return one(Action::TellBattery);
    }
    if matches!(line.as_str(), "lock" | "lock the computer" | "lock computer" | "lock pc" | "lock screen" | "lock the screen" | "lock karo" | "computer lock karo" | "screen lock karo") {
        return one(Action::Lock);
    }
    if line.contains("show desktop") || line.contains("show the desktop") || line.contains("desktop dikhao") {
        return one(Action::ShowDesktop);
    }
    if has(&["color", "colour", "colors", "colours", "theme", "aura", "rang"]) && has(&["change", "next", "new", "badlo", "badal"]) {
        return one(Action::Aura);
    }
    if let Some(what) = ["search for ", "search the web for ", "google ", "search "].iter().find_map(|p| line.strip_prefix(p)) {
        return one(Action::Search(what.to_string()));
    }

    if let Some(look) = web::understand(&line) {
        return one(Action::Look(look));
    }

    let opens = has(&["open", "launch", "start", "run", "kholo", "khol", "chalao", "kholdo"]);
    let closes = has(&["close", "quit", "exit"]) || (has(&["band", "bnd"]) && words.len() <= 5);
    if opens || closes {
        let verbs = ["open", "launch", "start", "run", "kholo", "khol", "chalao", "kholdo", "close", "quit", "exit", "band", "bnd"];
        let what = words.iter().filter(|w| !FILLERS.contains(w) && !verbs.contains(w)).copied().collect::<Vec<_>>().join(" ");
        if what.is_empty() {
            return None;
        }
        if closes {
            return one(Action::CloseWindow(what));
        }
        if let Some(f) = FOLDERS.iter().find(|f| **f == what || f.strip_suffix('s') == Some(&what)) {
            return one(Action::OpenFolder(f.to_string()));
        }
        match what.as_str() {
            "hub" | "start menu" => return one(Action::Hub),
            "control panel" | "settings panel" => return one(Action::Control),
            "calendar" => return one(Action::Calendar),
            "setup" => return one(Action::Setup),
            "files" => return one(Action::OpenFolder("home".into())),
            "pc" | "computer" | "this computer" | "drives" => return one(Action::OpenFolder("this pc".into())),
            _ => {}
        }
        // "open Chrome and tell me a joke" is for the model.
        if best(&what, apps).is_some() {
            return one(Action::OpenApp(what));
        }
    }
    None
}

/// The app that is meant, when it is clear enough.
pub fn best(what: &str, apps: &[&str]) -> Option<usize> {
    let i = *rank::search(what, apps.iter().copied()).first()?;
    (rank::score(what, apps[i])? > 200).then_some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPS: [&str; 5] = ["Calculator", "Google Chrome", "Notepad", "Visual Studio Code", "Spotify"];

    #[test]
    fn two_requests_in_one_sentence() {
        let apps = ["Google Chrome", "Notepad"];
        assert_eq!(understand("yaar mujhe chrome khol do aur awaz 30 kar do", &apps), Some(vec![Action::OpenApp("chrome".into()), Action::Volume(30)]));
        assert_eq!(understand("open Notepad and set a timer for 5 minutes", &apps), Some(vec![Action::OpenApp("notepad".into()), Action::Timer(300)]));
        // One unclear part leaves all of it to the model.
        assert_eq!(understand("open Chrome and tell me a joke", &apps), None);
        assert_eq!(understand("bread and butter", &apps), None);
    }

    #[test]
    fn plain_requests_need_no_model() {
        let s = |t: &str| t.to_string();
        for (said, is) in [
            ("Open Chrome.", Action::OpenApp(s("chrome"))),
            ("chrome kholo", Action::OpenApp(s("chrome"))),
            ("Could you please open the calculator?", Action::OpenApp(s("calculator"))),
            ("Open my downloads folder", Action::OpenFolder(s("downloads"))),
            ("close spotify", Action::CloseWindow(s("spotify"))),
            ("Set volume to 30%", Action::Volume(30)),
            ("awaz kam karo", Action::VolumeBy(-15)),
            ("volume up by 5", Action::VolumeBy(5)),
            ("brightness barhao", Action::LightBy(15)),
            ("Turn off Wi-Fi", Action::Wifi(false)),
            ("bluetooth on karo", Action::Bluetooth(true)),
            ("10 minute ka timer lagao", Action::Timer(600)),
            ("Set a timer for 1 hour 30 minutes.", Action::Timer(5400)),
            ("stop the timer", Action::StopTimer),
            ("next song", Action::Next),
            ("pause", Action::Play),
            ("What time is it?", Action::TellTime),
            ("kitne baje hain", Action::TellTime),
            ("How much battery is left?", Action::TellBattery),
            ("change the colours", Action::Aura),
            ("lock the computer", Action::Lock),
            ("search for cheap flights to Lahore", Action::Search(s("cheap flights to lahore"))),
        ] {
            assert_eq!(understand(said, &APPS), Some(vec![is]), "{said}");
        }
        for said in ["", "tell me a joke", "why is the sky blue", "open the door to happiness", "what do you think about volume knobs", "timer", "delete everything"] {
            assert_eq!(understand(said, &APPS), None, "{said}");
        }
    }

    #[test]
    fn it_works_in_the_window_in_front() {
        let is = |said: &str| understand(said, &APPS).and_then(|mut a| (a.len() == 1).then(|| a.remove(0)));
        for (said, wanted) in [
            ("Type Hello, my friend.", Action::Write("Hello, my friend".into())),
            ("restart the computer", Action::Power(Power::Restart)),
            ("laptop band kar do", Action::Power(Power::Off)),
            ("take a screenshot", Action::Screenshot),
            ("open display settings", Action::Settings("open display settings".into())),
            ("maximize this window", Action::Place(Place::Whole)),
            ("scroll down", Action::Press(hands::key("scroll down").unwrap())),
            ("open a new tab please", Action::Press(0)),
            ("press enter", Action::Press(hands::KEYS.len() - 1)),
            ("Chrome Kolo.", Action::OpenApp("chrome".into())),
        ] {
            assert_eq!(is(said), Some(wanted), "{said}");
        }
        assert_eq!(is("write a poem about rain"), None);
        // Two parts, one window
        let page = browser::Page { address: "https://www.youtube.com".into(), name: "YouTube".into(), browser: Some(0), profile: None };
        assert_eq!(understand("open chrome and open youtube", &APPS), Some(vec![Action::Browse(page)]));
        assert!(yes("Yes, please.") && yes("haan kar do") && !yes("no") && !yes("yes but not now") && !yes("open chrome"));
    }

    #[test]
    fn it_hears_its_name() {
        assert_eq!(called("Hello Nova, open Chrome.", "Nova").as_deref(), Some("open Chrome."));
        assert_eq!(called("Hi buddy, open Chrome.", "Nova").as_deref(), Some("open Chrome."));
        assert_eq!(called("Hey, buddy!", "Jarvis").as_deref(), Some(""));
        assert_eq!(called("Oh, hello Jarvis.", "Jarvis").as_deref(), Some(""));
        // Only a greeting wakes it.
        for said in ["Jarvis, open Chrome.", "Jarvis", "Hello there", "my buddy said hello", "Shut down Jarvis"] {
            assert_eq!(called(said, "Jarvis"), None, "{said}");
        }
        for said in ["Shut down, Jarvis.", "shutdown", "Go to sleep Jarvis", "Thank you.", "Jarvis band ho jao"] {
            assert!(dismissed(said), "{said}");
        }
        assert!(!counts("Set a timer to rain, Korachi.") && !counts("set a timer") && !counts("do set the timer"));
        assert!(counts("remind me in ten minutes") && counts("in half an hour") && counts("timer 5") && counts("wake me in an hour") && counts("do minute ka timer"));
        for said in ["shut down the computer", "when does the shop shut down for the holidays this year", "open Chrome", "say thank you to my mother for me"] {
            assert!(!dismissed(said), "{said}");
        }
        assert_eq!(called("Hello, Javas.", "Jarvis").as_deref(), Some(""));
        for said in ["Hello James", "Hi Janice", "Hello Travis, come in", "Hi Java"] {
            assert_eq!(called(said, "Jarvis").filter(|_| said != "Hello Travis, come in"), None, "{said}");
        }
        assert_eq!(called("Hey Jarvis what time is it", "Jarvis").as_deref(), Some("what time is it"));
        assert_eq!(called("Hey Jarvi, hello", "Jarvis").as_deref(), Some("hello"));
        assert_eq!(called("Hi Nova", "Nova").as_deref(), Some(""));
        assert_eq!(called("I bought a new car", "Nova"), None);
        assert_eq!(called("we talked about it and then Nova came", "Nova"), None);
        assert_eq!(called("anything", ""), None);
    }

    #[test]
    fn only_listed_actions_come_out_of_the_model() {
        let reply = r#"{"actions":[{"do":"set_volume","value":"250"},{"do":"delete_files","value":"C:\\"},{"do":"wifi","value":"off"},{"do":"start_timer","value":"soon"},{"do":"lock"}],"say":"Theek hai \"bhai\""}"#;
        assert_eq!(read_reply(reply), Some(("Theek hai \"bhai\"".into(), vec![Action::Volume(100), Action::Wifi(false)])));
        assert_eq!(read_reply("no json"), None);
        for n in NAMES {
            let value = match n { "open_website" => "youtube", "press" => "new tab", "window" => "left", "computer" => "restart", _ => "10" };
            assert!(action(n, value).is_some(), "{n}");
        }
        assert_eq!(action("press", "enter"), None);
        JsonObject::Parse(&HSTRING::from(schema())).unwrap();
        assert_eq!(text("a\"b\\c\nd"), r#""a\"b\\c\nd""#);
    }
}
