//! Pembaca folder yang jalan di semua sistem. Di Mac hanya dipakai untuk disk yang tidak
//! mendukung cara cepat, dan di Windows hanya sebagai pembanding kecepatan.

use super::{Entry, Kind};
use crate::os;
use crate::tree::flag;
use std::io;
use std::path::Path;

pub fn read_dir(path: &Path, device: u64, each: &mut dyn FnMut(Entry)) -> io::Result<()> {
    for entry in std::fs::read_dir(path)? {
        let Ok(entry) = entry else { continue };
        // `DirEntry::metadata` tidak mengikuti symlink.
        let Ok(meta) = entry.metadata() else { continue };
        let kind = if meta.is_dir() {
            Kind::Dir
        } else if meta.is_file() {
            Kind::File
        } else {
            Kind::Other
        };
        let name = entry.file_name();
        let name = os::name_bytes(&name);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            each(Entry {
                name,
                kind,
                size: meta.blocks() * 512,
                shared: 0,
                links: if kind == Kind::Dir { 1 } else { meta.nlink() as u32 },
                inode: meta.ino(),
                mtime: meta.mtime(),
                flags: if meta.dev() != device { flag::MOUNT } else { 0 },
            });
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            let _ = device;
            each(Entry {
                name,
                kind,
                size: if kind == Kind::File { meta.len().next_multiple_of(4096) } else { 0 },
                shared: 0,
                links: 1,
                inode: 0,
                mtime: os::unix_seconds(meta.last_write_time()),
                flags: if meta.file_attributes() & os::CLOUD_ATTRIBUTES != 0 { flag::CLOUD } else { 0 },
            });
        }
    }
    Ok(())
}
