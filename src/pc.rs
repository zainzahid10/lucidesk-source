//! This PC, the Network and the Recycle Bin: places that are not folders on a disk, and the
//! pictures we draw for them.
use crate::{
    canvas::{cut_box, mix, steps, Canvas},
    files::{size_text, Entry},
    theme::Theme,
    worker,
};
use std::path::{Path, PathBuf};
use windows::{
    core::*,
    Win32::{Storage::FileSystem::*, System::Com::CoTaskMemFree, System::SystemServices::*, UI::Shell::*, UI::WindowsAndMessaging::*},
};

pub const THIS_PC: &str = "shell:MyComputerFolder";
pub const NETWORK: &str = "shell:NetworkPlacesFolder";
pub const BIN: &str = "shell:RecycleBinFolder";
const NAMES: [(&str, &str); 3] = [(THIS_PC, "This PC"), (NETWORK, "Network"), (BIN, "Recycle Bin")];

pub fn is(path: &Path, what: &str) -> bool {
    path.as_os_str() == what
}

pub fn name(path: &Path) -> Option<&'static str> {
    NAMES.iter().find(|n| is(path, n.0)).map(|n| n.1)
}

/// `\\server` without a shared folder behind it.
fn server(path: &Path) -> bool {
    let p = path.to_string_lossy();
    p.strip_prefix(r"\\").is_some_and(|rest| !rest.trim_end_matches('\\').is_empty() && !rest.trim_end_matches('\\').contains('\\'))
}

/// Windows has to list it, and files cannot be put into it.
pub fn is_ours(path: &Path) -> bool {
    name(path).is_some() || server(path)
}

/// What a place lies in. Everything ends at This PC.
pub fn up(path: &Path) -> Option<PathBuf> {
    if is(path, THIS_PC) {
        return None;
    }
    if name(path).is_some() {
        return Some(THIS_PC.into());
    }
    if server(path) {
        return Some(NETWORK.into());
    }
    if let Some(p) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        return Some(p.into());
    }
    // `\\server\share` lies on its server, a drive in This PC.
    let text = path.to_string_lossy();
    let share = text.strip_prefix(r"\\").and_then(|rest| rest.split('\\').next());
    Some(share.map_or(THIS_PC.into(), |s| format!(r"\\{s}").into()))
}

pub fn list(path: &Path) -> std::result::Result<Vec<Entry>, String> {
    if is(path, THIS_PC) {
        return Ok(this_pc());
    }
    if !is_ours(path) {
        return worker::list_folder(path);
    }
    let mut all: Vec<Entry> = unsafe { items(path) }.map_err(|e| format!("Windows could not open this: {}", e.message()))?.into_iter().map(|i| i.0).collect();
    all.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase()));
    Ok(all)
}

pub fn space(path: &Path) -> Option<(u64, u64)> {
    let (mut all, mut free) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(path.as_os_str()), None, Some(&mut all), Some(&mut free)) }.ok()?;
    (all > 0).then_some((all, free))
}

/// The drives with what is left on them, then your folders, then the two other places.
fn this_pc() -> Vec<Entry> {
    let places = worker::places();
    let drives = places.iter().filter(|p| p.full.is_some()).filter_map(|p| {
        let (all, free) = space(&p.path)?;
        let root = HSTRING::from(p.path.as_os_str());
        let (mut label, mut system) = ([0u16; 64], [0u16; 32]);
        let read = |b: &[u16]| String::from_utf16_lossy(b).trim_end_matches('\0').to_string();
        let kind = unsafe {
            let _ = GetVolumeInformationW(&root, Some(&mut label), None, None, None, Some(&mut system));
            match GetDriveTypeW(&root) {
                2 => "Removable",
                4 => "Network drive",
                5 => "Disc",
                _ => "Local disk",
            }
        };
        let label = Some(read(&label)).filter(|l| !l.is_empty()).unwrap_or(kind.into());
        let about = format!("{} free of {}\n{kind}  ·  {}", size_text(free), size_text(all), read(&system));
        Some(Entry { name: format!("{label} ({})", p.path.display().to_string().trim_end_matches('\\')), path: p.path.clone(), folder: true, about, full: Some((all - free) as f32 / all as f32), ..Default::default() })
    });
    let rest = places.iter().filter(|p| p.full.is_none() && !is(&p.path, THIS_PC)).map(|p| Entry { name: p.name.clone(), path: p.path.clone(), folder: true, size: if is(&p.path, BIN) { bin_count() } else { 0 }, mark: p.icon, ..Default::default() });
    drives.chain(rest).collect()
}

/// How many things lie in the Recycle Bin.
pub fn bin_count() -> u64 {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(None, &mut info) }.map_or(0, |_| info.i64NumItems.max(0) as u64)
}

