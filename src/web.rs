//! What the assistant may look up online, when it was allowed to: the weather, the news, rates
//! of money and Wikipedia. All of them are free and need no account. Only the words that are
//! looked for leave the computer, and what comes back is read, never obeyed.
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{core::*, Data::Json::*};

/// Somebody switched it on in the panel.
pub static ON: AtomicBool = AtomicBool::new(false);

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    /// Where (empty when nobody said it), and whether tomorrow is meant.
    Weather(String, bool),
    News,
    /// How much, from, to
    Money(f64, &'static str, &'static str),
    Facts(String),
}

type Said = std::result::Result<String, String>;

/// Where the weather was asked for last, so that nobody has to say it twice.
pub static CITY: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

const MONEY: [(&str, &str, &[&str]); 14] = [
    ("USD", "US dollars", &["dollar", "dollars", "usd"]), ("PKR", "Pakistani rupees", &["pkr", "rupee", "rupees", "rupay", "rupaye", "rupiya"]), ("INR", "Indian rupees", &["inr"]), ("EUR", "euros", &["euro", "euros", "eur"]),
    ("GBP", "British pounds", &["pound", "pounds", "gbp"]), ("SAR", "Saudi riyals", &["riyal", "riyals", "sar", "riyaal"]), ("AED", "dirhams", &["dirham", "dirhams", "aed"]), ("CNY", "Chinese yuan", &["yuan", "cny"]),
    ("JPY", "Japanese yen", &["yen", "jpy"]), ("CAD", "Canadian dollars", &["cad"]), ("AUD", "Australian dollars", &["aud"]), ("TRY", "Turkish lira", &["lira", "try"]), ("CHF", "Swiss francs", &["franc", "francs", "chf"]), ("BDT", "Bangladeshi taka", &["taka", "bdt"]),
];

/// Clear requests, without any model.
pub fn understand(line: &str) -> Option<Look> {
    let words: Vec<&str> = line.split(' ').filter(|w| !w.is_empty()).collect();
    let has = |any: &[&str]| words.iter().any(|w| any.contains(w));
    if words.len() > 12 {
        return None;
    }
    if has(&["weather", "mausam", "forecast"]) || (has(&["temperature"]) && has(&["outside", "in", "bahar"])) {
        const EMPTY: &[&str] = &["weather", "mausam", "forecast", "temperature", "what", "whats", "what's", "is", "the", "like", "in", "at", "of", "for", "today", "tomorrow", "tonight", "now", "right", "current", "outside", "bahar", "how", "hows", "how's", "tell", "me", "about", "check", "show", "please", "and", "will", "be", "it", "kaisa", "kesa", "kya", "hai", "aaj", "kal", "ka", "ki", "ke", "mein", "me", "main", "batao", "bata", "do", "ab", "here", "there"];
        let tomorrow = has(&["tomorrow", "kal"]);
        return Some(Look::Weather(words.iter().filter(|w| !EMPTY.contains(w)).copied().collect::<Vec<_>>().join(" "), tomorrow));
    }
    if has(&["news", "headlines", "khabrein", "khabren", "khabar", "khabrain"]) && words.len() <= 8 && !has(&["open", "about", "on", "of", "ki"]) {
        return Some(Look::News);
    }
    // "how much is 100 dollars in rupees"; two kinds of money have to be named.
    let indian = has(&["indian", "india"]);
    let mut kinds = words.iter().filter_map(|w| MONEY.iter().find(|m| m.2.contains(w)).map(|m| if indian && m.0 == "PKR" { "INR" } else { m.0 }));
    if let (Some(from), Some(to)) = (kinds.next(), kinds.next()) {
        let much = words.iter().find_map(|w| w.replace(',', "").parse::<f64>().ok()).unwrap_or(1.0);
        return (from != to && much.is_finite()).then_some(Look::Money(much, from, to));
    }
    None
}

