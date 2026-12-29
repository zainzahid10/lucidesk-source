//! Websites, and the browsers with their profiles: "open YouTube in Chrome", "Chrome mein
//! Work wali profile kholo". Only names of profiles are read, never what is in them.
use crate::command::Action;
use std::{path::PathBuf, sync::Mutex};
use windows::{core::*, Data::Json::JsonObject, Win32::System::Registry::*};

/// Its name, its program, and where it keeps its profiles.
const BROWSERS: [(&str, &str, &str); 3] = [("Chrome", "chrome.exe", r"Google\Chrome\User Data"), ("Edge", "msedge.exe", r"Microsoft\Edge\User Data"), ("Brave", "brave.exe", r"BraveSoftware\Brave-Browser\User Data")];

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Page {
    /// Empty: only the browser.
    pub address: String,
    /// What to call it
    pub name: String,
    pub browser: Option<usize>,
    /// As it was heard; `open` finds the one that is meant.
    pub profile: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Profile {
    browser: usize,
    folder: String,
    name: String,
}

pub static PROFILES: Mutex<Vec<Profile>> = Mutex::new(Vec::new());

/// Read the names again: somebody may have made a new one.
pub fn look() {
    let mut all = Vec::new();
    for (browser, (_, _, folder)) in BROWSERS.iter().enumerate() {
        let state = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join(folder).join("Local State"));
        let Some(text) = state.and_then(|p| std::fs::read_to_string(p).ok()) else { continue };
        all.extend(names_in(&text).into_iter().map(|(folder, name)| Profile { browser, folder, name }));
    }
    *PROFILES.lock().unwrap() = all;
}

fn names_in(state: &str) -> Vec<(String, String)> {
    let read = || -> Result<Vec<(String, String)>> {
        let all = JsonObject::Parse(&HSTRING::from(state))?.GetNamedObject(h!("profile"))?.GetNamedObject(h!("info_cache"))?;
        let mut names = Vec::new();
        for one in &all {
            names.push((one.Key()?.to_string(), one.Value()?.GetObject()?.GetNamedString(h!("name"))?.to_string()));
        }
        names.sort();
        Ok(names)
    };
    read().unwrap_or_default()
}

/// For the ears and the mind, which cannot guess such names.
pub fn known() -> Vec<String> {
    let mut all: Vec<String> = PROFILES.lock().unwrap().iter().map(|p| p.name.clone()).collect();
    all.sort_by_key(|n| n.to_lowercase());
    all.dedup_by_key(|n| n.to_lowercase());
    all
}