unsafe fn items(path: &Path) -> Result<Vec<(Entry, IShellItem)>> {
    let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
    let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
    let mut all = Vec::new();
    loop {
        let mut item = [None];
        if list.Next(&mut item, None).is_err() {
            break;
        }
        let [Some(item)] = item else { break };
        let text = |kind| -> Option<String> {
            let p: PWSTR = item.GetDisplayName(kind).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s
        };
        let (Some(name), Some(at)) = (text(SIGDN_NORMALDISPLAY), text(SIGDN_FILESYSPATH).or_else(|| text(SIGDN_DESKTOPABSOLUTEPARSING))) else { continue };
        // A zip file calls itself a folder and a file at once.
        let kind = item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM).unwrap_or_default();
        let folder = kind.contains(SFGAO_FOLDER) && !kind.contains(SFGAO_STREAM);
        let size = if folder || is(path, NETWORK) { 0 } else { std::fs::metadata(&at).map_or(0, |m| m.len()) };
        // In the Recycle Bin the name is all of the path it had, without its ending.
        let (mut name, mut about) = (name, String::new());
        if is(path, BIN) {
            if let Some((from, last)) = name.clone().rsplit_once('\\') {
                (about, name) = (from.into(), last.into());
            }
            let end = Path::new(&at).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            if !folder && !name.to_lowercase().ends_with(&end.to_lowercase()) {
                name += &end;
            }
        }
        all.push((Entry { name, about, path: at.into(), folder, size, online_only: !is(path, BIN), ..Default::default() }, item));
    }
    Ok(all)
}

/// Put something from the Recycle Bin back where it was.
pub fn restore(path: &Path) -> std::result::Result<(), String> {
    let run = || -> Result<bool> {
        unsafe {
            let Some((_, item)) = items(Path::new(BIN))?.into_iter().find(|i| i.0.path == path) else { return Ok(false) };
            let menu: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject)?;
            let all = CreatePopupMenu()?;
            let filled = menu.QueryContextMenu(all, 0, 1, 0x7fff, CMF_NORMAL);
            let done = filled.and_then(|_| menu.InvokeCommand(&CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, lpVerb: s!("undelete"), nShow: SW_SHOWNORMAL.0, ..Default::default() }));
            let _ = DestroyMenu(all);
            done.map(|_| true)
        }
    };
    match run() {
        Ok(true) => Ok(()),
        Ok(false) => Err("It is not in the Recycle Bin any more".into()),
        Err(e) => Err(format!("Windows could not put it back: {}", e.message())),
    }
}

/// Windows asks first; it cannot be undone.
pub fn empty_bin() -> std::result::Result<(), String> {
    // "Cancel" is no error worth telling.
    let _ = unsafe { SHEmptyRecycleBinW(None, None, 0) };
    Ok(())
}

