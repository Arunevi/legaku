//! Recycle Bin.
//!
//! Windows punya kebiasaan berbahaya: kalau Recycle Bin dimatikan atau barangnya lebih besar dari
//! jatahnya, `IFileOperation` menghapusnya permanen, dan kalau jatahnya habis, isi yang paling lama
//! dibuang diam-diam. Karena itu ada tiga lapis:
//!
//! 1. `check_room` menghitung sendiri apakah barangnya muat bersama isi yang sudah ada.
//! 2. `PreDeleteItem` membatalkan kalau Windows tidak berniat memakai Recycle Bin.
//! 3. `FOF_WANTNUKEWARNING` menyuruh Windows bertanya dulu, bukan langsung menghapus, kalau kedua
//!    lapis di atas ternyata meleset.

use crate::disk::Disk;
use crate::{fmt, os};
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{E_ABORT, S_OK};
use windows::Win32::Storage::FileSystem::{GetVolumeNameForVolumeMountPointW, GetVolumePathNameW};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::*;
use windows::core::{HRESULT, PCWSTR, Ref, Result, implement};
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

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
    check_room(path)?;
    in_shell(path)
}

fn in_shell(path: &Path) -> io::Result<PathBuf> {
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

/// Menolak kalau Recycle Bin tidak punya cukup ruang untuk barang ini tanpa membuang yang lain.
fn check_room(path: &Path) -> io::Result<()> {
    let bin = Room::read(path)?;
    if bin.off {
        return Err(io::Error::other("Recycle Bin dimatikan di Windows, jadi barangnya akan langsung hilang"));
    }
    let size = length(path)?;
    if bin.used.saturating_add(size) > bin.limit {
        return Err(io::Error::other(format!(
            "ruang Recycle Bin tidak cukup. Jatahnya {} dan sudah terpakai {}. Kosongkan dulu, atau perbesar jatahnya di Properties Recycle Bin",
            fmt::bytes(bin.limit),
            fmt::bytes(bin.used)
        )));
    }
    Ok(())
}

struct Room {
    off: bool,
    limit: u64,
    used: u64,
}

impl Room {
    fn read(path: &Path) -> io::Result<Self> {
        let volume = volume_root(path)?;
        let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{}", volume_id(&volume)?);
        let setting = |name: &str| CURRENT_USER.open(&key).and_then(|k| k.get_u32(name)).ok();
        let policy = |name: &str| {
            let place = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
            [CURRENT_USER, LOCAL_MACHINE].iter().find_map(|root| root.open(place).and_then(|k| k.get_u32(name)).ok())
        };

        let total = Disk::read(&volume)?.total;
        // Tanpa pengaturan sendiri, jatah bawaan Windows selalu lebih dari 5% disknya.
        let mut limit = setting("MaxCapacity").map_or(total / 20, |mb| mb as u64 * 1024 * 1024);
        if let Some(percent) = policy("RecycleBinSize") {
            limit = limit.min(total / 100 * percent.min(100) as u64);
        }

        let root: Vec<u16> = volume.as_os_str().encode_wide().chain([0]).collect();
        let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        // SAFETY: nama diakhiri NUL dan struktur hasilnya milik kita.
        let read = unsafe { SHQueryRecycleBinW(PCWSTR(root.as_ptr()), &mut info) };
        // Akun yang belum pernah memakai Recycle Bin belum punya foldernya, dan itu dilaporkan sebagai galat.
        let used = if read.is_ok() { info.i64Size.max(0) as u64 } else { 0 };

        // Sisakan sedikit, karena cara Windows membulatkan ukurannya tidak dijelaskan.
        let off = setting("NukeOnDelete") == Some(1) || policy("NoRecycleFiles") == Some(1);
        Ok(Self { off, limit: limit / 100 * 95, used })
    }
}

/// Pangkal disk tempat barangnya berada, misalnya `C:\`.
fn volume_root(path: &Path) -> io::Result<PathBuf> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = vec![0u16; name.len().max(260)];
    // SAFETY: nama diakhiri NUL dan panjang buffer ikut diberikan.
    unsafe { GetVolumePathNameW(PCWSTR(name.as_ptr()), &mut buffer) }.map_err(os::plain_error)?;
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    Ok(OsString::from_wide(&buffer[..end]).into())
}

/// Nomor disknya seperti dicatat Explorer, misalnya `{0a1b...}`.
fn volume_id(root: &Path) -> io::Result<String> {
    let name: Vec<u16> = root.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = [0u16; 64];
    // SAFETY: nama diakhiri NUL dan panjang buffer ikut diberikan.
    unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(name.as_ptr()), &mut buffer) }.map_err(os::plain_error)?;
    let text = String::from_utf16_lossy(&buffer);
    let id = text.find('{').zip(text.find('}')).filter(|(a, b)| a < b);
    id.map(|(a, b)| text[a..=b].to_owned()).ok_or_else(|| io::Error::other("nomor disknya tidak dikenali"))
}

/// Panjang berkas, atau semua berkas di dalam folder, menurut keadaan saat ini. Windows memakai
/// panjangnya, bukan ruang yang terpakai di disk.
fn length(path: &Path) -> io::Result<u64> {
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_dir() {
        return Ok(meta.len());
    }
    let mut sum = 0;
    let mut stack = vec![path.to_owned()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            // Junction dan symlink dipindahkan sebagai tautan, isinya tidak ikut.
            if meta.is_dir() && !meta.is_symlink() {
                stack.push(entry.path());
            } else {
                sum += meta.len();
            }
        }
    }
    Ok(sum)
}

fn recycle(path: &Path) -> io::Result<PathBuf> {
    let before = os::meta(path)?;
    let outcome = Arc::new(Mutex::new(Outcome::default()));
    // Shell menolak awalan `\\?\`, jadi alamatnya diberikan apa adanya.
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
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
                | FOF_WANTNUKEWARNING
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
                    let path = OsString::from_wide(text.as_wide()).into();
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// Lapis terakhir: kalau perhitungan ruangnya meleset, barangnya tetap tidak boleh hilang diam-diam.
    /// Windows boleh menolak atau menampilkan pertanyaan, asal tidak menghapus.
    #[test]
    fn meleset_pun_tidak_menghapus() {
        let dir = tempfile::tempdir().unwrap();
        let file = os::canonical(dir.path()).unwrap().join("besar.bin");
        std::fs::write(&file, vec![1u8; 40 << 20]).unwrap();
        let volume = volume_id(&volume_root(&file).unwrap()).unwrap();
        let key = CURRENT_USER.create(format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{volume}")).unwrap();
        let before = key.get_u32("MaxCapacity").ok();
        key.set_u32("MaxCapacity", 5).unwrap();
        assert!(check_room(&file).is_err());
        let (send, answer) = mpsc::channel();
        let path = file.clone();
        std::thread::spawn(move || send.send(in_shell(&path)));
        let answer = answer.recv_timeout(Duration::from_secs(15));
        match before {
            Some(v) => key.set_u32("MaxCapacity", v).unwrap(),
            None => key.remove_value("MaxCapacity").unwrap(),
        }
        println!("jawaban Windows: {answer:?}");
        let place = answer.ok().and_then(|r| r.ok()).unwrap_or(file);
        assert!(place.exists(), "berkasnya hilang");
    }
}
