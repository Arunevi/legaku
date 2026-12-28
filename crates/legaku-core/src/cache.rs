//! Menyimpan hasil pindai terakhir, supaya Legaku langsung terbuka dengan isinya sementara
//! pemindaian baru berjalan di belakang.
//!
//! Isinya hanya untuk ditampilkan. Sebelum apa pun dipindahkan, penjaga tetap memeriksa keadaan
//! disk saat itu, jadi hasil yang sudah basi tidak bisa membuat berkas yang salah terbawa.

use crate::tree::Tree;
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"LEGAKU02";
/// Lebih besar dari ini berarti berkasnya rusak.
const MAX_NODES: usize = 1 << 28;

/// Keterangan yang ikut disimpan bersama pohonnya.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub time: i64,
    pub files: u64,
}

pub fn save(file: &Path, tree: &Tree, info: Info) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let (nodes, names, roots) = tree.export();
    let mut body = Vec::with_capacity(nodes.len() * 47 + names.len() + 256);
    body.extend_from_slice(&info.time.to_le_bytes());
    body.extend_from_slice(&info.files.to_le_bytes());
    for root in roots {
        let bytes = root.as_os_str().as_encoded_bytes();
        body.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        body.extend_from_slice(bytes);
    }
    body.extend_from_slice(&(nodes.len() as u32).to_le_bytes());
    body.extend_from_slice(&(names.len() as u32).to_le_bytes());
    body.extend_from_slice(&names);
    for n in &nodes {
        body.extend_from_slice(&n.parent.to_le_bytes());
        body.extend_from_slice(&n.name_len.to_le_bytes());
        body.extend_from_slice(&n.flags.to_le_bytes());
        body.push(n.markers);
        for number in [n.size, n.shared, n.mtime as u64, n.own_mtime as u64, n.inode] {
            body.extend_from_slice(&number.to_le_bytes());
        }
        body.extend_from_slice(&n.files.to_le_bytes());
    }
    let temp = file.with_extension("baru");
    let mut f = fs::File::create(&temp)?;
    f.write_all(MAGIC)?;
    // Sidik jarinya menggugurkan berkas yang tertulis setengah.
    f.write_all(blake3::hash(&body).as_bytes())?;
    f.write_all(&body)?;
    drop(f);
    fs::rename(&temp, file)
}

pub fn load(file: &Path) -> Option<(Tree, Info)> {
    let mut bytes = Vec::new();
    fs::File::open(file).ok()?.read_to_end(&mut bytes).ok()?;
    let rest = bytes.strip_prefix(MAGIC)?;
    let (hash, body) = rest.split_at_checked(32)?;
    if blake3::hash(body).as_bytes() != hash {
        return None;
    }
    let mut r = Reader(body);
    let info = Info { time: r.u64()? as i64, files: r.u64()? };
    let mut roots = Vec::new();
    for _ in 0..2 {
        let len = r.u32()? as usize;
        // SAFETY: ditulis oleh `save` dari alamat yang sah, dan sidik jarinya sudah cocok.
        roots.push(unsafe { crate::os::name_from_bytes(r.take(len)?) }.into());
    }
    let (count, names_len) = (r.u32()? as usize, r.u32()? as usize);
    if count == 0 || count > MAX_NODES {
        return None;
    }
    let names = r.take(names_len)?.to_vec();
    let mut nodes = Vec::with_capacity(count);
    let mut name_at = 0u32;
    for i in 0..count {
        let (parent, name_len, flags, markers) = (r.u32()?, r.u16()?, r.u16()?, r.u8()?);
        let (size, shared, mtime, own_mtime, inode) = (r.u64()?, r.u64()?, r.u64()? as i64, r.u64()? as i64, r.u64()?);
        let files = r.u32()?;
        if parent as usize >= count || i > 0 && parent as usize == i {
            return None;
        }
        nodes.push(Saved { parent, name_at, name_len, flags, markers, size, shared, files, mtime, own_mtime, inode });
        name_at += name_len as u32;
    }
    let shown = roots.pop()?;
    let real = roots.pop()?;
    (name_at as usize == names.len()).then(|| Tree::import(nodes, names, real, shown)).flatten().map(|t| (t, info))
}

/// Satu simpul seperti disimpan di berkas. Ukurannya sudah termasuk isinya.
#[derive(Clone, Debug)]
pub(crate) struct Saved {
    pub parent: u32,
    pub name_at: u32,
    pub name_len: u16,
    pub flags: u16,
    pub markers: u8,
    pub size: u64,
    pub shared: u64,
    pub files: u32,
    pub mtime: i64,
    pub own_mtime: i64,
    pub inode: u64,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|a| a[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }
    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }
}