/// Its names, its address, and the address of its search.
const SITES: [(&[&str], &str, &str, &str); 30] = [
    (&["youtube", "you tube", "utube"], "YouTube", "https://www.youtube.com", "https://www.youtube.com/results?search_query="),
    (&["gmail", "g mail", "google mail"], "Gmail", "https://mail.google.com", "https://mail.google.com/mail/u/0/#search/"),
    (&["google maps", "maps"], "Google Maps", "https://www.google.com/maps", "https://www.google.com/maps/search/"),
    (&["google drive", "drive"], "Google Drive", "https://drive.google.com", "https://drive.google.com/drive/search?q="),
    (&["google docs", "docs"], "Google Docs", "https://docs.google.com/document", ""),
    (&["google sheets", "sheets"], "Google Sheets", "https://docs.google.com/spreadsheets", ""),
    (&["google translate", "translate"], "Google Translate", "https://translate.google.com", "https://translate.google.com/?text="),
    (&["google"], "Google", "https://www.google.com", "https://www.google.com/search?q="),
    (&["facebook", "face book"], "Facebook", "https://www.facebook.com", "https://www.facebook.com/search/top?q="),
    (&["instagram", "insta"], "Instagram", "https://www.instagram.com", ""),
    (&["whatsapp", "whats app", "what's app"], "WhatsApp", "https://web.whatsapp.com", ""),
    (&["linkedin", "linked in"], "LinkedIn", "https://www.linkedin.com", "https://www.linkedin.com/search/results/all/?keywords="),
    (&["github", "git hub"], "GitHub", "https://github.com", "https://github.com/search?q="),
    (&["chatgpt", "chat gpt"], "ChatGPT", "https://chatgpt.com", "https://chatgpt.com/?q="),
    (&["claude"], "Claude", "https://claude.ai", ""),
    (&["gemini"], "Gemini", "https://gemini.google.com", ""),
    (&["netflix"], "Netflix", "https://www.netflix.com", "https://www.netflix.com/search?q="),
    (&["twitter", "x.com"], "X", "https://x.com", "https://x.com/search?q="),
    (&["reddit"], "Reddit", "https://www.reddit.com", "https://www.reddit.com/search/?q="),
    (&["amazon"], "Amazon", "https://www.amazon.com", "https://www.amazon.com/s?k="),
    (&["daraz"], "Daraz", "https://www.daraz.pk", "https://www.daraz.pk/catalog/?q="),
    (&["fiverr", "fiver"], "Fiverr", "https://www.fiverr.com", "https://www.fiverr.com/search/gigs?query="),
    (&["upwork"], "Upwork", "https://www.upwork.com", "https://www.upwork.com/nx/search/jobs/?q="),
    (&["stack overflow", "stackoverflow"], "Stack Overflow", "https://stackoverflow.com", "https://stackoverflow.com/search?q="),
    (&["wikipedia"], "Wikipedia", "https://www.wikipedia.org", "https://en.wikipedia.org/w/index.php?search="),
    (&["canva"], "Canva", "https://www.canva.com", ""),
    (&["tiktok", "tik tok"], "TikTok", "https://www.tiktok.com", "https://www.tiktok.com/search?q="),
    (&["pinterest"], "Pinterest", "https://www.pinterest.com", "https://www.pinterest.com/search/pins/?q="),
    (&["figma"], "Figma", "https://www.figma.com", ""),
    (&["notion"], "Notion", "https://www.notion.so", ""),
];

const VERBS: &[&str] = &["open", "launch", "start", "run", "go", "visit", "show", "kholo", "khol", "kholdo", "kholna", "chalao", "chala", "lagao", "laga", "play", "search", "find", "look", "dhondo", "dhoondo", "switch", "use"];
const GLUE: &[&str] = &[
    "please", "the", "my", "a", "an", "for", "me", "can", "could", "you", "would", "in", "on", "to", "with", "using", "into", "at", "of", "from", "and", "then", "up", "it", "that", "this", "is", "called", "named", "new", "tab", "window", "app", "website", "site", "page", "profile", "profiles", "account", "browser", "video", "videos", "zara", "mera", "meri", "mere", "ko", "karo", "karke", "krke", "kar", "karna",
    "do", "de", "dena", "kr", "krdo", "kardo", "kro", "now", "ab", "wala", "wali", "wale", "jo", "hai", "hain", "woh", "wo", "vo", "use", "ki", "ka", "ke", "mein", "main", "mai", "may", "wise", "par", "pe", "pr", "se", "aur", "yaar", "yar", "bhai", "mujhe", "muje", "ok", "okay", "hey", "just", "some", "koi", "ek",
];

/// Take the words of `what` out of the line, when they stand there.
fn take(line: &mut String, what: &str) -> bool {
    let all = format!(" {line} ");
    let Some(at) = all.find(&format!(" {what} ")) else { return false };
    *line = format!("{} {}", &all[..at], &all[at + what.len() + 2..]).split_whitespace().collect::<Vec<_>>().join(" ");
    true
}

fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    crate::command::distance(&a, &b)
}

/// The profile that is meant, also when a few letters were misheard.
fn meant<'a>(what: &str, all: &'a [Profile], browser: Option<usize>) -> Option<&'a Profile> {
    let close = |t: &str| t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    // Any words in a row may be the name; what stands around it was something else, or noise.
    let words: Vec<&str> = what.split_whitespace().collect();
    let spans: Vec<String> = (0..words.len()).flat_map(|a| (a + 1..=words.len()).map(move |b| (a, b))).map(|(a, b)| close(&words[a..b].concat())).filter(|s| !s.is_empty()).collect();
    let far = |p: &&Profile| {
        let name = close(&p.name);
        spans.iter().map(|s| distance(s, &name) * 100 / name.chars().count().max(s.chars().count())).min().unwrap_or(100)
    };
    all.iter().filter(|p| browser.is_none_or(|b| p.browser == b)).min_by_key(far).filter(|p| far(p) <= 33)
}

