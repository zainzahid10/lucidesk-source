//! Everything that can be slow: listing apps, loading icons and starting apps.
//! It has its own thread, so an app that hangs never freezes the bar.
use crate::{
    canvas::{header, Canvas, Image},
    files::{Entry, Place},
    pc,
};
use std::{
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{mpsc, Mutex},
};
use windows::{
    core::*,
    Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS}, Storage::FileSystem::*, System::Threading::{WaitForMultipleObjects, INFINITE}, Storage::EnhancedStorage::PKEY_AppUserModel_ID, System::Com::*, UI::Shell::PropertiesSystem::*, UI::Shell::*, UI::WindowsAndMessaging::*},
};

pub enum Job {
    ListApps,
    AppIcon(String, i32),
    WindowIcon(isize, i32),
    Launch(String),
    /// A picture of a window, at most this wide.
    Capture(isize, i32, Why),
    Change(Change),
    Places,
    /// Read a folder for the window with this id.
    List(isize, PathBuf),
    Preview(isize, PathBuf, i32, bool),
    /// Show a file in the File Explorer of Windows.
    Reveal(PathBuf),
    /// What lies on the desktop.
    Desktop,
    DeskIcon(PathBuf, i32, bool),
    /// Open a file, a folder or a Windows page the way a double click does.
    Open(String),
}

#[derive(PartialEq)]
pub struct App {
    pub name: String,
    pub id: String,
}

pub enum Done {
    Apps(Vec<App>),
    AppIcon(String, Option<Image>),
    WindowIcon(isize, Option<Image>),
    Places(Vec<Place>),
    Listed(isize, PathBuf, std::result::Result<Vec<Entry>, String>),
    Preview(isize, PathBuf, Option<Image>),
    Capture(isize, Option<Image>, RECT, Why),
    Desktop(Vec<Entry>),
    DeskIcon(PathBuf, Option<Image>),
    /// A change to files is over; the folder may look different now.
    Changed(std::result::Result<Option<String>, String>),
    Failed(String),
}

/// What the picture of a window is for.
#[derive(Clone, Copy, PartialEq)]
pub enum Why {
    Hub,
    Minimize,
    Close,
}

pub enum Change {
    Copy(Vec<PathBuf>, PathBuf),
    Move(Vec<PathBuf>, PathBuf),
    Rename(PathBuf, String),
    /// Into the Recycle Bin
    Delete(PathBuf),
    NewFolder(PathBuf),
    /// Out of the Recycle Bin
    Restore(PathBuf),
    EmptyBin,
}

/// The folders our windows show: previews for any other are no longer needed.
pub static OPEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
pub static DONE: Mutex<Vec<Done>> = Mutex::new(Vec::new());

