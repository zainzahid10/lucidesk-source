//! The right-click menu of files and folders: our own commands together with everything
//! Windows and other programs offer (Open with, Open with Code, Send to, Properties).
//!
//! Those programs bring their own code along. It runs in a short-lived copy of this program,
//! so a menu that crashes or hangs can never take the desktop with it.
use crate::{
    canvas::Image,
    popup::{self, Item, More},
    theme, worker,
};
use std::{cell::RefCell, path::PathBuf, process::Command};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Registry::*, Ole::OleInitialize, Threading::GetCurrentProcessId},
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const FIRST: u32 = 1000;
const LAST: u32 = 30000;
/// Programs we found ourselves
const EDITORS: u32 = 900;
/// Marks where the entries of Windows go.
const THEIRS: u32 = u32::MAX;

/// Our own commands as text: `5=Open`, `*7=Large` with a tick, `-` a line, `>View` and `<`
/// around the entries of a menu in the menu, and `~` where those of Windows go.
pub fn read_own(spec: &str) -> Vec<Item> {
    let mut open: Vec<(String, Vec<Item>)> = vec![Default::default()];
    for word in spec.split('|') {
        let item = match word {
            "-" => Item::line(),
            "~" => Item { id: THEIRS, ..Default::default() },
            "<" if open.len() > 1 => {
                let (name, items) = open.pop().unwrap_or_default();
                Item { sign: sign_of(&name), more: More::Ready(items), ..Item::new(0, &name) }
            }
            _ => match (word.strip_prefix('>'), word.trim_start_matches('*').split_once('=')) {
                (Some(name), _) => {
                    open.push((name.into(), vec![]));
                    continue;
                }
                (_, Some((id, text))) => own(id.parse().unwrap_or(0), text, word.starts_with('*')),
                _ => continue,
            },
        };
        if let Some(last) = open.last_mut() {
            last.1.push(item);
        }
    }
    open.swap_remove(0).1
}

pub fn own(id: usize, text: &str, ticked: bool) -> Item {
    let sign = match id {
        crate::CMD_QUIT => "\u{e7e8}",
        crate::CMD_EDGE => "\u{e8ab}",
        crate::CMD_MINIMIZE => "\u{e921}",
        crate::CMD_CLOSE => "\u{e8bb}",
        crate::CMD_OPEN => "\u{e8a7}",
        crate::CMD_REVEAL | crate::CMD_FILES => "\u{ec50}",
        crate::CMD_COPY => "\u{e8c8}",
        crate::CMD_CUT => "\u{e8c6}",
        crate::CMD_PASTE => "\u{e77f}",
        crate::CMD_RENAME => "\u{e8ac}",
        crate::CMD_DELETE | crate::CMD_EMPTY => "\u{e74d}",
        crate::CMD_NEW => "\u{e8f4}",
        crate::CMD_AURA => "\u{e790}",
        crate::CMD_SETUP => "\u{e713}",
        crate::CMD_ASK => "\u{e720}",
        crate::CMD_RESTORE => "\u{e7a7}",
        crate::CMD_REFRESH => "\u{e72c}",
        crate::CMD_TERMINAL => "\u{e756}",
        crate::CMD_SCREEN => "\u{e7f4}",
        crate::CMD_LOCK => "\u{e72e}",
        _ => "",
    };
    Item { sign, ticked, ..Item::new(id as u32, text) }
}

/// A sign for the entries that bring no picture along, by their name inside of Windows or
/// by what we call them.
fn sign_of(name: &str) -> &'static str {
    match name {
        "View" => "\u{e8a9}",
        "Sort by" => "\u{e8cb}",
        "properties" => "\u{e946}",
        "new" | "New" => "\u{e710}",
        "openas" | "opennew" => "\u{e8a7}",
        "runas" => "\u{ea18}",
        "print" => "\u{e749}",
        "edit" => "\u{e70f}",
        "copyaspath" => "\u{e8c8}",
        "link" | "pastelink" => "\u{e71b}",
        "sendto" => "\u{e724}",
        "windows.share" | "windows.modernshare" => "\u{e72d}",
        "previousversions" => "\u{e81c}",
        "pintohome" | "pintohomefile" | "pintostartscreen" | "taskbarpin" => "\u{e718}",
        "undo" => "\u{e7a7}",
        _ => "",
    }
}