/// "open youtube in chrome with the work profile", in any order, in English or Roman Urdu.
/// The line is in small letters, without marks around the words.
pub fn understand(line: &str) -> Option<Page> {
    let profiles = PROFILES.lock().unwrap().clone();
    read(line, &profiles)
}

fn read(line: &str, profiles: &[Profile]) -> Option<Page> {
    let words: Vec<&str> = line.split(' ').collect();
    let has = |any: &[&str]| words.iter().any(|w| any.contains(w));
    let looks = has(&["search", "find", "dhondo", "dhoondo", "play", "chalao", "lagao", "laga", "chala"]);
    if words.len() > 22 || has(&["what", "whats", "what's", "why", "who", "how", "when", "difference", "between"]) && !has(&["open", "kholo", "search"]) {
        return None;
    }
    let asks = has(VERBS);
    let mut rest = line.to_string();
    let browser = BROWSERS.iter().position(|b| take(&mut rest, &b.0.to_lowercase()));
    if browser.is_some() {
        take(&mut rest, "google"); // "Google Chrome"
    }
    let site = SITES.iter().find(|s| s.0.iter().any(|n| take(&mut rest, n)));
    let own = rest.split(' ').find(|w| w.len() > 3 && w.contains('.') && !w.contains("..") && w.chars().all(|c| c.is_ascii_alphanumeric() || ".-/".contains(c)) && w.rsplit('.').next().is_some_and(|e| e.len() > 1 && e.starts_with(|c: char| c.is_ascii_alphabetic()))).map(String::from);
    if let Some(own) = &own {
        take(&mut rest, own);
    }
    let left = rest.split(' ').filter(|w| !w.is_empty() && !GLUE.contains(w) && !VERBS.contains(w)).collect::<Vec<_>>().join(" ");
    // "Chrome may YouTube colour": the word for "open" is often misheard, but a browser and a
    // site in one short sentence can only mean one thing.
    let plainly = browser.is_some() && site.is_some() && !looks && left.split(' ').filter(|w| !w.is_empty()).count() <= 1;
    let left = if plainly { String::new() } else { left };
    if !(asks || plainly || browser.is_some() && has(&["profile"])) {
        return None;
    }
    let mut page = Page { browser, ..Default::default() };
    if has(&["profile", "account"]) {
        // What was said right before the word, or all that is left.
        page.profile = (!left.is_empty()).then(|| meant(&left, profiles, browser).map_or(left.clone(), |p| p.name.clone()));
        page.profile.as_ref()?;
    } else if browser.is_some() && !looks {
        page.profile = meant(&left, profiles, browser).map(|p| p.name.clone());
    }
    let left = if page.profile.is_some() { String::new() } else { left };
    match (site, own) {
        (Some(s), _) => {
            page.name = s.1.into();
            page.address = if left.is_empty() { s.2.into() } else if looks && !s.3.is_empty() { format!("{}{}", s.3, crate::web::escape(&left)) } else { return None };
            if !left.is_empty() {
                page.name = format!("{left} on {}", s.1);
            }
            Some(page)
        }
        (None, Some(own)) if left.is_empty() => {
            page.address = format!("https://{own}");
            page.name = own;
            Some(page)
        }
        _ => page.profile.is_some().then_some(page),
    }
}

