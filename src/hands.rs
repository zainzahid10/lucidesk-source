//! What the assistant does in the window that is in front: keys, dictated words, its place on
//! the screen. And the few things that end the day, which it does only after a second yes.
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::Power::SetSuspendState,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Whole,
    Away,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Power {
    Sleep,
    Restart,
    Off,
}

impl Power {
    pub fn question(self) -> &'static str {
        match self {
            Power::Sleep => "Put the computer to sleep. Shall I?",
            Power::Restart => "Restart the computer. Shall I?",
            Power::Off => "Shut the computer down. Shall I?",
        }
    }

    /// Windows asks about work that is not saved, as always.
    pub fn go(self) {
        let how = match self {
            Power::Sleep => {
                std::thread::spawn(|| unsafe {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    let _ = SetSuspendState(false, false, false);
                });
                return;
            }
            Power::Restart => "/r",
            Power::Off => "/s",
        };
        let _ = crate::ai::tool("shutdown.exe").args([how, "/t", "4"]).spawn();
    }
}

const CTRL: VIRTUAL_KEY = VK_CONTROL;
const fn letter(c: char) -> VIRTUAL_KEY {
    VIRTUAL_KEY(c as u16)
}

/// What to call it, other words for it, and the keys. None of them sends or deletes
/// anything; "press enter" has to be said.
type Key = (&'static str, &'static [&'static str], &'static [VIRTUAL_KEY]);
pub const KEYS: [Key; 19] = [
    ("new tab", &["naya tab", "another tab"], &[CTRL, letter('T')]),
    ("close tab", &["close this tab", "tab band", "ye tab band"], &[CTRL, letter('W')]),
    ("reopen tab", &["reopen closed tab", "last tab again"], &[CTRL, VK_SHIFT, letter('T')]),
    ("next tab", &["agla tab"], &[CTRL, VK_TAB]),
    ("go back", &["back", "wapas jao", "peeche jao", "previous page"], &[VK_MENU, VK_LEFT]),
    ("go forward", &["forward", "aage jao", "next page"], &[VK_MENU, VK_RIGHT]),
    ("refresh", &["reload", "refresh page", "reload page", "refresh this page"], &[VK_F5]),
    ("full screen", &["fullscreen", "exit full screen", "poori screen"], &[VK_F11]),
    ("scroll down", &["neeche", "neeche jao", "page down"], &[VK_NEXT]),
    ("scroll up", &["upar", "upar jao", "page up"], &[VK_PRIOR]),
    ("copy", &["copy this", "copy that"], &[CTRL, letter('C')]),
    ("paste", &["paste it", "paste here"], &[CTRL, letter('V')]),
    ("select all", &["select everything", "sab select"], &[CTRL, letter('A')]),
    ("undo", &["undo that"], &[CTRL, letter('Z')]),
    ("save", &["save it", "save this", "save file", "save the file"], &[CTRL, letter('S')]),
    ("zoom in", &["bara dikhao"], &[CTRL, VK_OEM_PLUS]),
    ("zoom out", &["chota dikhao"], &[CTRL, VK_OEM_MINUS]),
    ("press space", &["space", "space bar"], &[VK_SPACE]),
    ("press enter", &["enter", "enter dabao", "hit enter"], &[VK_RETURN]),
];

pub fn key(name: &str) -> Option<usize> {
    KEYS.iter().position(|k| k.0 == name || k.1.contains(&name))
}

fn send(all: Vec<INPUT>) {
    // The keys of a request that was typed are still coming up.
    std::thread::spawn(move || unsafe {
        std::thread::sleep(std::time::Duration::from_millis(180));
        SendInput(&all, size_of::<INPUT>() as i32);
    });
}

fn stroke(key: VIRTUAL_KEY, unit: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: unit, dwFlags: flags, ..Default::default() } } }
}

pub fn press(which: usize) {
    let keys = KEYS[which].2;
    let mut all: Vec<INPUT> = keys.iter().map(|k| stroke(*k, 0, extended(*k))).collect();
    all.extend(keys.iter().rev().map(|k| stroke(*k, 0, extended(*k) | KEYEVENTF_KEYUP)));
    send(all);
}

