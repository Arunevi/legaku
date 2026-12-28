//! Pembaca folder khusus macOS lewat `getattrlistbulk`.
//!
//! Satu panggilan mengembalikan ratusan nama sekaligus dengan ukurannya, jadi tidak perlu
//! bertanya ke sistem satu kali untuk tiap berkas.

use super::{Entry, Kind, generic};
use crate::tree::{BIG_FILE, flag};
use std::ffi::{CString, c_int, c_void};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

// Nilai dari <sys/attr.h>, <sys/stat.h>, dan <sys/resource.h>.
const ATTR_BIT_MAP_COUNT: u16 = 5;
const ATTR_CMN_NAME: u32 = 0x0000_0001;
const ATTR_CMN_DEVID: u32 = 0x0000_0002;
const ATTR_CMN_OBJTYPE: u32 = 0x0000_0008;
const ATTR_CMN_MODTIME: u32 = 0x0000_0400;
const ATTR_CMN_FLAGS: u32 = 0x0004_0000;
const ATTR_CMN_FILEID: u32 = 0x0200_0000;
const ATTR_CMN_ERROR: u32 = 0x2000_0000;
const ATTR_CMN_RETURNED_ATTRS: u32 = 0x8000_0000;
const ATTR_FILE_LINKCOUNT: u32 = 0x0000_0001;
const ATTR_FILE_ALLOCSIZE: u32 = 0x0000_0004;
const ATTR_CMNEXT_PRIVATESIZE: u32 = 0x0000_0008;
const ATTR_CMNEXT_EXT_FLAGS: u32 = 0x0000_0200;
const FSOPT_NOFOLLOW: u32 = 0x0000_0001;
const FSOPT_ATTR_CMN_EXTENDED: u32 = 0x0000_0020;

const VREG: u32 = 1;
const VDIR: u32 = 2;

const UF_IMMUTABLE: u32 = 0x0000_0002;
const SF_IMMUTABLE: u32 = 0x0002_0000;
const SF_RESTRICTED: u32 = 0x0008_0000;
const SF_NOUNLINK: u32 = 0x0010_0000;
const SF_DATALESS: u32 = 0x4000_0000;
const EF_MAY_SHARE_BLOCKS: u64 = 0x0000_0001;

const IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES: c_int = 3;
const IOPOL_SCOPE_PROCESS: c_int = 0;
const IOPOL_MATERIALIZE_DATALESS_FILES_OFF: c_int = 1;

#[repr(C)]
#[derive(Default)]
struct AttrList {
    bitmapcount: u16,
    reserved: u16,
    commonattr: u32,
    volattr: u32,
    dirattr: u32,
    fileattr: u32,
    forkattr: u32,
}

unsafe extern "C" {
    fn getattrlistbulk(dirfd: c_int, list: *mut c_void, buf: *mut c_void, len: usize, options: u64) -> c_int;
    fn getattrlistat(
        fd: c_int,
        path: *const libc::c_char,
        list: *mut c_void,
        buf: *mut c_void,
        len: usize,
        options: libc::c_ulong,
    ) -> c_int;
    fn setiopolicy_np(iotype: c_int, scope: c_int, policy: c_int) -> c_int;
}

/// Tanpa ini, membaca folder iCloud bisa membuat macOS mengunduh isinya.
pub fn never_download_from_icloud() {
    // SAFETY: hanya mengubah kebijakan proses ini sendiri.
    unsafe {
        setiopolicy_np(IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES, IOPOL_SCOPE_PROCESS, IOPOL_MATERIALIZE_DATALESS_FILES_OFF);
    }
}

pub fn read_dir(path: &Path, device: u64, buffer: &mut [u8], each: &mut dyn FnMut(Entry)) -> io::Result<()> {
    let c_path = CString::new(path.as_os_str().as_bytes()).map_err(|_| io::ErrorKind::InvalidInput)?;
    let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    // SAFETY: c_path diakhiri NUL; fd yang sah langsung dipegang OwnedFd.
    let fd = unsafe {
        let fd = libc::open(c_path.as_ptr(), flags);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        OwnedFd::from_raw_fd(fd)
    };

    let mut list = AttrList {
        bitmapcount: ATTR_BIT_MAP_COUNT,
        commonattr: ATTR_CMN_RETURNED_ATTRS
            | ATTR_CMN_NAME
            | ATTR_CMN_ERROR
            | ATTR_CMN_DEVID
            | ATTR_CMN_OBJTYPE
            | ATTR_CMN_MODTIME
            | ATTR_CMN_FLAGS
            | ATTR_CMN_FILEID,
        fileattr: ATTR_FILE_LINKCOUNT | ATTR_FILE_ALLOCSIZE,
        forkattr: if var("NOEXT") { 0 } else { ATTR_CMNEXT_EXT_FLAGS },
        ..Default::default()
    };

    let mut first = true;
    loop {
        // SAFETY: list dan buffer hidup selama panggilan, panjangnya sesuai.
        let n = unsafe {
            getattrlistbulk(
                fd.as_raw_fd(),
                (&raw mut list).cast(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                if var("NOEXT") { 0 } else { FSOPT_ATTR_CMN_EXTENDED as u64 },
            )
        };
        match n {
            0 => return Ok(()),
            n if n < 0 => {
                let e = io::Error::last_os_error();
                match e.raw_os_error() {
                    Some(libc::EINTR) => continue,
                    // Disk luar dengan format lain bisa menolak cara cepat ini.
                    Some(libc::ENOTSUP | libc::EINVAL) if first => return generic::read_dir(path, device, each),
                    _ => return Err(e),
                }
            }
            n => {
                first = false;
                let mut rest = &buffer[..];
                for _ in 0..n {
                    let Some(length) = Reader(rest).u32().map(|l| l as usize) else { break };
                    if length < 24 || length > rest.len() {
                        break;
                    }
                    if let Some(entry) = parse(&rest[..length], device, &fd) {
                        each(entry);
                    }
                    rest = &rest[length..];
                }
            }
        }
    }
}

/// Pembaca berurutan yang tidak pernah keluar dari batas catatan.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, tail) = self.0.split_first_chunk::<N>()?;
        self.0 = tail;
        Some(*head)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_ne_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_ne_bytes)
    }
}

