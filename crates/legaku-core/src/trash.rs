//! Memindahkan ke Tong Sampah. Legaku tidak punya kode yang menghapus permanen.

use crate::guard::{Guard, Refusal, Target};
use crate::system::Apps;
use std::io;
use std::path::{Path, PathBuf};

/// Tempat barang dipindahkan. Di Mac ini Tong Sampah; di tes ini folder biasa.
pub trait Bin: Send + Sync {
    /// Memindahkan `path` dan mengembalikan alamat barunya.
    fn put(&self, path: &Path) -> io::Result<PathBuf>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Refused(Refusal),
    System(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(r) => r.fmt(f),
            Self::System(e) => write!(f, "macOS menolak memindahkannya: {e}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Moved {
    pub target: Target,
    pub trashed: PathBuf,
}

/// Memindahkan satu barang. Semua pemeriksaan diulang di sini, tepat sebelum dipindahkan.
pub fn move_one(guard: &Guard, bin: &dyn Bin, apps: &Apps, target: &Target, owner: Option<&str>) -> Result<Moved, Failure> {
    if let Some(owner) = owner
        && let Some(name) = apps.running(owner)
    {
        return Err(Failure::Refused(Refusal::InUse(name)));
    }
    guard.check_now(target).map_err(Failure::Refused)?;
    let trashed = bin.put(&target.path).map_err(|e| Failure::System(e.to_string()))?;
    Ok(Moved { target: target.clone(), trashed })
}

/// Tong Sampah macOS.
#[cfg(target_os = "macos")]
pub struct SystemBin;

#[cfg(target_os = "macos")]
impl Bin for SystemBin {
    fn put(&self, path: &Path) -> io::Result<PathBuf> {
        use objc2_foundation::{NSFileManager, NSString, NSURL};
        let text = path.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "nama berkas tidak terbaca"))?;
        objc2::rc::autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(text));
            let mut result = None;
            NSFileManager::defaultManager()
                .trashItemAtURL_resultingItemURL_error(&url, Some(&mut result))
                .map_err(|e| io::Error::other(e.localizedDescription().to_string()))?;
            result
                .and_then(|url| url.path())
                .map(|p| PathBuf::from(p.to_string()))
                .ok_or_else(|| io::Error::other("lokasi di Tong Sampah tidak diketahui"))
        })
    }
}

/// Folder biasa sebagai pengganti Tong Sampah, untuk tes dan data contoh.
pub struct FolderBin(pub PathBuf);

impl Bin for FolderBin {
    fn put(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::create_dir_all(&self.0)?;
        let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        for n in 0..10_000 {
            let mut unique = name.to_owned();
            if n > 0 {
                unique.push(format!(" {n}"));
            }
            let to = self.0.join(unique);
            match rename_new(path, &to) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                other => return other.map(|()| to),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
}

/// `rename` yang gagal kalau tujuannya sudah ada, supaya tidak pernah menimpa apa pun.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput));
    let (from, to) = (c(from)?, c(to)?);
    // SAFETY: kedua alamat diakhiri NUL dan hidup selama panggilan.
    let result = unsafe {
        #[cfg(target_os = "macos")]
        {
            libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL)
        }
        #[cfg(target_os = "linux")]
        {
            libc::renameat2(libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), libc::RENAME_NOREPLACE)
        }
    };
    if result == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}