/// Results go to `DONE`, and `message` tells the window to fetch them.
pub fn start(window: isize, message: u32) -> mpsc::Sender<Job> {
    let (send, jobs) = mpsc::channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        for job in jobs {
            let done = match job {
                Job::ListApps => Done::Apps(list_apps().unwrap_or_default()),
                Job::AppIcon(id, size) => {
                    let icon = app_icon(&id, size).ok();
                    Done::AppIcon(id, icon)
                }
                Job::WindowIcon(w, size) => Done::WindowIcon(w, window_icon(HWND(w as _), size)),
                Job::Launch(id) => match launch(&id) {
                    true => continue,
                    false => Done::Failed(id),
                },
                Job::Capture(w, wide, why) => {
                    let (image, frame) = capture(HWND(w as _), wide);
                    Done::Capture(w, image, frame, why)
                }
                Job::Change(c) => Done::Changed(change(c)),
                Job::Places => Done::Places(places()),
                Job::List(w, path) if pc::is_ours(&path) => {
                    // The network can take its time; nothing else has to wait for it.
                    std::thread::spawn(move || {
                        unsafe {
                            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                        }
                        let entries = pc::list(&path);
                        DONE.lock().unwrap().push(Done::Listed(w, path, entries));
                        unsafe {
                            let _ = PostMessageW(HWND(window as _), message, WPARAM(0), LPARAM(0));
                            CoUninitialize();
                        }
                    });
                    continue;
                }
                Job::List(w, path) => {
                    let entries = list_folder(&path);
                    Done::Listed(w, path, entries)
                }
                Job::Preview(w, path, size, icon_only) => {
                    if !OPEN.lock().unwrap().iter().any(|p| Some(p.as_path()) == path.parent() || pc::is_ours(p)) {
                        continue;
                    }
                    let image = shell_image(&HSTRING::from(path.as_os_str()), size, icon_only).ok();
                    Done::Preview(w, path, image)
                }
                Job::Desktop => Done::Desktop(desktop()),
                Job::DeskIcon(path, size, icon_only) => {
                    let image = shell_image(&HSTRING::from(path.as_os_str()), size, icon_only).ok();
                    Done::DeskIcon(path, image)
                }
                Job::Reveal(path) => {
                    // A Windows path cannot hold a quote, so it cannot end the argument early.
                    let what = HSTRING::from(format!("/select,\"{}\"", path.display()));
                    unsafe {
                        ShellExecuteW(None, None, w!("explorer.exe"), &what, None, SW_SHOWNORMAL);
                    }
                    continue;
                }
                Job::Open(what) => {
                    open(&HSTRING::from(what));
                    continue;
                }
            };
            DONE.lock().unwrap().push(done);
            unsafe {
                let _ = PostMessageW(HWND(window as _), message, WPARAM(0), LPARAM(0));
            }
        }
    });
    send
}

/// The same list the Windows Start menu shows, Store apps included.
pub fn list_apps() -> Result<Vec<App>> {
    let mut apps = Vec::new();
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut item = [None];
            if items.Next(&mut item, None).is_err() {
                break;
            }
            let [Some(item)] = item else { break };
            let text = |kind| -> Option<String> {
                let p = item.GetDisplayName(kind).ok()?;
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0 as _));
                s
            };
            if let (Some(name), Some(id)) = (text(SIGDN_NORMALDISPLAY), text(SIGDN_PARENTRELATIVEPARSING)) {
                apps.push(App { name, id });
            }
        }
    }
    apps.sort_by_cached_key(|a| a.name.to_lowercase());
    Ok(apps)
}

pub fn places() -> Vec<Place> {
    let known = [
        (FOLDERID_Profile, "Home", "\u{e80f}", 0x5b9dff),
        (FOLDERID_Desktop, "Desktop", "\u{e7f4}", 0x37b6a4),
        (FOLDERID_Documents, "Documents", "\u{e8a5}", 0x7c8cff),
        (FOLDERID_Downloads, "Downloads", "\u{e896}", 0x3fb950),
        (FOLDERID_Pictures, "Pictures", "\u{e91b}", 0xe08a3c),
        (FOLDERID_Music, "Music", "\u{e8d6}", 0xe0609a),
        (FOLDERID_Videos, "Videos", "\u{e714}", 0xa777e3),
    ];
    let ours = |path: &str, icon, color| Place { name: pc::name(Path::new(path)).unwrap_or_default().into(), path: path.into(), icon, color, full: None };
    let mut places = vec![ours(pc::THIS_PC, "\u{e977}", 0xff7a9c)];
    places.extend(known
        .iter()
        .filter_map(|(id, name, icon, color)| unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let path = p.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(p.0 as _));
            Some(Place { name: name.to_string(), path: path?, icon, color: *color, full: None })
        }));
    places.push(ours(pc::NETWORK, "\u{e968}", 0x4cc2ff));
    places.push(ours(pc::BIN, "\u{e74d}", 0xb9b3cf));
    let drives = unsafe { GetLogicalDrives() };
    for letter in (0..26u8).filter(|i| drives >> i & 1 == 1).map(|i| (b'A' + i) as char) {
        let path = PathBuf::from(format!("{letter}:\\"));
        // A drive without a disk in it has no size and is left out.
        if let Some((all, free)) = pc::space(&path) {
            places.push(Place { name: format!("Drive {letter}"), path, icon: "\u{eda2}", color: 0x8a93a6, full: Some((all - free) as f32 / all as f32) });
        }
    }
    places
}

pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0 as _));
        path
    }
}

/// Yours, those for all users, and three places that are no folders.
fn desktop() -> Vec<Entry> {
    let place = |path: &str, size| Entry { name: pc::name(Path::new(path)).unwrap_or_default().into(), path: path.into(), size, ..Default::default() };
    let mut all = vec![place(pc::THIS_PC, 0), place(pc::NETWORK, 0), place(pc::BIN, pc::bin_count())];
    for folder in [FOLDERID_Desktop, FOLDERID_PublicDesktop].iter().filter_map(known_folder) {
        for e in list_folder(&folder).unwrap_or_default() {
            if !all.iter().any(|o| o.name == e.name) {
                all.push(e);
            }
        }
    }
    all
}

/// Send `message` whenever something on the desktop changes.
pub fn watch_desktop(window: isize, message: u32) {
    std::thread::spawn(move || unsafe {
        let kinds = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_ATTRIBUTES;
        let watched: Vec<HANDLE> = [FOLDERID_Desktop, FOLDERID_PublicDesktop].iter().filter_map(known_folder).filter_map(|p| FindFirstChangeNotificationW(&HSTRING::from(p.as_os_str()), false, kinds).ok()).collect();
        while !watched.is_empty() {
            let i = WaitForMultipleObjects(&watched, false, INFINITE).0 as usize;
            let Some(handle) = watched.get(i) else { return };
            std::thread::sleep(std::time::Duration::from_millis(250)); // a copy is many changes
            if FindNextChangeNotification(*handle).is_err() || PostMessageW(HWND(window as _), message, WPARAM(0), LPARAM(0)).is_err() {
                return;
            }
        }
    });
}

fn app_path(id: &str) -> HSTRING {
    HSTRING::from(format!("shell:AppsFolder\\{id}"))
}

/// Folders first, then by name with numbers in order (file 2 before file 10).
pub fn list_folder(path: &Path) -> std::result::Result<Vec<Entry>, String> {
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    const FOLDER: u32 = 0x10;
    const ONLINE: u32 = 0x1000 | 0x40000 | 0x400000; // offline, recall on open, recall on read
    let read = std::fs::read_dir(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => "Windows does not let you open this folder".to_string(),
        std::io::ErrorKind::NotFound => "This folder is not there any more".to_string(),
        _ => format!("Could not open this folder: {e}"),
    })?;
    let mut list: Vec<Entry> = read
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let kind = m.file_attributes();
            (kind & (HIDDEN | SYSTEM) == 0).then(|| Entry {
                name: e.file_name().to_string_lossy().into_owned(),
                path: e.path(),
                folder: kind & FOLDER != 0,
                size: m.file_size(),
                modified: m.modified().ok(),
                online_only: kind & ONLINE != 0,
                ..Default::default()
            })
        })
        .collect();
    let wide: std::collections::HashMap<PathBuf, HSTRING> = list.iter().map(|e| (e.path.clone(), HSTRING::from(e.name.as_str()))).collect();
    list.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| unsafe { StrCmpLogicalW(&wide[&a.path], &wide[&b.path]) }.cmp(&0)));
    Ok(list)
}

pub fn app_icon(id: &str, size: i32) -> Result<Image> {
    shell_image(&app_path(id), size, true)
}

/// The icon Windows shows for something, or a preview of what is in it.
fn shell_image(name: &HSTRING, size: i32, icon_only: bool) -> Result<Image> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(name, None)?;
        let bitmap = item.GetImage(SIZE { cx: size, cy: size }, if icon_only { SIIGBF_ICONONLY } else { SIIGBF_RESIZETOFIT })?;
        let image = bitmap_image(bitmap);
        let _ = DeleteObject(bitmap);
        image.ok_or(E_FAIL.into())
    }
}

