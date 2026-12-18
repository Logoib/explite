//! Mail and attachments dragged from Outlook onto a pane's tab strip are saved in that tab's
//! folder. Outlook hands them over as virtual files (FileGroupDescriptorW + FileContents),
//! which the shell view cannot write to \\wsl.localhost, so explite writes the files itself.

use crate::*;
use std::fs::File;
use std::io::Write as _;
use std::path::Path;
use windows::Win32::System::Com::StructuredStorage::{IStorage, StgCreateDocfile};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;

pub fn register(host: HWND) {
    let t: IDropTarget = Target { host: host.0 as isize, ok: AtomicBool::new(false) }.into();
    unsafe {
        let _ = RegisterDragDrop(host, &t);
    }
}

// COM sinks must be Send + Sync; OLE calls this one on the UI thread.
#[implement(IDropTarget)]
struct Target {
    host: isize,
    /// the dragged data carries virtual files
    ok: AtomicBool,
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let ok = data.ok().is_ok_and(|d| unsafe { d.QueryGetData(&fmt(cf(CFSTR_FILEDESCRIPTORW), -1, TYMED_HGLOBAL)) } == S_OK);
        self.ok.store(ok, Ordering::Relaxed);
        self.DragOver(MODIFIERKEYS_FLAGS(0), &POINTL::default(), effect)
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // always copy: a move would make Outlook delete the mail
        unsafe { *effect = if self.ok.load(Ordering::Relaxed) { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe { *effect = DROPEFFECT_NONE };
        let (host, data) = (HWND(self.host as _), data.ok()?);
        let Some(p) = pane_of(host) else { return Ok(()) };
        let mut c = POINT { x: pt.x, y: pt.y };
        unsafe {
            let _ = ScreenToClient(host, &mut c);
        }
        let t = match tab_hit(p, c.x, c.y) {
            Some(TabHit::Tab(t) | TabHit::Close(t)) => Some(t),
            _ => None,
        };
        let Some((dir, eb)) = app(|a| {
            let pane = &a.panes[p];
            let tab = &pane.tabs[t.unwrap_or(pane.cur)];
            (tab.path(), tab.eb.clone())
        }) else {
            return Ok(());
        };
        match save_all(data, Path::new(&dir)) {
            Ok(n) if n > 0 => unsafe {
                *effect = DROPEFFECT_COPY;
                // the shell may not hear about files written to a WSL share
                if let Ok(v) = eb.GetCurrentView::<IShellView>() {
                    let _ = v.Refresh();
                }
            },
            _ => unsafe {
                MessageBeep(MB_ICONWARNING).ok();
            },
        }
        Ok(())
    }
}

fn cf(name: PCWSTR) -> u16 {
    unsafe { RegisterClipboardFormatW(name) as u16 }
}

fn fmt(cf: u16, lindex: i32, tymed: TYMED) -> FORMATETC {
    FORMATETC { cfFormat: cf, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex, tymed: tymed.0 as u32 }
}

/// Saves every virtual file of `data` into `dir`; returns how many were written.
fn save_all(data: &IDataObject, dir: &Path) -> Result<usize> {
    if !dir.is_dir() {
        return Ok(0);
    }
    let names = unsafe {
        let mut m = data.GetData(&fmt(cf(CFSTR_FILEDESCRIPTORW), -1, TYMED_HGLOBAL))?;
        let g = GlobalLock(m.u.hGlobal) as *const FILEGROUPDESCRIPTORW;
        let mut names = Vec::new();
        if !g.is_null() {
            let first = (&raw const (*g).fgd) as *const FILEDESCRIPTORW;
            for i in 0..std::ptr::read_unaligned(&raw const (*g).cItems) as usize {
                let d = std::ptr::read_unaligned(first.add(i));
                let dir = d.dwFlags & FD_ATTRIBUTES.0 as u32 != 0 && d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
                let name = { d.cFileName };
                names.push((!dir).then(|| String::from_utf16_lossy(&name[..name.iter().position(|&c| c == 0).unwrap_or(name.len())])));
            }
            let _ = GlobalUnlock(m.u.hGlobal);
        }
        ReleaseStgMedium(&mut m);
        names
    };
    let contents = cf(CFSTR_FILECONTENTS);
    let mut n = 0;
    for (i, name) in names.iter().enumerate() {
        let Some(name) = name.as_deref().and_then(safe_name) else { continue };
        let dst = free_path(dir, &name);
        let ok = unsafe {
            let Ok(mut m) = data.GetData(&fmt(contents, i as i32, TYMED(TYMED_ISTREAM.0 | TYMED_ISTORAGE.0 | TYMED_HGLOBAL.0))) else { continue };
            let r = match TYMED(m.tymed as i32) {
                TYMED_ISTREAM => m.u.pstm.as_ref().map_or(Ok(()), |s| write_stream(s, &dst)),
                TYMED_ISTORAGE => m.u.pstg.as_ref().map_or(Ok(()), |s| write_storage(s, &dst)),
                TYMED_HGLOBAL => write_global(m.u.hGlobal, &dst),
                _ => Err(Error::from(E_UNEXPECTED)),
            };
            ReleaseStgMedium(&mut m);
            r.is_ok()
        };
        if ok {
            n += 1;
        } else {
            let _ = std::fs::remove_file(&dst); // no half-written file
        }
    }
    Ok(n)
}

/// The name Outlook offers, kept to one plain file name: no folders, streams or devices.
fn safe_name(name: &str) -> Option<String> {
    let base = name.rsplit(['\\', '/']).next()?;
    let s: String = base.chars().map(|c| if c < ' ' || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let s = s.trim_end_matches([' ', '.']).to_string();
    (!s.is_empty()).then_some(s)
}

/// `name` in `dir`, or "stem (2).ext", "stem (3).ext"… when that is taken.
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (2..).map(|k| dir.join(format!("{stem} ({k}){ext}"))).find(|p| !p.exists()).unwrap()
}

fn write_stream(s: &IStream, dst: &Path) -> Result<()> {
    let mut f = File::create_new(dst)?;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let mut got = 0;
        unsafe { s.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut got)) }.ok()?;
        if got == 0 {
            return Ok(());
        }
        f.write_all(&buf[..got as usize])?;
    }
}

