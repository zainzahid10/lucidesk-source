//! Text and files on the clipboard, the way Explorer reads and writes them.
use std::path::{Path, PathBuf};
use windows::{
    core::*,
    Win32::{Foundation::*, System::DataExchange::*, System::Memory::*, System::Ole::*, UI::Shell::*},
};

struct Open;

impl Open {
    fn new(owner: HWND) -> Result<Self> {
        unsafe { OpenClipboard(owner)? };
        Ok(Self)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

unsafe fn put(format: u32, bytes: &[u8]) -> Result<()> {
    let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
    let to = GlobalLock(memory) as *mut u8;
    if to.is_null() {
        let _ = GlobalFree(memory);
        return Err(E_OUTOFMEMORY.into());
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
    let _ = GlobalUnlock(memory);
    // From here on the memory belongs to Windows.
    SetClipboardData(format, HANDLE(memory.0)).map(drop).inspect_err(|_| {
        let _ = GlobalFree(memory);
    })
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

pub fn set_text(owner: HWND, text: &str) -> Result<()> {
    unsafe {
        let _open = Open::new(owner)?;
        EmptyClipboard()?;
        put(CF_UNICODETEXT.0 as u32, &wide(text))
    }
}

fn effect() -> u32 {
    unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) }
}

pub fn set_file(owner: HWND, path: &Path, cut: bool) -> Result<()> {
    // A header of 20 bytes that says where the names start, then names, then an empty one.
    let mut bytes = vec![0u8; 20];
    bytes[0] = 20;
    bytes[16] = 1;
    bytes.extend(wide(&path.to_string_lossy()));
    bytes.extend([0, 0]);
    unsafe {
        let _open = Open::new(owner)?;
        EmptyClipboard()?;
        put(CF_HDROP.0 as u32, &bytes)?;
        put(effect(), &(if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY }).0.to_le_bytes())
    }
}

pub fn has_files() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() }
}

/// The files and whether they were cut.
pub fn files(owner: HWND) -> Result<(Vec<PathBuf>, bool)> {
    unsafe {
        let _open = Open::new(owner)?;
        let drop = HDROP(GetClipboardData(CF_HDROP.0 as u32)?.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let files = (0..count)
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let n = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                PathBuf::from(String::from_utf16_lossy(&name[..n]))
            })
            .collect();
        let cut = GetClipboardData(effect()).ok().is_some_and(|h| {
            let memory = HGLOBAL(h.0);
            let at = GlobalLock(memory) as *const u32;
            let cut = !at.is_null() && GlobalSize(memory) >= 4 && at.read_unaligned() & DROPEFFECT_MOVE.0 != 0;
            let _ = GlobalUnlock(memory);
            cut
        });
        Ok((files, cut))
    }
}

/// After a move the files are no longer where the clipboard says.
pub fn clear(owner: HWND) {
    unsafe {
        if let Ok(_open) = Open::new(owner) {
            let _ = EmptyClipboard();
        }
    }
}