/// A copy of a bitmap of somebody else.
pub fn bitmap_image(bitmap: HBITMAP) -> Option<Image> {
    unsafe {
        let mut info = BITMAP::default();
        GetObjectW(bitmap, size_of::<BITMAP>() as i32, Some((&mut info as *mut BITMAP).cast()));
        let (width, height) = (info.bmWidth.clamp(1, 1024), info.bmHeight.abs().clamp(1, 1024));
        let dc = CreateCompatibleDC(None);
        let mut pixels = vec![0u32; (width * height) as usize];
        let rows = GetDIBits(dc, bitmap, 0, height as u32, Some(pixels.as_mut_ptr().cast()), &mut header(width, height), DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        if rows == 0 {
            return None;
        }
        if pixels.iter().all(|p| p >> 24 == 0) {
            pixels.iter_mut().for_each(|p| *p |= 0xff000000); // a photo without transparency
        }
        premultiply(&mut pixels);
        Some(Image { width, height, pixels })
    }
}

/// Some icons arrive with colours already scaled by their transparency, some do not.
fn premultiply(pixels: &mut [u32]) {
    let parts = |p: u32| [p >> 16 & 255, p >> 8 & 255, p & 255];
    if pixels.iter().all(|&p| parts(p).iter().all(|&c| c <= p >> 24)) {
        return;
    }
    for p in pixels {
        let alpha = *p >> 24;
        let [r, g, b] = parts(*p).map(|c| (c * alpha + 127) / 255);
        *p = alpha << 24 | r << 16 | g << 8 | b;
    }
}

fn window_icon(w: HWND, size: i32) -> Option<Image> {
    unsafe {
        // Store apps show a frame without an icon of its own; ask for the app's.
        let id = SHGetPropertyStoreForWindow::<_, IPropertyStore>(w).and_then(|s| s.GetValue(&PKEY_AppUserModel_ID)).map(|v| v.to_string()).unwrap_or_default();
        let mut class = [0u16; 64];
        let n = GetClassNameW(w, &mut class) as usize;
        if String::from_utf16_lossy(&class[..n]) == "ApplicationFrameWindow" {
            if let Ok(icon) = app_icon(&id, size) {
                return Some(icon);
            }
        }
        let ask = |kind: u32| {
            let mut icon = 0usize;
            SendMessageTimeoutW(w, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG, 200, Some(&mut icon));
            icon
        };
        let icon = [ICON_BIG, ICON_SMALL2, ICON_SMALL].into_iter().map(ask).find(|&i| i != 0);
        let icon = icon.or_else(|| [GCLP_HICON, GCLP_HICONSM].into_iter().map(|k| GetClassLongPtrW(w, k)).find(|&i| i != 0));
        match icon {
            Some(icon) => draw_icon(HICON(icon as _), size),
            None => app_icon(&id, size).ok(),
        }
    }
}

/// The icon stays the other app's: this makes a copy.
fn draw_icon(icon: HICON, size: i32) -> Option<Image> {
    painted(size, |dc| unsafe { DrawIconEx(dc, 0, 0, icon, size, size, 0, None, DI_NORMAL).is_ok() })
}

/// What somebody paints, with its transparency.
pub fn painted(size: i32, paint: impl Fn(HDC) -> bool) -> Option<Image> {
    // Drawn on black and on white, the difference is the transparency.
    let on = |back: u32| unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &header(size, size), DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let old = SelectObject(dc, bitmap);
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        pixels.fill(back);
        let ok = paint(dc);
        let _ = GdiFlush();
        let copy = pixels.to_vec();
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(dc);
        ok.then_some(copy)
    };
    let (black, white) = (on(0)?, on(0xffffff)?);
    let pixels = black.iter().zip(&white).map(|(&b, &w)| {
        let alpha = 255 - ((w >> 8 & 255).saturating_sub(b >> 8 & 255));
        b & 0xffffff | alpha << 24
    });
    Some(Image { width: size, height: size, pixels: pixels.collect() })
}

