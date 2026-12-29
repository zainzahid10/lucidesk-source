//! The few settings of Windows that the setup may change. Each can be read first, so that
//! "Give my Windows back" puts it where it was.
use windows::{
    core::*,
    Win32::{Foundation::*, System::{Registry::*, Threading::*}, UI::Shell::*, UI::WindowsAndMessaging::*},
};

const COLOURS: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const START: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Lucidesk");

/// What was there before: light apps, a light Windows, a taskbar that hides.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Habits {
    pub apps_light: bool,
    pub windows_light: bool,
    pub tucked: bool,
}

impl Habits {
    pub fn read() -> Self {
        Self { apps_light: number(COLOURS, w!("AppsUseLightTheme")) != Some(0), windows_light: number(COLOURS, w!("SystemUsesLightTheme")) != Some(0), tucked: tucked() }
    }

    pub fn pack(self) -> usize {
        8 | self.apps_light as usize | (self.windows_light as usize) << 1 | (self.tucked as usize) << 2
    }

    pub fn unpack(n: usize) -> Option<Self> {
        (n & 8 != 0).then_some(Self { apps_light: n & 1 != 0, windows_light: n & 2 != 0, tucked: n & 4 != 0 })
    }

    pub fn dark(self) -> bool {
        !self.apps_light && !self.windows_light
    }

    pub fn apply(self) {
        let now = Self::read();
        if (now.apps_light, now.windows_light) != (self.apps_light, self.windows_light) {
            set_number(COLOURS, w!("AppsUseLightTheme"), self.apps_light as u32);
            set_number(COLOURS, w!("SystemUsesLightTheme"), self.windows_light as u32);
            unsafe {
                // Open apps change their colours when they hear this.
                let what = w!("ImmersiveColorSet");
                SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize), SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG, 100, None);
            }
        }
        if now.tucked != self.tucked {
            unsafe {
                if let Ok(w) = FindWindowW(w!("Shell_TrayWnd"), None) {
                    let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: w, lParam: LPARAM(if self.tucked { ABS_AUTOHIDE } else { ABS_ALWAYSONTOP } as isize), ..Default::default() };
                    SHAppBarMessage(ABM_SETSTATE, &mut data);
                }
            }
        }
    }
}

/// The taskbars of Windows, one for each screen.
fn taskbars() -> Vec<HWND> {
    let mut all = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut last = HWND::default();
        while let Ok(w) = unsafe { FindWindowExW(None, last, class, None) } {
            all.push(w);
            last = w;
        }
    }
    all
}

/// Hide the taskbars completely, or show them again.
pub fn hide_taskbars(hide: bool) {
    for w in taskbars() {
        unsafe {
            if IsWindowVisible(w).as_bool() == hide {
                let _ = ShowWindowAsync(w, if hide { SW_HIDE } else { SW_SHOWNA });
            }
        }
    }
}

pub fn taskbars_hidden() -> bool {
    taskbars().iter().all(|w| unsafe { !IsWindowVisible(*w).as_bool() })
}

/// A second, tiny copy of the program that only waits for the first one to end, however it
/// ends, and then gives Windows its taskbar and colours back.
pub fn guard(before: usize) -> Option<std::process::Child> {
    std::process::Command::new(std::env::current_exe().ok()?).args(["--guard", &std::process::id().to_string(), &before.to_string()]).spawn().ok()
}

pub fn stand_guard(args: &[String]) {
    let [process, before] = args else { return };
    unsafe {
        let Ok(process) = process.parse::<u32>() else { return };
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) {
            WaitForSingleObject(p, INFINITE);
        }
    }
    hide_taskbars(false);
    if let Some(h) = before.parse().ok().and_then(Habits::unpack) {
        h.apply();
    }
}

fn tucked() -> bool {
    let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) as u32 & ABS_AUTOHIDE != 0 }
}

fn number(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut n, mut size) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some((&mut n as *mut u32).cast()), Some(&mut size)) }.is_ok().then_some(n)
}

fn set_number(key: PCWSTR, name: PCWSTR, n: u32) {
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_DWORD.0, Some((&n as *const u32).cast()), 4);
    }
}

/// Whether the lock screen shows the daily pictures of Windows Spotlight.
pub fn spotlight() -> bool {
    number(w!(r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager"), w!("RotatingLockScreenEnabled")) == Some(1)
}

pub fn starts() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, START, NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

/// Start together with Windows, for this account only.
pub fn set_starts(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, START, NAME);
        } else if let Ok(exe) = std::env::current_exe() {
            let line = HSTRING::from(format!("\"{}\"", exe.display()));
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, START, NAME, REG_SZ.0, Some(line.as_ptr().cast()), (line.len() as u32 + 1) * 2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_back_is_kept() {
        for n in 0..8 {
            let h = Habits { apps_light: n & 1 != 0, windows_light: n & 2 != 0, tucked: n & 4 != 0 };
            assert_eq!(Habits::unpack(h.pack()), Some(h));
        }
        assert_eq!(Habits::unpack(0), None);
        // Only looks; nothing of this computer is changed by a test.
        println!("{:?}, starts with Windows: {}", Habits::read(), starts());
    }
}