impl Canvas {
    #[allow(clippy::too_many_arguments)]
    /// Our picture for one of the three places. `full` lights the Recycle Bin from inside.
    pub fn emblem(&mut self, what: &Path, cx: f32, cy: f32, size: f32, lit: f32, full: bool, t: &Theme) {
        let t = *t;
        let aa = 2.0 / size;
        let lit = steps(lit);
        let key = (lit * 24.0) as u32 * 2 + full as u32;
        let cover = move |d: f32| (0.5 - d / aa).clamp(0.0, 1.0);
        let line = move |d: f32, wide: f32| cover(d.abs() - wide);
        let dark = move |warm, v: f32| mix(mix(0x1d1730, warm, 90), 0x0b0914, ((v * 0.5 + 0.5).clamp(0.0, 1.0) * 170.0) as u32);
        let by = |k: f32| (k.clamp(0.0, 1.0) * 255.0) as u32;
        if is(what, THIS_PC) {
            self.stamp(("this pc", key), &t, (cx, cy), size, |u, v| {
                let warm = t.heat(u * 0.5 + 0.5);
                let frame = cut_box(u, v + 0.16, 0.94, 0.62, 0.30);
                if cover(frame) > 0.0 {
                    // On its screen the same planet rises as on the desktop.
                    let planet = u.hypot(v - 1.02) - 0.92;
                    let glow = (1.0 - planet.max(0.0) * 2.4).max(0.0).powi(2) * (0.55 + 0.45 * lit);
                    let sky = if planet < 0.0 { 0x07060d } else { mix(0x120e20, warm, by(glow)) };
                    let sky = mix(sky, mix(warm, 0xffffff, 120), by(line(planet, 0.8 * aa)));
                    let edge = line(frame + 1.6 * aa, 1.1 * aa);
                    return (mix(sky, warm, by(edge)), cover(frame));
                }
                let stand = cut_box(u, v - 0.58, 0.10, 0.16, 0.0).min(cut_box(u, v - 0.78, 0.46, 0.07, 0.08));
                (mix(dark(warm, v), warm, 150), cover(stand))
            });
        } else if is(what, NETWORK) {
            let nodes = [(0.0f32, -0.70f32), (0.66, 0.48), (-0.66, 0.48)];
            self.stamp(("network", key), &t, (cx, cy), size, |u, v| {
                let warm = t.heat(u * 0.5 + 0.5);
                let ball = |(a, b): (f32, f32), r: f32| (u - a).hypot(v - b) - r;
                let near = nodes.iter().map(|n| ball(*n, 0.23)).fold(f32::MAX, f32::min);
                let middle = ball((0.0, 0.08), 0.30);
                if cover(middle) > 0.0 {
                    let light = (1.0 - (u + 0.10).hypot(v - 0.0) / 0.42).clamp(0.0, 1.0);
                    return (mix(warm, 0xffffff, by(light * (0.5 + 0.3 * lit))), cover(middle));
                }
                if cover(near) > 0.0 {
                    return (mix(dark(warm, v), warm, by(0.35 + line(near + 1.6 * aa, 1.1 * aa))), cover(near));
                }
                let link = nodes.iter().map(|(a, b)| {
                    let (dx, dy, px, py) = (*a, b - 0.08, u, v - 0.08);
                    let k = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    (px - dx * k).hypot(py - dy * k)
                }).fold(f32::MAX, f32::min);
                let orbit = line(u.hypot(v - 0.08) - 0.80, 0.7 * aa) * 0.45;
                (warm, cover(link - 0.045).max(orbit))
            });
        } else {
            self.stamp(("bin", key), &t, (cx, cy), size, |u, v| {
                let warm = t.heat(u * 0.5 + 0.5);
                let lid = cut_box(u, v + 0.62, 0.74, 0.09, 0.10).min(cut_box(u, v + 0.78, 0.24, 0.08, 0.08));
                if cover(lid) > 0.0 {
                    return (mix(dark(warm, v), warm, 170), cover(lid));
                }
                let body = (u.abs() - (0.62 - 0.14 * (v + 0.44))).max((v - 0.19).abs() - 0.63).max((u + v - 1.12) * std::f32::consts::FRAC_1_SQRT_2);
                if cover(body) == 0.0 {
                    return (0, 0.0);
                }
                // Glass with ribs; what lies in it glows.
                let level = if full { ((v + 0.10 - 0.06 * (u * 9.0).sin()) * 5.0).clamp(0.0, 1.0) } else { 0.0 };
                let glass = mix(dark(warm, v), mix(warm, 0xffffff, 40), by(level * (0.70 + 0.25 * lit)));
                let rib = [-0.27f32, 0.0, 0.27].iter().map(|r| (u - r * (1.0 - 0.16 * (v + 0.4))).abs()).fold(f32::MAX, f32::min);
                let rib = if (-0.24..0.60).contains(&v) { cover(rib - 0.025) * 0.55 } else { 0.0 };
                (mix(glass, mix(warm, 0xffffff, 70), by(rib.max(line(body + 1.6 * aa, 1.1 * aa)))), cover(body))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::*;

    #[test]
    fn everything_leads_to_this_pc() {
        let all = |p: &str| {
            let mut way = vec![];
            let mut at = PathBuf::from(p);
            while let Some(next) = up(&at) {
                way.push(next.display().to_string());
                at = next;
                assert!(way.len() < 9, "{way:?}");
            }
            way
        };
        assert_eq!(all(r"D:\Work\Plans"), [r"D:\Work", r"D:\", THIS_PC]);
        assert_eq!(all(BIN), [THIS_PC]);
        assert_eq!(all(r"\\nas\films\old"), [r"\\nas\films\", r"\\nas", NETWORK, THIS_PC]);
        assert!(is_ours(Path::new(r"\\nas")) && !is_ours(Path::new(r"\\nas\films")) && !is_ours(Path::new(r"C:\")));
    }

    #[test]
    fn lists_the_drives_of_this_computer() {
        let all = list(Path::new(THIS_PC)).unwrap();
        let c = all.iter().find(|e| e.path == Path::new("C:\\")).unwrap();
        println!("{} | {} | {:?}", c.name, c.about.replace('\n', " | "), c.full);
        assert!(c.name.ends_with("(C:)") && c.about.contains("free of") && c.full.is_some_and(|f| f > 0.0 && f <= 1.0));
        assert!(all.iter().any(|e| is(&e.path, BIN)) && all.iter().any(|e| is(&e.path, NETWORK)));
    }

    #[test]
    fn back_out_of_the_recycle_bin() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        // Beside the program, on a drive that has a Recycle Bin.
        let dir = std::env::current_dir().unwrap().join("target").join(format!("bin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("lucidesk test {}.txt", std::process::id()));
        std::fs::write(&file, "hello").unwrap();
        worker::change(worker::Change::Delete(file.clone())).unwrap();
        assert!(!file.exists());
        let all = list(Path::new(BIN)).unwrap();
        let there = all.iter().find(|e| Some(e.name.as_str()) == file.file_name().and_then(|n| n.to_str())).expect("not in the bin");
        assert_eq!(Path::new(&there.about), dir);
        assert!(there.path != file && there.size == 5 && bin_count() > 0);
        restore(&there.path).unwrap();
        let began = std::time::Instant::now();
        while !file.exists() && began.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "hello");
        std::fs::remove_dir_all(&dir).unwrap();
        // What a broken run of this test left behind
        for e in all.iter().filter(|e| e.name.starts_with("lucidesk test ") && e.path != there.path) {
            restore(&e.path).unwrap();
        }
    }
}