/// Windows does the work, with its own progress, questions and Undo in Explorer.
pub fn change(c: Change) -> std::result::Result<Option<String>, String> {
    match &c {
        Change::Restore(p) => return pc::restore(p).map(|_| None),
        Change::EmptyBin => return pc::empty_bin().map(|_| None),
        _ => {}
    }
    let run = || -> Result<(bool, Option<String>)> {
        unsafe {
            let work: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            let item = |p: &Path| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p.as_os_str()), None);
            let mut flags = FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR;
            let mut name = None;
            match &c {
                Change::Copy(from, to) | Change::Move(from, to) => {
                    let into = item(to)?;
                    let moving = matches!(c, Change::Move(..));
                    for p in from {
                        let here = p.parent() == Some(to.as_path());
                        if moving && here {
                            continue; // it is there already
                        }
                        if here {
                            flags |= FOF_RENAMEONCOLLISION; // a copy beside the original
                        } else {
                            name = p.file_name().map(|n| n.to_string_lossy().into_owned());
                        }
                        if moving { work.MoveItem(&item(p)?, &into, None, None)? } else { work.CopyItem(&item(p)?, &into, None, None)? }
                    }
                }
                Change::Rename(p, new) => {
                    work.RenameItem(&item(p)?, &HSTRING::from(new.as_str()), None)?;
                    name = Some(new.clone());
                }
                Change::Delete(p) => {
                    // Into the Recycle Bin; Windows asks before it deletes for good.
                    flags |= FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING;
                    work.DeleteItem(&item(p)?, None)?;
                }
                Change::NewFolder(at) => {
                    let new = (1..).map(|n| if n == 1 { "New folder".to_string() } else { format!("New folder ({n})") }).find(|n| !at.join(n).exists()).unwrap_or_default();
                    work.NewItem(&item(at)?, FILE_ATTRIBUTE_DIRECTORY.0, &HSTRING::from(new.as_str()), None, None)?;
                    name = Some(new);
                }
                Change::Restore(_) | Change::EmptyBin => {}
            }
            work.SetOperationFlags(FILEOPERATION_FLAGS(flags.0) | FOFX_RECYCLEONDELETE)?;
            match work.PerformOperations() {
                Err(e) if e.code() == E_UNEXPECTED => return Ok((true, None)), // there was nothing to do
                done => done?,
            }
            Ok((!work.GetAnyOperationsAborted()?.as_bool(), name))
        }
    };
    match run() {
        Ok((true, name)) => Ok(name),
        Ok((false, _)) => Err("It was stopped before it was finished".into()),
        Err(e) => Err(format!("Windows could not do that: {}", e.message())),
    }
}

/// What a window looks like, even when another one covers it.
fn capture(w: HWND, wide: i32) -> (Option<Image>, RECT) {
    unsafe {
        let (mut all, mut frame) = (RECT::default(), RECT::default());
        let _ = GetWindowRect(w, &mut all);
        if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut frame as *mut RECT).cast(), size_of::<RECT>() as u32).is_err() {
            frame = all;
        }
        let (fw, fh) = (frame.right - frame.left, frame.bottom - frame.top);
        if IsIconic(w).as_bool() || IsHungAppWindow(w).as_bool() || !(8..8000).contains(&fw) || !(8..8000).contains(&fh) {
            return (None, frame);
        }
        let draw = || -> Result<Image> {
            let big = Canvas::new(all.right - all.left, all.bottom - all.top, 96)?;
            if !PrintWindow(w, big.dc(), PRINT_WINDOW_FLAGS(2)).as_bool() {
                return Err(E_FAIL.into());
            }
            let scale = (wide as f32 / fw as f32).min(1.0);
            let (nw, nh) = (((fw as f32 * scale) as i32).max(1), ((fh as f32 * scale) as i32).max(1));
            let mut small = Canvas::new(nw, nh, 96)?;
            SetStretchBltMode(small.dc(), HALFTONE);
            let _ = StretchBlt(small.dc(), 0, 0, nw, nh, big.dc(), frame.left - all.left, frame.top - all.top, fw, fh, SRCCOPY);
            let pixels: Vec<u32> = small.pixels().iter().map(|p| p | 0xff000000).collect();
            Ok(Image { width: nw, height: nh, pixels })
        };
        let image = draw().ok().filter(|i| i.pixels.iter().any(|p| p & 0xffffff != 0));
        (image, frame)
    }
}