/// For the address of a page: nothing but letters and digits stays as it is.
pub fn escape(what: &str) -> String {
    what.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn get(address: &str) -> Said {
    let out = crate::ai::tool("curl.exe")
        .args(["--silent", "--fail", "--location", "--proto", "=https", "--proto-redir", "=https", "--max-time", "12", "--max-filesize", "2000000", "--compressed", "--user-agent", "Lucidesk/0.1", "--url", address])
        .stdout(std::process::Stdio::piped())
        .output();
    match out {
        Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
        _ => Err("I cannot reach the internet right now.".into()),
    }
}

fn json(address: &str) -> std::result::Result<JsonObject, String> {
    JsonObject::Parse(&HSTRING::from(get(address)?)).map_err(|_| "The answer from the internet made no sense.".into())
}

/// Answers it. Facts come back as text that somebody still has to read (see `ai`).
pub fn look(what: &Look) -> Said {
    match what {
        Look::Weather(city, tomorrow) => weather(city, *tomorrow),
        Look::News => news(&get("https://feeds.bbci.co.uk/news/world/rss.xml")?).ok_or("I found no news.".into()),
        Look::Money(much, from, to) => {
            let all = json(&format!("https://open.er-api.com/v6/latest/{from}"))?;
            let rate = all.GetNamedObject(h!("rates")).and_then(|r| r.GetNamedNumber(&HSTRING::from(*to))).map_err(|_| "I found no rate for that.")?;
            let name = |code: &str| MONEY.iter().find(|m| m.0 == code).map_or("", |m| m.1);
            Ok(format!("{} {} is about {} {}.", figure(*much), name(from), figure(much * rate), name(to)))
        }
        Look::Facts(words) => {
            // Pages are named after things, not after questions.
            let words = &words.split(' ').filter(|w| !["current", "latest", "now", "today", "who", "what", "is", "the"].contains(&w.to_lowercase().as_str())).collect::<Vec<_>>().join(" ");
            let all = json(&format!("https://en.wikipedia.org/w/api.php?action=query&generator=search&gsrsearch={}&gsrlimit=4&prop=extracts%7Cpageprops&ppprop=wikibase_item&exintro=1&explaintext=1&exlimit=4&format=json&formatversion=2", escape(words)))?;
            let text = facts(&all, words).ok_or(format!("I found nothing about {words}."))?;
            Ok(holder(&all).map_or(text.clone(), |h| format!("{h}\n{text}")))
        }
    }
}

fn weather(city: &str, tomorrow: bool) -> Said {
    let city = if city.is_empty() { CITY.lock().unwrap().clone() } else { city.to_string() };
    if city.is_empty() {
        return Err("For which city? Say it like this: weather in London.".into());
    }
    let found = json(&format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&format=json", escape(&city)))?;
    let place = found.GetNamedArray(h!("results")).and_then(|r| r.GetObjectAt(0)).map_err(|_| format!("I know no city called {city}."))?;
    let number = |o: &JsonObject, n: &HSTRING| o.GetNamedNumber(n).map_err(|_| "The answer from the internet made no sense.".to_string());
    let name = place.GetNamedString(h!("name")).map(|s| s.to_string()).unwrap_or(city);
    let sky = json(&format!("https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,apparent_temperature,weather_code&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=2", number(&place, h!("latitude"))?, number(&place, h!("longitude"))?))?;
    let said = forecast(&name, &sky, tomorrow).ok_or("The answer from the internet made no sense.")?;
    *CITY.lock().unwrap() = name;
    Ok(said)
}

fn forecast(name: &str, sky: &JsonObject, tomorrow: bool) -> Option<String> {
    let now = sky.GetNamedObject(h!("current")).ok()?;
    let days = sky.GetNamedObject(h!("daily")).ok()?;
    let day = |what: &HSTRING, i: u32| days.GetNamedArray(what).ok()?.GetNumberAt(i).ok();
    let now = |what: &HSTRING| now.GetNamedNumber(what).ok();
    Some(if tomorrow {
        format!("{:.0} to {:.0} degrees in {name} tomorrow, {}, {:.0} percent chance of rain.", day(h!("temperature_2m_min"), 1)?, day(h!("temperature_2m_max"), 1)?, kind(day(h!("weather_code"), 1)?), day(h!("precipitation_probability_max"), 1)?)
    } else {
        format!("{:.0} degrees in {name}, {}.", now(h!("temperature_2m"))?, kind(now(h!("weather_code"))?))
    })
}

/// The numbers of the World Meteorological Organization.
fn kind(code: f64) -> &'static str {
    match code as i32 {
        0 => "clear sky",
        1 | 2 => "some clouds",
        3 => "cloudy",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61..=67 | 80..=82 => "rain",
        71..=77 | 85 | 86 => "snow",
        95..=99 => "thunderstorms",
        _ => "changing weather",
    }
}

fn figure(n: f64) -> String {
    let short = if n >= 100.0 || n.fract() == 0.0 { format!("{n:.0}") } else { format!("{n:.2}") };
    let (whole, part) = short.split_once('.').map_or((short.as_str(), None), |(a, b)| (a, Some(b)));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    part.map_or(out.clone(), |p| format!("{out}.{p}"))
}

/// The first three headlines, with where they are from.
fn news(feed: &str) -> Option<String> {
    let titles: Vec<String> = feed.split("<item>").skip(1).filter_map(|item| {
        let title = item.split_once("<title>")?.1.split_once("</title>")?.0;
        Some(title.trim().trim_start_matches("<![CDATA[").trim_end_matches("]]>").replace("&amp;", "&").replace("&#39;", "'").replace("&quot;", "\"").trim().to_string())
    }).filter(|t| !t.is_empty() && t.chars().count() < 200).take(3).collect();
    (!titles.is_empty()).then(|| format!("From the BBC: {}.", titles.join(". ")))
}

/// What Wikipedia says, the best page first, short enough for a small model.
fn facts(all: &JsonObject, words: &str) -> Option<String> {
    let pages = all.GetNamedObject(h!("query")).ok()?.GetNamedArray(h!("pages")).ok()?;
    let mut found: Vec<(i32, String)> = (0..pages.Size().ok()?).filter_map(|i| {
        let p = pages.GetObjectAt(i).ok()?;
        let text = p.GetNamedString(h!("extract")).ok()?.to_string();
        (!text.trim().is_empty()).then(|| Some((p.GetNamedNumber(h!("index")).ok()? as i32, format!("{}: {}", p.GetNamedString(h!("title")).ok()?, best_of(&text, words, if p.GetNamedNumber(h!("index")).ok()? < 1.5 { 1000 } else { 450 })))))?
    }).collect();
    found.sort();
    (!found.is_empty()).then(|| found.into_iter().map(|f| f.1).collect::<Vec<_>>().join("\n"))
}

/// Who holds an office today: Wikipedia tells its history, Wikidata the name.
fn holder(all: &JsonObject) -> Option<String> {
    let pages = all.GetNamedObject(h!("query")).ok()?.GetNamedArray(h!("pages")).ok()?;
    let first = (0..pages.Size().ok()?).filter_map(|i| pages.GetObjectAt(i).ok()).find(|p| p.GetNamedNumber(h!("index")).is_ok_and(|n| n == 1.0))?;
    let title = first.GetNamedString(h!("title")).ok()?.to_string();
    if !["minister", "president", "king", "queen", "governor", "mayor", "chancellor", "secretary", "chief", "pope", "emperor"].iter().any(|w| title.to_lowercase().split(' ').any(|t| t == *w)) {
        return None;
    }
    let item = first.GetNamedObject(h!("pageprops")).ok()?.GetNamedString(h!("wikibase_item")).ok()?.to_string();
    let who = json(&format!("https://www.wikidata.org/w/api.php?action=wbgetclaims&entity={}&property=P1308&format=json", escape(&item))).ok()?;
    let id = holds(&who)?;
    let named = json(&format!("https://www.wikidata.org/w/api.php?action=wbgetentities&ids={}&props=labels&languages=en&format=json", escape(&id))).ok()?;
    let name = named.GetNamedObject(h!("entities")).ok()?.GetNamedObject(&HSTRING::from(&id)).ok()?.GetNamedObject(h!("labels")).ok()?.GetNamedObject(h!("en")).ok()?.GetNamedString(h!("value")).ok()?;
    Some(format!("The current {title} is {name}."))
}

/// The one without a last day in office.
fn holds(who: &JsonObject) -> Option<String> {
    let all = who.GetNamedObject(h!("claims")).ok()?.GetNamedArray(h!("P1308")).ok()?;
    (0..all.Size().ok()?).rev().filter_map(|i| all.GetObjectAt(i).ok()).find(|c| !c.GetNamedObject(h!("qualifiers")).is_ok_and(|q| q.HasKey(h!("P582")).unwrap_or(false)))?
        .GetNamedObject(h!("mainsnak")).ok()?.GetNamedObject(h!("datavalue")).ok()?.GetNamedObject(h!("value")).ok()?.GetNamedString(h!("id")).ok().map(|s| s.to_string())
}

/// The first sentence, and of the others those that have most to do with the question or with
/// today, in their own order.
fn best_of(text: &str, words: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let words: Vec<String> = words.to_lowercase().split(' ').filter(|w| w.len() > 3).map(String::from).collect();
    let all: Vec<&str> = text.split_inclusive(". ").collect();
    let worth = |i: usize| {
        let s = all[i].to_lowercase();
        let now = ["incumbent", "current", "as of", "since", "latest"].iter().filter(|w| s.contains(**w)).count() * 2;
        if i == 0 { 99 } else { now + words.iter().filter(|w| s.contains(w.as_str())).count() }
    };
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(worth(i)));
    let (mut keep, mut long) = (Vec::new(), 0);
    for i in order {
        let n = all[i].chars().count();
        if long + n <= most || keep.is_empty() {
            keep.push(i);
            long += n;
        }
    }
    keep.sort();
    keep.into_iter().map(|i| all[i]).collect::<String>().trim().chars().take(most).collect()
}

