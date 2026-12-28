//! Recycle Bin.
//!
//! Windows punya kebiasaan berbahaya: kalau barangnya terlalu besar untuk Recycle Bin, atau Recycle
//! Bin dimatikan, `IFileOperation` menghapusnya permanen. Di sini setiap barang ditanya dulu lewat
//! `PreDeleteItem`, dan operasinya dibatalkan kalau Windows tidak berniat memakai Recycle Bin.

use crate::os;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{E_ABORT, S_OK};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::*;
use windows::core::{HRESULT, PCWSTR, Ref, Result, implement};

/// Windows berniat memindahkannya ke Recycle Bin, bukan menghapusnya.
const TSF_DELETE_RECYCLE_IF_POSSIBLE: u32 = 0x80;

#[derive(Default)]
struct Outcome {
    /// Windows tidak berniat memakai Recycle Bin.
    would_delete: bool,
    new_path: Option<PathBuf>,
    error: Option<HRESULT>,
}

pub fn put(path: &Path) -> io::Result<PathBuf> {
    let path = path.to_owned();
    // Shell Windows butuh utas dengan apartemennya sendiri.
    std::thread::spawn(move || {
        // SAFETY: berpasangan dengan CoUninitialize di utas yang sama.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok() }.map_err(os::plain_error)?;
        let result = recycle(&path);
        // SAFETY: semua objek COM sudah dilepas saat `recycle` selesai.
        unsafe { CoUninitialize() };
        result
    })
    .join()
    .unwrap_or_else(|_| Err(io::Error::other("Recycle Bin berhenti mendadak")))
}

fn recycle(path: &Path) -> io::Result<PathBuf> {
    let before = os::meta(path)?;
    let outcome = Arc::new(Mutex::new(Outcome::default()));
    // Shell menolak awalan `\\?\`, jadi alamatnya diberikan apa adanya.
    let name: Vec<u16> = {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().chain([0]).collect()
    };
    // SAFETY: nama diakhiri NUL dan semua objek COM hidup sampai fungsi ini selesai.
    let performed = (|| unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)?;
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(
            FOFX_RECYCLEONDELETE
                | FOFX_ADDUNDORECORD
                | FOFX_EARLYFAILURE
                | FOF_ALLOWUNDO
                | FOF_NOCONFIRMATION
                | FOF_NOERRORUI
                | FOF_SILENT
                | FOF_NO_CONNECTED_ELEMENTS,
        )?;
        let sink: IFileOperationProgressSink = Sink(outcome.clone()).into();
        operation.DeleteItem(&item, &sink)?;
        operation.PerformOperations().and_then(|()| operation.GetAnyOperationsAborted())
    })();

    let mut outcome = outcome.lock().unwrap();
    if outcome.would_delete {
        return Err(io::Error::other("barangnya tidak muat di Recycle Bin, atau Recycle Bin dimatikan"));
    }
    if let Some(e) = outcome.error {
        return Err(os::plain_error(e.into()));
    }
    if performed.map_err(os::plain_error)?.as_bool() {
        return Err(io::Error::other("Windows membatalkannya"));
    }
    let to = outcome.new_path.take().ok_or_else(|| io::Error::other("lokasi di Recycle Bin tidak diketahui"))?;
    // Pastikan yang dilaporkan memang barang yang sama, bukan sekadar nama.
    match os::meta(&to) {
        Ok(after) if after.inode == before.inode => Ok(to),
        _ => Err(io::Error::other("barangnya tidak ditemukan di Recycle Bin")),
    }
}

#[implement(IFileOperationProgressSink)]
struct Sink(Arc<Mutex<Outcome>>);

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE != 0 {
            return Ok(());
        }
        self.0.lock().unwrap().would_delete = true;
        Err(E_ABORT.into())
    }
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, result: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        let mut outcome = self.0.lock().unwrap();
        if result.is_err() {
            outcome.error = Some(result);
        }
        if let Some(new) = new.as_ref() {
            // SAFETY: teksnya milik shell dan dibebaskan setelah disalin.
            outcome.new_path = unsafe {
                new.GetDisplayName(SIGDN_FILESYSPATH).ok().map(|text| {
                    use std::os::windows::ffi::OsStringExt;
                    let path = std::ffi::OsString::from_wide(text.as_wide()).into();
                    CoTaskMemFree(Some(text.0.cast()));
                    path
                })
            };
        }
        Ok(())
    }
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

const _: HRESULT = S_OK;

/// Setelah barangnya kembali, catatan kecil pasangannya (`$I...`) tidak menunjuk ke apa-apa lagi.
/// Kalau dibiarkan, Recycle Bin bisa menampilkan baris kosong. Hanya berkas catatan itu yang dihapus.
pub fn forget(trashed: &Path) {
    let Some(name) = trashed.file_name().and_then(|n| n.to_str()) else { return };
    let Some(rest) = name.strip_prefix("$R") else { return };
    let note = trashed.with_file_name(format!("$I{rest}"));
    let in_bin = trashed.components().any(|c| c.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"));
    if in_bin && !trashed.exists() && os::meta(&note).is_ok_and(|m| !m.is_dir && !m.is_link && m.len < 4096) {
        let _ = std::fs::remove_file(note);
    }
}