/// From the model: "youtube", "youtube: lofi music", "example.com", each with "| profile".
pub fn from_model(value: &str) -> Option<Action> {
    let (what, profile) = value.split_once('|').unwrap_or((value, ""));
    let what = what.trim().to_lowercase();
    let what = what.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
    let (site, words) = what.split_once(": ").unwrap_or((what, ""));
    let known = SITES.iter().find(|s| s.0.contains(&site.trim_end_matches(".com").trim_end_matches('/')) || s.1.eq_ignore_ascii_case(site));
    let mut page = match known {
        Some(s) if words.is_empty() || s.3.is_empty() => Page { address: s.2.into(), name: s.1.into(), ..Default::default() },
        Some(s) => Page { address: format!("{}{}", s.3, crate::web::escape(words)), name: format!("{words} on {}", s.1), ..Default::default() },
        None => read(&format!("open {what}"), &[]).filter(|p| !p.address.is_empty()).or_else(|| (what.is_empty() && !profile.trim().is_empty()).then(Page::default))?,
    };
    page.profile = Some(profile.trim().to_string()).filter(|p| !p.is_empty());
    Some(Action::Browse(page))
}

/// The model likes to add a profile nobody named, or forgets the one that was.
pub fn honest(page: Page, said: &str) -> Page {
    fair(page, said, &PROFILES.lock().unwrap())
}

fn fair(mut page: Page, said: &str, all: &[Profile]) -> Page {
    let named = meant(said, all, None).map(|p| p.name.clone());
    let about = said.to_lowercase().contains("profile");
    page.profile = page.profile.filter(|p| meant(p, all, None).is_some_and(|m| Some(&m.name) == named.as_ref())).or(named.filter(|_| about));
    // "linkedin: work" for "LinkedIn in my Work profile"
    if let (Some(p), Some((words, site))) = (&page.profile, page.name.clone().split_once(" on ")) {
        if let Some(s) = SITES.iter().find(|s| s.1 == site).filter(|_| words.eq_ignore_ascii_case(p)) {
            (page.address, page.name) = (s.2.into(), s.1.into());
        }
    }
    page
}

/// Two parts of one sentence that mean one window: "open Chrome and go to YouTube".
pub fn joined(all: Vec<Action>) -> Vec<Action> {
    let mut out: Vec<Action> = Vec::new();
    for a in all {
        let Action::Browse(new) = &a else {
            out.push(a);
            continue;
        };
        match out.last_mut() {
            Some(Action::OpenApp(app)) if BROWSERS.iter().position(|b| app.to_lowercase().contains(&b.0.to_lowercase())).is_some_and(|b| new.browser.is_none_or(|n| n == b)) => {
                let browser = BROWSERS.iter().position(|b| app.to_lowercase().contains(&b.0.to_lowercase()));
                out.pop();
                out.push(Action::Browse(Page { browser, ..new.clone() }));
            }
            Some(Action::Browse(old)) if old.address.is_empty() && new.profile.is_none() => {
                (old.address, old.name) = (new.address.clone(), new.name.clone());
            }
            Some(Action::Browse(old)) if new.address.is_empty() && old.profile.is_none() => old.profile = new.profile.clone(),
            _ => out.push(a),
        }
    }
    out
}

fn program(browser: usize) -> Option<PathBuf> {
    let exe = BROWSERS[browser].1;
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| unsafe {
        let (mut text, mut size) = ([0u16; 512], 1024u32);
        RegGetValueW(root, &HSTRING::from(format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}")), None, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)).ok().ok()?;
        let path = PathBuf::from(String::from_utf16_lossy(&text).trim_end_matches('\0').trim_matches('"'));
        path.is_file().then_some(path)
    })
}