/// Show the menu at the pointer: that of the thing at `path`, or with `within` that of the
/// free room in the folder. `owner` gets `message` with the number of our command that was
/// chosen, or 0.
pub fn ask(owner: HWND, message: u32, path: PathBuf, spec: String, within: bool, aura: usize) {
    let owner = owner.0 as isize;
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
    }
    std::thread::spawn(move || {
        let Ok(exe) = std::env::current_exe() else { return };
        let Ok(mut child) = Command::new(exe).arg("--menu").arg(path).args([at.x.to_string(), at.y.to_string(), spec, if within { "in" } else { "of" }.into(), aura.to_string()]).spawn() else { return };
        unsafe {
            let _ = AllowSetForegroundWindow(child.id());
        }
        let chosen = child.wait().ok().and_then(|s| s.code()).filter(|c| (0..FIRST as i32).contains(c)).unwrap_or(0);
        unsafe {
            let _ = PostMessageW(HWND(owner as _), message, WPARAM(chosen as usize), LPARAM(0));
        }
    });
}

thread_local!(static SHOWN: RefCell<Option<IContextMenu>> = const { RefCell::new(None) });

/// The copy of the program that shows the menu. Returns the number of our command.
pub fn serve(args: &[String]) -> i32 {
    let [path, x, y, spec, place, aura] = args else { return 0 };
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = OleInitialize(None);
        let module = GetModuleHandleW(None).unwrap_or_default();
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(menu_proc), hInstance: module.into(), lpszClassName: w!("LucideskMenu"), ..Default::default() });
        let Ok(owner) = CreateWindowExW(WS_EX_TOOLWINDOW, w!("LucideskMenu"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, module, None) else { return 0 };
        let _ = ShowWindow(owner, SW_SHOW); // it has no size, but gets the keys
        let (items, theirs) = build(owner, path, spec, place == "in");
        SHOWN.with(|s| *s.borrow_mut() = theirs.clone());
        let at = POINT { x: x.parse().unwrap_or(0), y: y.parse().unwrap_or(0) };
        let look = theme::theme(aura.parse().unwrap_or(0));
        let chosen = popup::track(owner, items, at, &look, theme::may_move(), |menu, place| {
            theirs.as_ref().map(|t| opened(owner, HMENU(menu as _), place, t)).unwrap_or_default()
        }, || false);
        SHOWN.with(|s| s.borrow_mut().take());
        let _ = ShowWindow(owner, SW_HIDE);
        if let Some((_, exe)) = chosen.checked_sub(EDITORS).and_then(|i| editors(std::path::Path::new(path).is_dir()).into_iter().nth(i as usize)) {
            let _ = Command::new(exe).arg(path).spawn();
            return 0;
        }
        if chosen < FIRST {
            return chosen as i32;
        }
        if let Some(theirs) = theirs {
            let verb = (chosen - FIRST) as usize;
            let folder = HSTRING::from(path.as_str());
            let narrow = std::ffi::CString::new(path.as_str()).unwrap_or_default();
            let within = place == "in";
            let what = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: 0x4000 | 0x20000000 | 0x100, // Unicode, with a place, and not in the background
                hwnd: owner,
                lpVerb: PCSTR(verb as _),
                lpVerbW: PCWSTR(verb as _),
                // "Open a terminal here" has to know where here is.
                lpDirectory: if within { PCSTR(narrow.as_ptr().cast()) } else { PCSTR::null() },
                lpDirectoryW: if within { PCWSTR(folder.as_ptr()) } else { PCWSTR::null() },
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: at,
                ..Default::default()
            };
            let _ = theirs.InvokeCommand((&what as *const CMINVOKECOMMANDINFOEX).cast());
            stay();
        }
        0
    }
}

