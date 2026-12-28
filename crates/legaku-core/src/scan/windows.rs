//! Pembaca folder khusus Windows lewat `FileIdBothDirectoryInfo`.
//!
//! Sama seperti `getattrlistbulk` di Mac: satu panggilan mengembalikan ratusan nama sekaligus
//! dengan ukuran di disk, nomor berkas, dan atributnya, jadi tidak ada berkas yang dibuka satu per satu.

use super::{Entry, Kind};
use crate::os;
use crate::tree::flag;
use std::ffi::OsString;
use std::io;
use std::mem::offset_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use windows::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows::Wdk::Storage::FileSystem::*;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, HANDLE, NTSTATUS, RtlNtStatusToDosError, UNICODE_STRING};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::IO_STATUS_BLOCK;
use windows::core::PWSTR;

/// Membuka folder dari induknya yang masih terbuka, atau dari alamat lengkapnya.
pub fn open(path: &Path, parent: Option<&OwnedHandle>) -> io::Result<OwnedHandle> {
    let (Some(parent), Some(name)) = (parent, path.file_name()) else {
        let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL;
        return os::open(path, FILE_LIST_DIRECTORY.0, flags);
    };
    let mut wide: Vec<u16> = name.encode_wide().collect();
    let length = (wide.len() * 2) as u16;
    let name = UNICODE_STRING { Length: length, MaximumLength: length, Buffer: PWSTR(wide.as_mut_ptr()) };
    let attributes = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: HANDLE(parent.as_raw_handle()),
        ObjectName: &name,
        ..Default::default()
    };
    let mut handle = HANDLE::default();
    let mut status = IO_STATUS_BLOCK::default();
    // SAFETY: semua struktur hidup selama panggilan; pegangan yang sah langsung dipegang OwnedHandle.
    unsafe {
        NtOpenFile(
            &mut handle,
            (FILE_LIST_DIRECTORY | SYNCHRONIZE).0,
            &attributes,
            &mut status,
            (FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0,
            (FILE_DIRECTORY_FILE
                | FILE_SYNCHRONOUS_IO_NONALERT
                | FILE_OPEN_FOR_BACKUP_INTENT
                | FILE_OPEN_REPARSE_POINT
                | FILE_OPEN_NO_RECALL)
                .0,
        )
        .ok()
        .map_err(|e| io::Error::from_raw_os_error(RtlNtStatusToDosError(NTSTATUS(e.code().0 & !0x1000_0000)) as i32))?;
        Ok(OwnedHandle::from_raw_handle(handle.0))
    }
}

pub fn read_dir(handle: &OwnedHandle, _: &Path, _: u64, buffer: &mut [u64], each: &mut dyn FnMut(Entry)) -> io::Result<()> {
    let raw = HANDLE(handle.as_raw_handle());
    let bytes = size_of_val(buffer);
    let mut name = Vec::with_capacity(256);
    loop {
        // SAFETY: buffer hidup selama panggilan, panjangnya sesuai, dan rata 8 byte seperti yang diminta.
        let result = unsafe { GetFileInformationByHandleEx(raw, FileIdBothDirectoryInfo, buffer.as_mut_ptr().cast(), bytes as u32) };
        if let Err(e) = result {
            return if e.code() == ERROR_NO_MORE_FILES.to_hresult() || e.code() == ERROR_FILE_NOT_FOUND.to_hresult() {
                Ok(())
            } else {
                Err(os::plain_error(e))
            };
        }
        // SAFETY: buffer sebanyak `bytes` byte milik kita, dan u8 boleh membaca isi apa pun.
        let filled = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), bytes) };
        let mut at = 0;
        while let Some(record) = filled.get(at..) {
            let Some(next) = one(record, &mut name, each) else { break };
            if next == 0 {
                break;
            }
            at += next;
        }
    }
}

/// Membaca satu catatan, tanpa pernah keluar dari batas buffer. Hasilnya jarak ke catatan berikutnya.
fn one(record: &[u8], name: &mut Vec<u8>, each: &mut dyn FnMut(Entry)) -> Option<usize> {
    type Info = FILE_ID_BOTH_DIR_INFO;
    let u32_at = |at: usize| Some(u32::from_ne_bytes(record.get(at..at + 4)?.try_into().unwrap()));
    let u64_at = |at: usize| Some(u64::from_ne_bytes(record.get(at..at + 8)?.try_into().unwrap()));

    let next = u32_at(offset_of!(Info, NextEntryOffset))? as usize;
    let length = u32_at(offset_of!(Info, FileNameLength))? as usize;
    let start = offset_of!(Info, FileName);
    let units = record.get(start..start + length)?.chunks_exact(2).map(|c| u16::from_ne_bytes([c[0], c[1]]));

    name.clear();
    if units.clone().all(|u| u < 0x80) {
        name.extend(units.map(|u| u as u8));
    } else {
        // Nama dengan huruf di luar ASCII jarang, jadi alokasi di sini tidak terasa.
        let units: Vec<u16> = units.collect();
        name.extend_from_slice(OsString::from_wide(&units).as_encoded_bytes());
    }
    if name.as_slice() == b"." || name.as_slice() == b".." {
        return Some(next);
    }

    let attributes = u32_at(offset_of!(Info, FileAttributes))?;
    // Untuk reparse point, bagian ini berisi tandanya, bukan ukuran atribut tambahan.
    let tag = if attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 { u32_at(offset_of!(Info, EaSize))? } else { 0 };
    let link = tag & os::NAME_SURROGATE != 0;
    let kind = if link {
        Kind::Other
    } else if attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
        Kind::Dir
    } else {
        Kind::File
    };
    each(Entry {
        name,
        kind,
        size: if kind == Kind::File { u64_at(offset_of!(Info, AllocationSize))? } else { 0 },
        shared: 0,
        // Windows tidak menyebut jumlah namanya di sini; nol berarti "belum tahu".
        links: if kind == Kind::File { 0 } else { 1 },
        inode: u64_at(offset_of!(Info, FileId))?,
        mtime: os::unix_seconds(u64_at(offset_of!(Info, LastWriteTime))?),
        flags: if attributes & os::CLOUD_ATTRIBUTES != 0 { flag::CLOUD } else { 0 },
    });
    Some(next)
}