/// Without a model: the first sentences of what was found.
pub fn short(found: &str) -> String {
    let first = found.lines().find(|l| l.len() > 80 || l.starts_with("The current ")).or(found.lines().next()).unwrap_or("");
    let text = first.split_once(": ").map_or(first, |t| t.1);
    let mut out = String::new();
    for part in text.split_inclusive(". ") {
        if !out.is_empty() && out.len() + part.len() > 240 {
            break;
        }
        out.push_str(part);
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_requests_need_no_model() {
        let w = |c: &str| Some(Look::Weather(c.into(), false));
        for (said, is) in [
            ("what's the weather in lahore", w("lahore")),
            ("weather", w("")),
            ("weather in london tomorrow", Some(Look::Weather("london".into(), true))),
            ("karachi ka mausam kaisa hai", w("karachi")),
            ("how is the weather in new york today", w("new york")),
            ("tell me the news", Some(Look::News)),
            ("how much is 100 dollars in rupees", Some(Look::Money(100.0, "USD", "PKR"))),
            ("1,500 euro to indian rupees", Some(Look::Money(1500.0, "EUR", "INR"))),
            ("dollar to rupee", Some(Look::Money(1.0, "USD", "PKR"))),
            ("who built the taj mahal", None),
            ("why is the dollar so strong", None),
            ("open the news app", None),
        ] {
            assert_eq!(understand(said), is, "{said}");
        }
        assert_eq!(escape("a b&c=é"), "a%20b%26c%3D%C3%A9");
        assert_eq!([figure(1.0), figure(28123.4), figure(0.5), figure(1234567.0)], ["1", "28,123", "0.50", "1,234,567"]);
    }

    #[test]
    fn answers_are_read_and_nonsense_is_survived() {
        let o = |s: &str| JsonObject::Parse(&HSTRING::from(s)).unwrap();
        let sky = r#"{"current":{"temperature_2m":11.3,"apparent_temperature":7.7,"weather_code":3},"daily":{"weather_code":[3,53],"temperature_2m_max":[11.9,10.8],"temperature_2m_min":[6.9,6.0],"precipitation_probability_max":[0,13]}}"#;
        assert_eq!(forecast("London", &o(sky), false).unwrap(), "11 degrees in London, cloudy.");
        assert_eq!(forecast("London", &o(sky), true).unwrap(), "6 to 11 degrees in London tomorrow, drizzle, 13 percent chance of rain.");
        assert_eq!(forecast("London", &o("{}"), false), None);
        assert_eq!(news("<title>BBC</title><item><title><![CDATA[One & two]]></title></item><item><title>Three</title></item>").unwrap(), "From the BBC: One & two. Three.");
        assert_eq!((news(""), news("<item><title>")), (None, None));
        let found = facts(&o(r#"{"query":{"pages":[{"index":2,"title":"B","extract":"Later."},{"index":1,"title":"A","extract":"First.\nMore."},{"index":3,"title":"C"}]}}"#), "x").unwrap();
        assert_eq!(found, "A: First. More.\nB: Later.");
        assert_eq!(facts(&o("{}"), "x"), None);
        let one = |id: &str, more: &str| format!(r#"{{"mainsnak":{{"datavalue":{{"value":{{"id":"{id}"}}}}}}{more}}}"#);
        assert_eq!(holds(&o(&format!(r#"{{"claims":{{"P1308":[{},{}]}}}}"#, one("Q1", ""), one("Q2", r#","qualifiers":{"P582":[]}"#)))).as_deref(), Some("Q1"));
        assert_eq!((holds(&o("{}")), holder(&o("{}"))), (None, None));
        let long = format!("It is an office. {}The incumbent is Somebody. {}", "Nothing here. ".repeat(80), "More of nothing. ".repeat(80));
        let best = best_of(&long, "office", 200);
        assert!(best.starts_with("It is an office. ") && best.contains("Somebody") && best.len() <= 200, "{best}");
        assert_eq!(short("A: One is here. Two is there."), "One is here. Two is there.");
    }

    /// Asks the real internet when LUCIDESK_WEB is set.
    #[test]
    fn the_real_internet_answers() {
        if std::env::var("LUCIDESK_WEB").is_err() {
            return;
        }
        for what in [Look::Weather("Lahore".into(), false), Look::Weather("".into(), true), Look::News, Look::Money(100.0, "USD", "PKR"), Look::Facts("Burj Khalifa".into()), Look::Facts("current prime minister of Pakistan".into())] {
            println!("WEB {}", look(&what).unwrap().lines().next().unwrap());
        }
        assert!(look(&Look::Weather("Xqzzyplk".into(), false)).is_err());
    }
}
