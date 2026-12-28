//! Pembaca folder yang jalan di semua sistem. Di Mac hanya dipakai untuk disk yang tidak
//! mendukung cara cepat.

use super::{Entry, Kind};
use crate::tree::flag;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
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
        each(Entry {
            name: entry.file_name().as_bytes(),
            kind,
            size: meta.blocks() * 512,
            shared: 0,
            links: if kind == Kind::Dir { 1 } else { meta.nlink() as u32 },
            inode: meta.ino(),
            mtime: meta.mtime(),
            flags: if meta.dev() != device { flag::MOUNT } else { 0 },
        });
    }
    Ok(())
}
