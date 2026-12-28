//! Hal-hal dasar soal berkas yang caranya berbeda di Windows dan di Mac.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// Keterangan satu berkas atau folder, tanpa mengikuti symlink.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meta {
    /// Nomor disk. Bersama `inode`, ini tanda pengenal yang tidak berubah walaupun namanya berubah.
    pub dev: u64,
    pub inode: u64,
    pub links: u64,
    pub is_dir: bool,
    /// Symlink, junction, dan penunjuk lain ke tempat lain.
    pub is_link: bool,
    /// Panjang isinya.
    pub len: u64,
    /// Perubahan terakhir, detik Unix.
    pub mtime: i64,
    /// Isinya masih di awan, belum ada di disk.
    pub cloud: bool,
}

/// Nama berkas sebagai byte. Di Windows ini WTF-8, jadi nama yang aneh pun tidak rusak.
pub fn name_bytes(name: &OsStr) -> &[u8] {
    name.as_encoded_bytes()
}

/// Kebalikan dari [`name_bytes`].
///
/// # Safety
/// `bytes` harus utuh berasal dari [`name_bytes`] atau dari pemindai, yang menulisnya dengan cara
/// yang sama.
pub unsafe fn name_from_bytes(bytes: &[u8]) -> &OsStr {
    // SAFETY: dijanjikan oleh pemanggil.
    unsafe { OsStr::from_encoded_bytes_unchecked(bytes) }
}

#[cfg(unix)]
pub use unix::*;
#[cfg(windows)]
pub use win::*;

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    pub fn meta(path: &Path) -> io::Result<Meta> {
        let m = std::fs::symlink_metadata(path)?;
        #[cfg(target_os = "macos")]
        let cloud = {
            use std::os::macos::fs::MetadataExt;
            m.st_flags() & 0x4000_0000 != 0 // SF_DATALESS
        };
        #[cfg(not(target_os = "macos"))]
        let cloud = false;
        Ok(Meta {
            dev: m.dev(),
            inode: m.ino(),
            links: m.nlink(),
            is_dir: m.is_dir(),
            is_link: m.file_type().is_symlink(),
            len: m.len(),
            mtime: m.mtime(),
            cloud,
        })
    }

    /// Alamat asli tanpa symlink.
    pub fn canonical(path: &Path) -> io::Result<PathBuf> {
        path.canonicalize()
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

    /// Membuka berkas untuk dibaca isinya, tanpa memicu unduhan dari awan.
    pub fn open_read(path: &Path) -> io::Result<std::fs::File> {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC).open(path)
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::*;
    use windows::core::PCWSTR;

    /// Atribut yang berarti isinya ada di OneDrive atau layanan awan lain.
    pub const CLOUD_ATTRIBUTES: u32 = 0x0040_0000 | 0x0004_0000 | 0x0000_1000;
    /// Tanda reparse point yang menunjuk ke tempat lain: symlink, junction, dan titik pasang disk.
    pub const NAME_SURROGATE: u32 = 0x2000_0000;

    /// Alamat dengan awalan `\\?\`, supaya alamat yang lebih panjang dari 260 huruf tetap bisa dibuka.
    pub fn wide(path: &Path) -> Vec<u16> {
        let raw = path.as_os_str();
        let plain = raw.as_encoded_bytes();
        let drive = plain.len() >= 3 && plain[1] == b':' && plain[2] == b'\\';
        let prefix = if drive { r"\\?\" } else { "" };
        prefix.encode_utf16().chain(raw.encode_wide()).chain([0]).collect()
    }

    /// Galat Windows sebagai galat Rust, dengan nomor aslinya supaya jenisnya dikenali
    /// ("sudah ada", "ditolak", dan seterusnya).
    pub fn plain_error(e: windows::core::Error) -> io::Error {
        let code = e.code().0 as u32;
        if code >> 16 == 0x8007 { io::Error::from_raw_os_error((code & 0xFFFF) as i32) } else { io::Error::other(e.message()) }
    }

    pub fn open(path: &Path, access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> io::Result<OwnedHandle> {
        let name = wide(path);
        // SAFETY: nama diakhiri NUL; pegangan yang sah langsung dipegang OwnedHandle.
        unsafe {
            let handle = CreateFileW(
                PCWSTR(name.as_ptr()),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                flags,
                None,
            )
            .map_err(plain_error)?;
            Ok(OwnedHandle::from_raw_handle(handle.0))
        }
    }

    pub fn unix_seconds(filetime: u64) -> i64 {
        (filetime / 10_000_000) as i64 - 11_644_473_600
    }

    pub fn meta(path: &Path) -> io::Result<Meta> {
        let handle =
            open(path, FILE_READ_ATTRIBUTES.0, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)?;
        let raw = HANDLE(handle.as_raw_handle());
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
        // SAFETY: pegangannya sah dan kedua struktur milik kita dengan ukuran yang benar.
        unsafe {
            GetFileInformationByHandle(raw, &mut info).map_err(plain_error)?;
            GetFileInformationByHandleEx(raw, FileAttributeTagInfo, (&raw mut tag).cast(), size_of_val(&tag) as u32)
                .map_err(plain_error)?;
        }
        let attributes = info.dwFileAttributes;
        let reparse = attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
        let both = |high: u32, low: u32| (high as u64) << 32 | low as u64;
        Ok(Meta {
            dev: info.dwVolumeSerialNumber as u64,
            inode: both(info.nFileIndexHigh, info.nFileIndexLow),
            links: info.nNumberOfLinks as u64,
            is_dir: attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
            is_link: reparse && tag.ReparseTag & NAME_SURROGATE != 0,
            len: both(info.nFileSizeHigh, info.nFileSizeLow),
            mtime: unix_seconds(both(info.ftLastWriteTime.dwHighDateTime, info.ftLastWriteTime.dwLowDateTime)),
            cloud: attributes & CLOUD_ATTRIBUTES != 0,
        })
    }

    /// Alamat asli tanpa symlink, tanpa nama pendek seperti `PROGRA~1`, dan dengan huruf besar-kecil
    /// yang sebenarnya. Awalan `\\?\` dibuang supaya bentuknya sama dengan alamat biasa.
    pub fn canonical(path: &Path) -> io::Result<PathBuf> {
        let full = path.canonicalize()?;
        let text = full.as_os_str().as_encoded_bytes();
        match text.strip_prefix(br"\\?\") {
            // SAFETY: dipotong tepat setelah huruf ASCII.
            Some(rest) if rest.get(1) == Some(&b':') => Ok(PathBuf::from(unsafe { OsStr::from_encoded_bytes_unchecked(rest) })),
            _ => Ok(full),
        }
    }

    /// Mengganti nama atau tempat, dan gagal kalau tujuannya sudah ada. Hanya di dalam disk yang sama.
    pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (wide(from), wide(to));
        // SAFETY: kedua alamat diakhiri NUL dan hidup selama panggilan. Tanpa MOVEFILE_REPLACE_EXISTING
        // Windows menolak kalau tujuannya sudah ada.
        unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), MOVE_FILE_FLAGS(0)) }.map_err(plain_error)
    }

    /// Membuka berkas untuk dibaca isinya, tanpa memicu unduhan dari awan.
    pub fn open_read(path: &Path) -> io::Result<std::fs::File> {
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags((FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_SEQUENTIAL_SCAN).0)
            .open(path)
    }
}