/// Some commands open windows in this process, such as Properties: wait until they close.
unsafe fn stay() {
    let began = std::time::Instant::now();
    let mut message = MSG::default();
    loop {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let mut open = false;
        let _ = EnumWindows(Some(ours), LPARAM(&mut open as *mut bool as isize));
        if !open && began.elapsed().as_secs() >= 3 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
}

unsafe extern "system" fn ours(w: HWND, found: LPARAM) -> BOOL {
    let mut process = 0;
    GetWindowThreadProcessId(w, Some(&mut process));
    if process == GetCurrentProcessId() && IsWindowVisible(w).as_bool() {
        *(found.0 as *mut bool) = true;
        return FALSE;
    }
    TRUE
}

/// Editors that are installed, whether or not they put themselves into the menu of Windows.
/// A folder has nothing to open in Notepad.
fn editors(folder: bool) -> Vec<(&'static str, PathBuf)> {
    let known = [("VS Code", "Code.exe", r"Microsoft VS Code\Code.exe"), ("Cursor", "Cursor.exe", r"cursor\Cursor.exe"), ("Notepad", "notepad.exe", "")];
    known.into_iter().filter(|k| !(folder && k.0 == "Notepad")).filter_map(|(name, exe, usual)| {
        let registered = || {
            let (mut text, mut size) = ([0u16; 512], 1024u32);
            unsafe { RegGetValueW(HKEY_CLASSES_ROOT, &HSTRING::from(format!(r"Applications\{exe}\shell\open\command")), None, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) }.ok().ok()?;
            let line = String::from_utf16_lossy(&text);
            Some(PathBuf::from(line.strip_prefix('"')?.split('"').next()?))
        };
        let places = [("LOCALAPPDATA", r"Programs\"), ("ProgramFiles", "")].into_iter().filter(|_| !usual.is_empty()).filter_map(|(v, more)| Some(PathBuf::from(std::env::var_os(v)?).join(more).join(usual)));
        let notepad = (name == "Notepad").then(|| std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("notepad.exe"))).flatten();
        registered().into_iter().chain(places).chain(notepad).find(|p| p.is_file()).map(|p| (name, p))
    }).collect()
}

/// Everything in the order it is shown: ours, with that of Windows where it belongs.
unsafe fn build(owner: HWND, path: &str, spec: &str, within: bool) -> (Vec<Item>, Option<IContextMenu>) {
    let theirs = offers(owner, path, within).ok();
    let mut all = Vec::new();
    for item in read_own(spec) {
        if item.id != THEIRS {
            all.push(item);
            continue;
        }
        if !within {
            let known = editors(std::path::Path::new(path).is_dir());
            all.extend(known.iter().enumerate().map(|(i, (name, _))| Item { sign: "\u{e70f}", ..Item::new(EDITORS + i as u32, &format!("Open with {name}")) }));
        }
        all.push(Item::line());
        if let Some((menu, theirs)) = &theirs {
            all.extend(read(owner, *menu, theirs, true));
        }
        all.push(Item::line());
    }
    // The terminal of Windows offers itself; ours is for when it does not.
    if all.iter().any(|i| i.id >= FIRST && i.text.contains("Terminal")) {
        all.retain(|i| i.id != crate::CMD_TERMINAL as u32);
    }
    popup::tidy(&mut all);
    (all, theirs.map(|t| t.1))
}

/// The menu Windows and the installed programs make for this.
unsafe fn offers(owner: HWND, path: &str, within: bool) -> Result<(HMENU, IContextMenu)> {
    let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
    let theirs: IContextMenu = if within {
        let folder: IShellFolder = item.BindToHandler(None, &BHID_SFObject)?;
        folder.CreateViewObject(owner)?
    } else {
        item.BindToHandler(None, &BHID_SFUIObject)?
    };
    let menu = CreatePopupMenu()?;
    let more = if GetKeyState(VK_SHIFT.0 as i32) < 0 { CMF_EXTENDEDVERBS } else { 0 };
    theirs.QueryContextMenu(menu, 0, FIRST, LAST, CMF_NORMAL | more)?;
    Ok((menu, theirs))
}

/// What we do ourselves does not need to be there twice.
const OURS: [&str; 10] = ["open", "cut", "copy", "delete", "rename", "paste", "refresh", "view", "arrange", "groupby"];

/// The entries of a menu of Windows, with their pictures.
unsafe fn read(owner: HWND, menu: HMENU, theirs: &IContextMenu, top: bool) -> Vec<Item> {
    let mut all = Vec::new();
    for i in 0..GetMenuItemCount(menu) {
        let mut text = [0u16; 260];
        let mut m = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_ID | MIIM_STRING | MIIM_SUBMENU | MIIM_STATE | MIIM_FTYPE | MIIM_BITMAP | MIIM_DATA, dwTypeData: PWSTR(text.as_mut_ptr()), cch: 259, ..Default::default() };
        if GetMenuItemInfoW(menu, i as u32, true, &mut m).is_err() {
            continue;
        }
        if m.fType.0 & MFT_SEPARATOR.0 != 0 {
            all.push(Item::line());
            continue;
        }
        let ours = (FIRST..=LAST).contains(&m.wID);
        let mut verb = [0u16; 128];
        if ours {
            // Not every program answers, and some only for the first letters of it.
            let _ = theirs.GetCommandString((m.wID - FIRST) as usize, GCS_VERBW, None, PSTR(verb.as_mut_ptr().cast()), 127);
        }
        let end = verb.iter().position(|&c| c == 0).unwrap_or(0);
        let verb = String::from_utf16_lossy(&verb[..end]).to_lowercase();
        if top && OURS.contains(&verb.as_str()) {
            continue;
        }
        let end = text.iter().position(|&c| c == 0).unwrap_or(0);
        let text = plain(&String::from_utf16_lossy(&text[..end]));
        if text.is_empty() {
            continue; // painted by its program only: there is nothing we could show
        }
        let mut item = Item::new(m.wID, &text);
        item.off = m.fState.0 & MFS_DISABLED.0 != 0;
        item.ticked = m.fState.0 & MFS_CHECKED.0 != 0;
        item.sign = sign_of(&verb);
        item.picture = match m.hbmpItem.0 as isize {
            -1 => theirs_painted(owner, menu, &m),
            0..=11 => None,
            _ => worker::bitmap_image(m.hbmpItem),
        };
        if !m.hSubMenu.is_invalid() {
            item.more = More::Theirs(m.hSubMenu.0 as isize, i);
        }
        all.push(item);
    }
    popup::tidy(&mut all);
    all
}

/// A menu in the menu: the program it belongs to fills it now. Some bring the rest a moment
/// later, so a very short one gets a second look.
unsafe fn opened(owner: HWND, menu: HMENU, place: i32, theirs: &IContextMenu) -> Vec<Item> {
    let look = || {
        if let Ok(two) = theirs.cast::<IContextMenu2>() {
            let _ = two.HandleMenuMsg(WM_INITMENUPOPUP, WPARAM(menu.0 as usize), LPARAM(place as isize));
        }
        read(owner, menu, theirs, false)
    };
    let began = std::time::Instant::now();
    let mut all = look();
    while all.len() < 2 && began.elapsed().as_millis() < 400 {
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
        all = look();
    }
    all
}

/// "&Open" is written "Open", and "Black && white" is "Black & white".
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        if c != '&' || letters.next_if_eq(&'&').is_some() {
            out.push(c);
        }
    }
    out
}