fn extended(key: VIRTUAL_KEY) -> KEYBD_EVENT_FLAGS {
    if matches!(key, VK_LEFT | VK_RIGHT | VK_NEXT | VK_PRIOR) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) }
}

/// Words only: no new line, so nothing is sent by accident.
pub fn write(text: &str) {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    send(text.encode_utf16().flat_map(|u| [stroke(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE), stroke(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]).collect());
}

/// Windows keeps the picture in Pictures, Screenshots.
pub fn screenshot() {
    let keys = [VK_LWIN, VK_SNAPSHOT];
    send(vec![stroke(keys[0], 0, KEYBD_EVENT_FLAGS(0)), stroke(keys[1], 0, KEYEVENTF_EXTENDEDKEY), stroke(keys[1], 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP), stroke(keys[0], 0, KEYEVENTF_KEYUP)]);
}

/// Move the window in front. False when there is none.
pub fn put(window: HWND, place: Place) -> bool {
    unsafe {
        if window.is_invalid() || !IsWindow(window).as_bool() {
            return false;
        }
        match place {
            Place::Whole => drop(ShowWindowAsync(window, SW_MAXIMIZE)),
            Place::Away => drop(ShowWindowAsync(window, SW_MINIMIZE)),
            Place::Left | Place::Right => {
                let _ = ShowWindow(window, SW_RESTORE);
                let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut about);
                let r = about.rcWork;
                let half = (r.right - r.left) / 2;
                let x = if place == Place::Left { r.left } else { r.left + half };
                let _ = SetWindowPos(window, None, x, r.top, half, r.bottom - r.top, SWP_NOZORDER | SWP_ASYNCWINDOWPOS);
            }
        }
        true
    }
}

/// Pages of the settings of Windows.
const SETTINGS: [(&[&str], &str); 20] = [
    (&["display", "screen", "resolution"], "display"),
    (&["sound", "speaker", "microphone", "audio"], "sound"),
    (&["bluetooth", "devices"], "bluetooth"),
    (&["wifi", "wi-fi"], "network-wifi"),
    (&["network", "internet"], "network-status"),
    (&["battery", "power"], "powersleep"),
    (&["apps", "uninstall"], "appsfeatures"),
    (&["update", "updates", "windows update"], "windowsupdate"),
    (&["storage", "disk"], "storagesense"),
    (&["wallpaper", "background", "personalization"], "personalization-background"),
    (&["lock screen"], "lockscreen"),
    (&["privacy"], "privacy"),
    (&["mouse"], "mousetouchpad"),
    (&["touchpad"], "devices-touchpad"),
    (&["keyboard", "typing"], "typing"),
    (&["language"], "regionlanguage"),
    (&["date", "time", "clock"], "dateandtime"),
    (&["notifications", "notification"], "notifications"),
    (&["default apps", "defaults"], "defaultapps"),
    (&["accounts", "account"], "yourinfo"),
];

/// The address of the page; the first one when the words name none.
pub fn settings(what: &str) -> String {
    let line = format!(" {} ", what.to_lowercase());
    // The longer name first: "lock screen" is not about the screen.
    let mut all: Vec<(&str, &str)> = SETTINGS.iter().flat_map(|s| s.0.iter().map(|n| (*n, s.1))).collect();
    all.sort_by_key(|n| std::cmp::Reverse(n.0.len()));
    all.iter().find(|n| line.contains(&format!(" {} ", n.0))).map_or("ms-settings:".into(), |n| format!("ms-settings:{}", n.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_find_their_page() {
        assert_eq!((settings("the lock screen").as_str(), settings("Display").as_str(), settings("").as_str()), ("ms-settings:lockscreen", "ms-settings:display", "ms-settings:"));
        assert_eq!((key("naya tab"), key("go back"), key("format the disk")), (Some(0), Some(4), None));
    }
}