fn parse<'a>(record: &'a [u8], device: u64, dir: &OwnedFd) -> Option<Entry<'a>> {
    let mut r = Reader(record);
    r.u32()?; // panjang catatan
    let common = r.u32()?;
    let (_vol, _dir, file, ext) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);

    if common & ATTR_CMN_ERROR != 0 && r.u32()? != 0 {
        return None;
    }
    if common & ATTR_CMN_NAME == 0 {
        return None;
    }
    // Letak nama dihitung dari posisi penunjuknya sendiri.
    let here = record.len() - r.0.len();
    let offset = r.u32()? as i32;
    let length = r.u32()? as usize;
    let start = usize::try_from(here as i64 + offset as i64).ok()?;
    let name = record.get(start..start.checked_add(length)?)?;
    let name = name.strip_suffix(&[0]).unwrap_or(name);

    let dev = if common & ATTR_CMN_DEVID != 0 { r.u32()? } else { device as u32 };
    let kind = match if common & ATTR_CMN_OBJTYPE != 0 { r.u32()? } else { 0 } {
        VREG => Kind::File,
        VDIR => Kind::Dir,
        _ => Kind::Other,
    };
    let mtime = if common & ATTR_CMN_MODTIME != 0 {
        let seconds = r.u64()? as i64;
        r.u64()?;
        seconds
    } else {
        0
    };
    let bsd = if common & ATTR_CMN_FLAGS != 0 { r.u32()? } else { 0 };
    let inode = if common & ATTR_CMN_FILEID != 0 { r.u64()? } else { 0 };
    let links = if file & ATTR_FILE_LINKCOUNT != 0 { r.u32()? } else { 1 };
    let size = if file & ATTR_FILE_ALLOCSIZE != 0 { r.u64()? } else { 0 };
    let ext_flags = if ext & ATTR_CMNEXT_EXT_FLAGS != 0 { r.u64()? } else { 0 };

    let mut flags = 0;
    if bsd & SF_DATALESS != 0 {
        flags |= flag::CLOUD;
    }
    if bsd & (SF_RESTRICTED | SF_NOUNLINK | SF_IMMUTABLE | UF_IMMUTABLE) != 0 {
        flags |= flag::LOCKED;
    }
    if kind == Kind::Dir && dev != device as u32 {
        flags |= flag::MOUNT;
    }

    // Menanyakan bagian yang tidak dipakai bersama butuh satu panggilan lagi, jadi hanya
    // untuk berkas besar yang memang punya salinan APFS.
    let shared = if !var("NOPRIV") && ext_flags & EF_MAY_SHARE_BLOCKS != 0 && kind == Kind::File && size >= BIG_FILE {
        private_size(dir, name).map_or(0, |private| size.saturating_sub(private))
    } else {
        0
    };

    Some(Entry { name, kind, size, shared, links, inode, mtime, flags })
}

fn private_size(dir: &OwnedFd, name: &[u8]) -> Option<u64> {
    let name = CString::new(name).ok()?;
    let mut list = AttrList { bitmapcount: ATTR_BIT_MAP_COUNT, forkattr: ATTR_CMNEXT_PRIVATESIZE, ..Default::default() };
    let mut buffer = [0u8; 12];
    // SAFETY: semua penunjuk hidup selama panggilan dan panjangnya sesuai.
    let result = unsafe {
        getattrlistat(
            dir.as_raw_fd(),
            name.as_ptr(),
            (&raw mut list).cast(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            (FSOPT_NOFOLLOW | FSOPT_ATTR_CMN_EXTENDED) as libc::c_ulong,
        )
    };
    (result == 0).then(|| u64::from_ne_bytes(buffer[4..].try_into().unwrap()))
}

fn var(name: &'static str) -> bool {
    use std::sync::OnceLock;
    static A: OnceLock<bool> = OnceLock::new();
    static B: OnceLock<bool> = OnceLock::new();
    if name == "NOEXT" { *A.get_or_init(|| std::env::var_os("NOEXT").is_some()) } else { *B.get_or_init(|| std::env::var_os("NOPRIV").is_some()) }
}
