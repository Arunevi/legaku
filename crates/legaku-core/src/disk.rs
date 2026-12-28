//! Isi disk secara keseluruhan.

use std::io;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Disk {
    pub total: u64,
    pub free: u64,
    /// Yang bisa dilepas macOS sendiri kalau dibutuhkan, misalnya snapshot dan salinan iCloud.
    pub purgeable: u64,
}

impl Disk {
    #[cfg(unix)]
    pub fn read(path: &Path) -> io::Result<Self> {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let c = CString::new(path.as_os_str().as_bytes()).map_err(|_| io::ErrorKind::InvalidInput)?;
        // SAFETY: statvfs hanya mengisi struktur yang kita sediakan.
        let s = unsafe {
            let mut s: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(c.as_ptr(), &mut s) != 0 {
                return Err(io::Error::last_os_error());
            }
            s
        };
        #[allow(clippy::unnecessary_cast)] // lebarnya beda di Mac dan Linux
        let (block, blocks, free) = (s.f_frsize as u64, s.f_blocks as u64, s.f_bavail as u64);
        let free = free * block;
        Ok(Self { total: blocks * block, free, purgeable: important_free(path).map_or(0, |i| i.saturating_sub(free)) })
    }

    #[cfg(windows)]
    pub fn read(path: &Path) -> io::Result<Self> {
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let name = crate::os::wide(path);
        let (mut free, mut total) = (0, 0);
        // SAFETY: nama diakhiri NUL dan kedua angka milik kita.
        unsafe { GetDiskFreeSpaceExW(windows::core::PCWSTR(name.as_ptr()), Some(&mut free), Some(&mut total), None) }
            .map_err(crate::os::plain_error)?;
        Ok(Self { total, free, purgeable: 0 })
    }

    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }
}

/// Ruang yang menurut macOS bisa disediakan untuk pengguna, termasuk yang bisa ia lepas sendiri.
#[cfg(target_os = "macos")]
fn important_free(path: &Path) -> Option<u64> {
    use objc2_foundation::{NSArray, NSNumber, NSString, NSURL, NSURLVolumeAvailableCapacityForImportantUsageKey};
    objc2::rc::autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
        // SAFETY: konstanta milik Foundation.
        let key = unsafe { NSURLVolumeAvailableCapacityForImportantUsageKey };
        let values = url.resourceValuesForKeys_error(&NSArray::from_slice(&[key])).ok()?;
        let value = values.objectForKey(key)?;
        value.downcast::<NSNumber>().ok().map(|n| n.unsignedLongLongValue())
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn important_free(_: &Path) -> Option<u64> {
    None
}