fn launch(id: &str) -> bool {
    open(&app_path(id))
}

fn open(what: &HSTRING) -> bool {
    unsafe { ShellExecuteW(None, None, what, None, None, SW_SHOWNORMAL).0 as usize > 32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_apps_of_this_computer() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let apps = list_apps().unwrap();
        assert!(apps.len() > 20 && apps.iter().all(|a| !a.name.is_empty() && !a.id.is_empty()));
        let shown = apps.iter().take(20).filter(|a| app_icon(&a.id, 32).is_ok_and(|i| i.pixels.iter().any(|p| p >> 24 != 0))).count();
        assert!(shown >= 18, "{shown} of 20 icons");
    }

    #[test]
    fn reads_a_folder() {
        let dir = std::env::temp_dir().join(format!("lucidesk-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("zebra")).unwrap();
        for name in ["file 10.txt", "file 2.txt", "Ünï.txt"] {
            std::fs::write(dir.join(name), "hello").unwrap();
        }
        let list = list_folder(&dir).unwrap();
        assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["zebra", "file 2.txt", "file 10.txt", "Ünï.txt"]);
        assert_eq!((list[0].folder, list[1].size), (true, 5));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(list_folder(&dir).unwrap_err().contains("not there"));
    }

    #[test]
    fn changes_files_the_way_windows_does() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        // Beside the program, on a drive that has a Recycle Bin.
        let root = std::env::current_dir().unwrap().join("target").join(format!("change-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let file = a.join("one.txt");
        std::fs::write(&file, "hello").unwrap();
        assert_eq!(change(Change::Copy(vec![file.clone()], b.clone())), Ok(Some("one.txt".into())));
        assert_eq!(std::fs::read_to_string(b.join("one.txt")).unwrap(), "hello");
        change(Change::Copy(vec![file.clone()], a.clone())).unwrap(); // a second one beside it
        assert_eq!(std::fs::read_dir(&a).unwrap().count(), 2);
        assert_eq!(change(Change::Rename(file.clone(), "two.txt".into())), Ok(Some("two.txt".into())));
        assert!(!file.exists() && a.join("two.txt").exists());
        change(Change::Move(vec![a.join("two.txt")], b.clone())).unwrap();
        assert!(!a.join("two.txt").exists() && b.join("two.txt").exists());
        change(Change::Move(vec![b.join("two.txt")], b.clone())).unwrap(); // nothing to do
        change(Change::NewFolder(b.clone())).unwrap();
        assert_eq!(change(Change::NewFolder(b.clone())), Ok(Some("New folder (2)".into())));
        assert!(b.join("New folder").is_dir() && b.join("New folder (2)").is_dir());
        change(Change::Delete(b.join("two.txt"))).unwrap();
        assert!(!b.join("two.txt").exists() && b.join("one.txt").exists());
        assert!(change(Change::Rename(b.join("missing.txt"), "x".into())).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn scales_colours_once() {
        let mut straight = [0x80ff0000, 0xff102030, 0x00ffffff];
        premultiply(&mut straight);
        assert_eq!(straight, [0x80800000, 0xff102030, 0]);
        premultiply(&mut straight);
        assert_eq!(straight, [0x80800000, 0xff102030, 0]);
    }

    #[test]
    fn copies_an_icon() {
        let icon = draw_icon(unsafe { LoadIconW(None, IDI_APPLICATION).unwrap() }, 32).unwrap();
        assert!(icon.pixels.iter().any(|p| p >> 24 == 255));
        assert!(draw_icon(HICON::default(), 32).is_none());
    }
}
