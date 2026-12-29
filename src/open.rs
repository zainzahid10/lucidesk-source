//! The windows a taskbar should list.
use windows::Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::Threading::GetCurrentProcessId, UI::WindowsAndMessaging::*};

#[derive(Clone, PartialEq, Debug)]
pub struct Window {
    pub id: isize,
    pub title: String,
    /// One of our own Files windows.
    pub files: bool,
}

/// Windows that stay keep their place and new ones go to the end.
pub fn update(old: &[Window]) -> Vec<Window> {
    let mut found: Vec<Window> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut found as *mut _ as isize));
    }
    found.reverse(); // Windows lists the newest first
    keep_order(old, found)
}

fn keep_order(old: &[Window], mut found: Vec<Window>) -> Vec<Window> {
    found.sort_by_key(|w| old.iter().position(|o| o.id == w.id).unwrap_or(usize::MAX));
    found
}

unsafe extern "system" fn collect(w: HWND, list: LPARAM) -> BOOL {
    if let Some((title, files)) = listed(w) {
        (*(list.0 as *mut Vec<Window>)).push(Window { id: w.0 as isize, title, files });
    }
    TRUE
}

/// Whether a window of another program covers the whole screen that `bar` is on. A maximized
/// window does not: it leaves the strip of the bar free.
pub unsafe fn fills_screen(w: HWND, bar: HWND) -> bool {
    let mut process = 0;
    GetWindowThreadProcessId(w, Some(&mut process));
    let mut class = [0u16; 32];
    let n = GetClassNameW(w, &mut class) as usize;
    if w.is_invalid() || process == GetCurrentProcessId() || !IsWindowVisible(w).as_bool() || matches!(String::from_utf16_lossy(&class[..n]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
        return false;
    }
    let screen = MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY);
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut r = RECT::default();
    GetMonitorInfoW(screen, &mut about).as_bool() && GetWindowRect(w, &mut r).is_ok() && covers(r, about.rcMonitor)
}

fn covers(r: RECT, screen: RECT) -> bool {
    r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom
}

pub unsafe fn listed(w: HWND) -> Option<(String, bool)> {
    if !IsWindowVisible(w).as_bool() {
        return None;
    }
    let style = WINDOW_EX_STYLE(GetWindowLongPtrW(w, GWL_EXSTYLE) as u32);
    if !style.contains(WS_EX_APPWINDOW) {
        let owned = GetWindow(w, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if owned || style.contains(WS_EX_TOOLWINDOW) || style.contains(WS_EX_NOACTIVATE) {
            return None;
        }
    }
    // Hidden Store apps and windows on other virtual desktops are "cloaked".
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
    let mut process = 0;
    GetWindowThreadProcessId(w, Some(&mut process));
    let mut class = [0u16; 32];
    let n = GetClassNameW(w, &mut class) as usize;
    let class = String::from_utf16_lossy(&class[..n]);
    let files = process == GetCurrentProcessId();
    if cloaked != 0 || class == "Progman" || (files && class != "LucideskFiles") {
        return None; // Progman is the desktop itself
    }
    let mut title = [0u16; 256];
    let n = GetWindowTextW(w, &mut title) as usize;
    (n > 0).then(|| (String::from_utf16_lossy(&title[..n]), files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_whole_screen_counts() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let screen = r(0, 0, 1920, 1080);
        assert!(covers(screen, screen) && covers(r(-1, -1, 1921, 1081), screen));
        assert!(!covers(r(-8, -8, 1928, 1004), screen) && !covers(r(1920, 0, 3840, 1080), screen));
    }

    #[test]
    fn keeps_places() {
        let w = |id| Window { id, title: id.to_string(), files: false };
        let ids = |v: Vec<Window>| v.iter().map(|w| w.id).collect::<Vec<_>>();
        assert_eq!(ids(keep_order(&[w(3), w(1), w(2)], vec![w(9), w(1), w(3), w(8)])), [3, 1, 9, 8]);
    }
}