/// Some programs paint their little picture themselves.
unsafe fn theirs_painted(owner: HWND, menu: HMENU, m: &MENUITEMINFOW) -> Option<Image> {
    let mut size = MEASUREITEMSTRUCT { CtlType: ODT_MENU, itemID: m.wID, itemData: m.dwItemData, ..Default::default() };
    SendMessageW(owner, WM_MEASUREITEM, WPARAM(0), LPARAM(&mut size as *mut MEASUREITEMSTRUCT as isize));
    let side = size.itemHeight.max(size.itemWidth).clamp(16, 64) as i32;
    let image = worker::painted(side, |dc| {
        let draw = DRAWITEMSTRUCT { CtlType: ODT_MENU, itemID: m.wID, itemAction: ODA_DRAWENTIRE, hwndItem: HWND(menu.0), hDC: dc, rcItem: RECT { left: 0, top: 0, right: side, bottom: side }, itemData: m.dwItemData, ..Default::default() };
        SendMessageW(owner, WM_DRAWITEM, WPARAM(0), LPARAM(&draw as *const DRAWITEMSTRUCT as isize));
        true
    })?;
    image.pixels.iter().any(|p| p >> 24 > 8).then_some(image)
}

/// Submenus such as Open with are filled when they open, by the program they belong to.
unsafe extern "system" fn menu_proc(w: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if matches!(message, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        if let Some(theirs) = SHOWN.with(|s| s.borrow().clone()) {
            if let Ok(three) = theirs.cast::<IContextMenu3>() {
                let mut result = LRESULT(0);
                if three.HandleMenuMsg2(message, wp, lp, Some(&mut result)).is_ok() {
                    return if message == WM_MENUCHAR { result } else { LRESULT((message != WM_INITMENUPOPUP) as isize) };
                }
            } else if let Ok(two) = theirs.cast::<IContextMenu2>() {
                if two.HandleMenuMsg(message, wp, lp).is_ok() {
                    return LRESULT((message != WM_INITMENUPOPUP) as isize);
                }
            }
        }
    }
    DefWindowProcW(w, message, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(items: &[Item]) -> Vec<String> {
        items.iter().map(|i| if i.line { "-".into() } else { format!("{}{}{}", i.text, if i.picture.is_some() { " [picture]" } else if !i.sign.is_empty() { " [sign]" } else { "" }, if i.off { " (off)" } else { "" }) }).collect()
    }

    #[test]
    fn our_own_words() {
        let all = read_own("12=New folder\tCtrl+N|>View|*40=Large|41=Small|<|-|~|1=Quit");
        assert_eq!(all.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["New folder", "View", "", "", "Quit"]);
        assert!(matches!(&all[1].more, More::Ready(v) if v.len() == 2 && v[0].ticked && !v[1].ticked));
        assert!(all[2].line && all[3].id == THEIRS);
        assert_eq!((plain("Open &with").as_str(), plain("Black && white").as_str()), ("Open with", "Black & white"));
    }

    #[test]
    fn a_folder_and_a_file_offer_what_windows_offers() {
        unsafe {
            let _ = OleInitialize(None);
            let owner = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            let folder = std::env::current_dir().unwrap();
            for (path, within, what) in [(folder.clone(), false, "a folder"), (folder.join("Cargo.toml"), false, "a file"), (folder.clone(), true, "free room")] {
                let (all, theirs) = build(owner, &path.to_string_lossy(), "5=Open|~|10=Rename|11=Move to the Recycle Bin", within);
                let theirs = theirs.unwrap();
                println!("{what}: {:?}", show(&all));
                assert_eq!((all[0].text.as_str(), all.last().unwrap().text.as_str()), ("Open", "Move to the Recycle Bin"));
                assert!(all.len() > 4 && all.windows(2).all(|w| !(w[0].line && w[1].line)));
                assert_eq!(all.iter().filter(|t| t.text == "Open").count(), 1);
                // Fill the submenus the way the open menu does.
                for i in &all {
                    let More::Theirs(sub, place) = i.more else { continue };
                    println!("   {} -> {:?}", i.text, show(&opened(owner, HMENU(sub as _), place, &theirs)));
                }
            }
        }
    }
}