/// What was opened, or why not.
pub fn open(page: &Page) -> std::result::Result<String, String> {
    look();
    let all = PROFILES.lock().unwrap().clone();
    let profile = match &page.profile {
        Some(p) => Some(meant(p, &all, page.browser).ok_or_else(|| {
            let names = known();
            format!("I see no profile called {p}. I know {}.", if names.len() > 4 { format!("{} and {} more", names[..4].join(", "), names.len() - 4) } else { names.join(", ") })
        })?),
        None => None,
    };
    let browser = profile.map(|p| p.browser).or(page.browser);
    let name = match (page.name.as_str(), profile) {
        ("", Some(p)) => format!("{} in {}", p.name, BROWSERS[p.browser].0),
        (site, Some(p)) => format!("{site} for {}", p.name),
        (site, None) => site.to_string(),
    };
    let Some(browser) = browser else {
        // The browser somebody chose in Windows.
        crate::with(|s| s.jobs.send(crate::worker::Job::Open(page.address.clone())));
        return Ok(name);
    };
    let program = program(browser).ok_or_else(|| format!("{} is not on this computer.", BROWSERS[browser].0))?;
    let mut c = std::process::Command::new(program);
    if let Some(p) = profile {
        c.arg(format!("--profile-directory={}", p.folder));
    }
    if !page.address.is_empty() {
        c.arg(&page.address);
    }
    c.spawn().map(|_| name).map_err(|_| format!("{} does not start.", BROWSERS[browser].0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> Vec<Profile> {
        ["Work", "Big Team Files", "Quiet Garden", "Film Club"].iter().enumerate().map(|(i, n)| Profile { browser: 0, folder: format!("Profile {i}"), name: n.to_string() }).collect()
    }

    #[test]
    fn many_ways_to_ask_for_a_page() {
        let all = some();
        for (said, address, browser, profile) in [
            ("open youtube", "https://www.youtube.com", None, None),
            ("open youtube in chrome", "https://www.youtube.com", Some(0), None),
            ("chrome mein youtube kholo", "https://www.youtube.com", Some(0), None),
            ("chrome mein big team files wali profile open karo", "", Some(0), Some("Big Team Files")),
            ("open the big team flies profile in chrome", "", Some(0), Some("Big Team Files")),
            ("open chrome with bigteam files", "", Some(0), Some("Big Team Files")),
            ("work profile mein youtube kholo", "https://www.youtube.com", None, Some("Work")),
            ("open google chrome quiet garden", "", Some(0), Some("Quiet Garden")),
            ("search lofi music on youtube", "https://www.youtube.com/results?search_query=lofi%20music", None, None),
            ("youtube par atif aslam ke gane chalao", "https://www.youtube.com/results?search_query=atif%20aslam%20gane", None, None),
            ("chrome may youtube colour", "https://www.youtube.com", Some(0), None),
            ("chrome my big team file wali profile opencurl", "", Some(0), Some("Big Team Files")),
            ("open openai.com", "https://openai.com", None, None),
            ("open google maps", "https://www.google.com/maps", None, None),
        ] {
            let page = read(said, &all).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((page.address.as_str(), page.browser, page.profile.as_deref()), (address, browser, profile), "{said}");
        }
        for said in ["open chrome", "what is youtube", "open the door", "tell me about google", "open notepad", "i like the profile"] {
            assert_eq!(read(said, &all), None, "{said}");
        }
    }

    #[test]
    fn the_model_names_pages_too() {
        let page = |v: &str| match from_model(v) { Some(Action::Browse(p)) => (p.address, p.profile), _ => Default::default() };
        assert_eq!(page("YouTube: lofi music"), ("https://www.youtube.com/results?search_query=lofi%20music".into(), None));
        assert_eq!(page("https://www.youtube.com | Work"), ("https://www.youtube.com".into(), Some("Work".into())));
        assert_eq!(page("example.org"), ("https://example.org".into(), None));
        assert_eq!(from_model("file:///C:/Windows"), None);
        assert_eq!(from_model("javascript:alert(1)"), None);
    }

    #[test]
    fn only_a_profile_that_was_named() {
        let of = |v: &str, said: &str| match from_model(v) { Some(Action::Browse(p)) => { let p = fair(p, said, &some()); (p.address, p.profile) } _ => Default::default() };
        assert_eq!(of("youtube | Work", "put rain sounds on"), ("https://www.youtube.com".into(), None));
        assert_eq!(of("linkedin: work", "take me to my Work profile and LinkedIn there"), ("https://www.linkedin.com".into(), Some("Work".into())));
        assert_eq!(of("github | Big Team Files", "github in big team flies"), ("https://github.com".into(), Some("Big Team Files".into())));
    }

    #[test]
    fn names_come_from_the_browser() {
        assert_eq!(names_in(r#"{"profile":{"info_cache":{"Profile 1":{"name":"Work"},"Default":{"name":"Me"}}}}"#), [("Default".to_string(), "Me".to_string()), ("Profile 1".into(), "Work".into())]);
        assert!(names_in("no json").is_empty());
    }
}