fn write_global(g: HGLOBAL, dst: &Path) -> Result<()> {
    unsafe {
        let p = GlobalLock(g) as *const u8;
        if p.is_null() {
            return Err(Error::from(E_UNEXPECTED));
        }
        let r = std::fs::write(dst, std::slice::from_raw_parts(p, GlobalSize(g)));
        let _ = GlobalUnlock(g);
        Ok(r?)
    }
}

/// A .msg comes as a compound file. It is built in %TEMP% and then copied, as
/// StgCreateDocfile fails on a \\wsl.localhost share.
fn write_storage(s: &IStorage, dst: &Path) -> Result<()> {
    let tmp = std::env::temp_dir().join(format!("explite-{}-{}.msg", std::process::id(), NEXT_TMP.fetch_add(1, Ordering::Relaxed)));
    let r = (|| unsafe {
        let out = StgCreateDocfile(&HSTRING::from(tmp.as_os_str()), STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE, None)?;
        s.CopyTo(None, None, &out)?;
        out.Commit(0)?;
        drop(out);
        std::fs::copy(&tmp, dst)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&tmp);
    r
}

static NEXT_TMP: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_the_folder() {
        assert_eq!(safe_name("Re: 회의 일정?.msg").as_deref(), Some("Re_ 회의 일정_.msg"));
        assert_eq!(safe_name(r"..\..\evil.msg").as_deref(), Some("evil.msg"));
        assert_eq!(safe_name("a.eml:zone").as_deref(), Some("a.eml_zone"));
        assert_eq!(safe_name(".."), None);
        assert_eq!(safe_name("dir/"), None);
    }

    #[test]
    fn taken_names_get_a_number() {
        let dir = std::env::temp_dir().join(format!("explite-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.msg"), b"").unwrap();
        std::fs::write(dir.join("a (2).msg"), b"").unwrap();
        assert_eq!(free_path(&dir, "a.msg"), dir.join("a (3).msg"));
        assert_eq!(free_path(&dir, "b.eml"), dir.join("b.eml"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn storage_becomes_a_compound_file() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            // a .msg-like storage held in memory, as Outlook would hand it over
            let src = StgCreateDocfile(PCWSTR::null(), STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_DELETEONRELEASE, None).unwrap();
            let st = src.CreateStream(w!("__substg1.0_0037001F"), STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE, 0, 0).unwrap();
            st.Write(b"hi".as_ptr().cast(), 2, None).ok().unwrap();
            drop(st);
            let dir = std::env::var("EXPLITE_TEST_DIR").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
            let dst = free_path(&dir, "t.msg");
            write_storage(&src, &dst).unwrap();
            let head = std::fs::read(&dst).unwrap();
            std::fs::remove_file(&dst).unwrap();
            assert_eq!(&head[..4], &[0xD0, 0xCF, 0x11, 0xE0]);
        }
    }
}
