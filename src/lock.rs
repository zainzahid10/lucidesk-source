//! The lock screen in the same clothes. Windows keeps its own clock and its own sign-in, and
//! nobody else may draw there; what a program may do is choose the picture behind them.
use crate::{desk, gpu, theme, with};
use std::path::{Path, PathBuf};
use windows::{
    core::*,
    Storage::StorageFile,
    System::UserProfile::LockScreen,
    Win32::{
        Foundation::*,
        Graphics::Imaging::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::WindowsAndMessaging::*,
    },
};

fn beside(name: &str) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(name))
}

/// The picture that was there before ours.
fn before() -> Option<PathBuf> {
    beside("lock-before.img")
}

fn ours(aura: usize) -> Option<PathBuf> {
    beside(&format!("lock-{}.png", theme::AURAS[aura].0.to_lowercase()))
}

/// The sky of the desktop, without anything on it. The clock of Windows stands above the
/// middle, so the light stays below it.
pub fn sky(card: &std::rc::Rc<gpu::Gpu>, w: i32, h: i32, aura: usize) -> Result<Vec<u32>> {
    unsafe {
        let window = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 64, 64, None, None, GetModuleHandleW(None)?, None)?;
        let made = (|| {
            let stage = gpu::Stage::new(card, window, w, h)?;
            let mut sky = gpu::Backdrop::finest();
            let (fw, fh) = (w as f32, h as f32);
            let q = gpu::Quad { view: [fw, fh, fw / 2.0, fh / 2.0], aura: gpu::aura(theme::AURAS[aura].1), from: [fw / 2.0, fh / 2.0, desk::LOCK_TIME, fh], size: [fw, fh, 0.0, 1.0], ..Default::default() };
            sky.prepare(card, gpu::Kind::World, &q);
            stage.begin();
            sky.show(card, &q);
            stage.read()
        })();
        let _ = DestroyWindow(window);
        made
    }
}

fn write_png(file: &Path, w: i32, h: i32, pixels: &[u32]) -> Result<()> {
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(E_FAIL)?;
        frame.Initialize(None)?;
        frame.SetSize(w as u32, h as u32)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        let row = (w as usize * 3).next_multiple_of(4);
        let mut bytes = vec![0u8; row * h as usize];
        for (line, from) in bytes.chunks_exact_mut(row).zip(pixels.chunks_exact(w as usize)) {
            for (b, p) in line.as_chunks_mut::<3>().0.iter_mut().zip(from) {
                b.copy_from_slice(&p.to_le_bytes()[..3]);
            }
        }
        frame.WritePixels(h as u32, row as u32, &bytes)?;
        frame.Commit()?;
        encoder.Commit()
    }
}

fn set(file: &Path) -> Result<()> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(file))?.get()?;
    LockScreen::SetImageFileAsync(&file)?.get()
}

/// Whether a picture was made by this program, wherever it was started from.
fn is_ours(address: &str) -> bool {
    let name = address.rsplit('/').next().unwrap_or("");
    name == "lock-before.img" || theme::AURAS.iter().any(|a| name == format!("lock-{}.png", a.0.to_lowercase()))
}

/// Keep the picture somebody chose. That of Windows Spotlight changes every day and is not
/// theirs, so there is nothing to keep.
fn keep_old() {
    let Some(to) = before().filter(|b| !b.exists()) else { return };
    let now = LockScreen::OriginalImageFile().and_then(|u| u.AbsoluteUri()).map(|u| u.to_string()).unwrap_or_default();
    if !crate::habits::spotlight() && !is_ours(&now) {
        if let Ok(bytes) = LockScreen::GetImageStream().and_then(|s| crate::voice::read_all(&s, 64 << 20)) {
            if bytes.len() > 1000 {
                let _ = std::fs::write(to, bytes);
            }
        }
    }
}

/// The live test tries everything else, but the lock screen of the one who runs it is theirs.
fn untouched() -> bool {
    std::env::var_os("LUCIDESK_KEEP_LOCK").is_some()
}

/// Put our picture there. The first time, what was there is kept.
pub fn dress() {
    if untouched() {
        return;
    }
    let Some(card) = crate::card() else { return };
    let Some(aura) = with(|s| s.aura) else { return };
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let (Ok(pixels), Some(file)) = (sky(&card, w, h, aura), ours(aura)) else { return };
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        keep_old();
        if write_png(&file, w, h, &pixels).and_then(|_| set(&file)).is_err() {
            // Not kept, so it is tried again at the next start.
            let _ = std::fs::remove_file(&file);
        }
    });
}

/// Whether our picture for these colours was made.
pub fn dressed() -> bool {
    with(|s| s.aura).and_then(ours).is_some_and(|f| f.exists())
}

/// The picture that was there. False when there was none of one's own: then only the
/// settings of Windows can bring Spotlight back.
pub fn give_back() -> bool {
    if untouched() {
        return true;
    }
    for i in 0..theme::AURAS.len() {
        let _ = ours(i).map(std::fs::remove_file);
    }
    let Some(old) = before().filter(|b| b.exists()) else { return false };
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if set(&old).is_ok() {
            let _ = std::fs::remove_file(&old);
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_its_own_pictures() {
        assert!(is_ours("file:///E:/My%20Desk/lock-reef.png") && is_ours("file:///C:/x/lock-before.img"));
        assert!(!is_ours("file:///C:/Users/me/Pictures/lock-smith.png") && !is_ours(""));
    }

    /// Makes the picture in a folder of the tests. The lock screen itself is not touched.
    #[test]
    fn a_picture_for_the_lock_screen() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let card = gpu::Gpu::new().unwrap();
        let folder = std::env::temp_dir().join(format!("lucidesk-lock-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for aura in 0..theme::AURAS.len() {
            let pixels = sky(&card, 960, 540, aura).unwrap();
            let bright = |p: &&u32| **p & 0xff > 40 || **p >> 8 & 0xff > 40 || **p >> 16 & 0xff > 40;
            assert!(pixels.iter().filter(bright).count() > 5000, "nothing to see");
            let file = folder.join(format!("{aura}.png"));
            write_png(&file, 960, 540, &pixels).unwrap();
            assert!(std::fs::read(&file).unwrap().starts_with(b"\x89PNG"));
            if let Some(keep) = std::env::var_os("LUCIDESK_DUMP") {
                std::fs::copy(&file, Path::new(&keep).join(format!("lock-{aura}.png"))).unwrap();
            }
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
