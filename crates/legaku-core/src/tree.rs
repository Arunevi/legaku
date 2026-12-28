//! Hasil pemindaian dalam bentuk pohon yang padat di memori.
//!
//! Folder dan berkas besar disimpan satu per satu. Berkas kecil hanya dijumlahkan ke foldernya,
//! sehingga jutaan berkas tetap muat di memori yang kecil.

use crate::cache::Saved;
use crate::guard;
use crate::os;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

pub const ROOT: NodeId = 0;
pub type NodeId = u32;

/// Berkas di bawah ukuran ini tidak disimpan satu per satu.
pub const BIG_FILE: u64 = 1024 * 1024;

pub mod flag {
    pub const DIR: u16 = 1 << 0;
    /// macOS menolak akses ke folder ini.
    pub const DENIED: u16 = 1 << 1;
    /// Isinya ada di iCloud, belum diunduh ke Mac.
    pub const CLOUD: u16 = 1 << 2;
    /// Dilindungi sistem (SIP) atau dikunci.
    pub const LOCKED: u16 = 1 << 3;
    /// Disk lain yang terpasang di sini, sengaja tidak ikut dipindai.
    pub const MOUNT: u16 = 1 << 4;
    /// Sudah dipindahkan ke Tong Sampah sejak dipindai.
    pub const REMOVED: u16 = 1 << 5;
    /// Ada berkas kecil di dalamnya yang isinya di iCloud.
    pub const HOLDS_CLOUD: u16 = 1 << 6;
    /// Ada berkas kecil di dalamnya yang dikunci.
    pub const HOLDS_LOCKED: u16 = 1 << 7;
    /// Di sini atau di dalamnya ada sesuatu yang mungkin ditolak penjaga, jadi perlu ditelusuri.
    /// Tanpa tanda ini, penjaga tidak perlu melihat isinya satu per satu.
    pub const CAREFUL: u16 = 1 << 8;
    /// Semua tanda yang membuat penjaga menolak.
    pub const REFUSED: u16 = DENIED | CLOUD | LOCKED | MOUNT | HOLDS_CLOUD | HOLDS_LOCKED;
}

/// Berkas penanda di sebuah folder. Dipakai untuk mengenali folder proyek.
pub mod marker {
    pub const PACKAGE_JSON: u8 = 1 << 0;
    pub const CARGO_TOML: u8 = 1 << 1;
    pub const PODFILE: u8 = 1 << 2;
    pub const PYVENV: u8 = 1 << 3;
    pub const GRADLE: u8 = 1 << 4;
    pub const COMPOSER: u8 = 1 << 5;

    pub fn of(name: &[u8]) -> u8 {
        match name {
            b"package.json" => PACKAGE_JSON,
            b"Cargo.toml" => CARGO_TOML,
            b"Podfile" => PODFILE,
            b"pyvenv.cfg" => PYVENV,
            b"build.gradle" | b"build.gradle.kts" => GRADLE,
            b"composer.json" => COMPOSER,
            _ => 0,
        }
    }
}

/// Simpul mentah dari satu pekerja pemindai. `parent` masih berupa nomor gabungan pekerja+urutan.
#[derive(Clone, Debug)]
pub(crate) struct RawNode {
    pub parent: u32,
    pub name_at: u32,
    pub name_len: u16,
    pub depth: u16,
    pub flags: u16,
    pub size: u64,
    pub shared: u64,
    pub files: u32,
    pub mtime: i64,
    pub inode: u64,
}

/// Jumlah berkas kecil di satu folder, dititipkan oleh pekerja yang membacanya.
pub(crate) struct RawSums {
    pub dir: u32,
    pub flags: u16,
    pub markers: u8,
    pub size: u64,
    pub shared: u64,
    pub files: u32,
    pub mtime: i64,
}

impl RawSums {
    /// Hanya mencatat bahwa `size` di simpul itu ternyata dipakai bersama nama lain.
    pub fn sharing(node: u32, size: u64) -> Self {
        Self { dir: node, flags: 0, markers: 0, size: 0, shared: size, files: 0, mtime: 0 }
    }
}

#[derive(Default)]
pub(crate) struct RawPart {
    pub nodes: Vec<RawNode>,
    pub sums: Vec<RawSums>,
    pub names: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: NodeId,
    name_at: u32,
    name_len: u16,
    pub flags: u16,
    pub markers: u8,
    depth: u16,
    /// Ruang disk yang benar-benar terpakai, termasuk isi folder.
    pub size: u64,
    /// Bagian dari `size` yang juga dipakai berkas lain (salinan APFS atau hard link),
    /// jadi belum tentu lega kalau yang ini dihapus.
    pub shared: u64,
    pub files: u32,
    /// Perubahan terbaru di dalamnya, detik Unix.
    pub mtime: i64,
    /// Perubahan terbaru dari berkas kecil yang langsung berada di folder ini.
    pub own_mtime: i64,
    pub inode: u64,
    child_at: u32,
    child_len: u32,
}

impl Node {
    pub fn is_dir(&self) -> bool {
        self.flags & flag::DIR != 0
    }
    pub fn has(&self, f: u16) -> bool {
        self.flags & f != 0
    }
    /// Perkiraan paling hati-hati atas ruang yang lega kalau ini dihapus.
    pub fn reclaimable(&self) -> u64 {
        self.size.saturating_sub(self.shared)
    }
}

#[derive(Clone)]
pub struct Tree {
    nodes: Vec<Node>,
    names: Vec<u8>,
    children: Vec<NodeId>,
    /// Folder yang benar-benar dibaca.
    real_root: PathBuf,
    /// Alamat yang dikenal pengguna untuk folder itu.
    shown_root: PathBuf,
}

pub(crate) const PART_BITS: u32 = 5;
pub(crate) const INDEX_BITS: u32 = 32 - PART_BITS;
pub(crate) const NO_PARENT: u32 = u32::MAX;

impl Tree {
    /// Menggabungkan potongan dari semua pekerja. Simpul pertama potongan pertama adalah akarnya.
    pub(crate) fn assemble(parts: Vec<RawPart>, real_root: PathBuf, shown_root: PathBuf) -> Self {
        let total: usize = parts.iter().map(|p| p.nodes.len()).sum();
        let mut nodes = Vec::with_capacity(total);
        let mut names = Vec::with_capacity(parts.iter().map(|p| p.names.len()).sum());
        let mut offsets = Vec::with_capacity(parts.len());
        let mut at = 0u32;
        for p in &parts {
            offsets.push(at);
            at += p.nodes.len() as u32;
        }
        let global = |packed: u32| {
            if packed == NO_PARENT { ROOT } else { offsets[(packed >> INDEX_BITS) as usize] + (packed & ((1 << INDEX_BITS) - 1)) }
        };
        let mut sums = Vec::with_capacity(parts.len());
        for p in parts {
            sums.push(p.sums);
            let name_base = names.len() as u32;
            names.extend_from_slice(&p.names);
            nodes.extend(p.nodes.into_iter().map(|r| Node {
                parent: global(r.parent),
                name_at: name_base + r.name_at,
                name_len: r.name_len,
                flags: r.flags,
                markers: 0,
                depth: r.depth,
                size: r.size,
                shared: r.shared,
                files: r.files,
                mtime: r.mtime,
                own_mtime: 0,
                inode: r.inode,
                child_at: 0,
                child_len: 0,
            }));
        }

        for s in sums.into_iter().flatten() {
            let n = &mut nodes[global(s.dir) as usize];
            n.flags |= s.flags;
            n.markers |= s.markers;
            n.size += s.size;
            n.shared += s.shared;
            n.files += s.files;
            n.mtime = n.mtime.max(s.mtime);
            n.own_mtime = n.own_mtime.max(s.mtime);
        }

        let mut tree = Tree { nodes, names, children: Vec::new(), real_root, shown_root };
        tree.roll_up();
        tree.link_children();
        tree
    }

    /// Semua simpul dan namanya untuk disimpan. Nama ditulis ulang urut simpulnya, tanpa sisa.
    pub(crate) fn export(&self) -> (Vec<Saved>, Vec<u8>, [&Path; 2]) {
        let mut names = Vec::with_capacity(self.names.len());
        let nodes = self
            .nodes
            .iter()
            .map(|n| {
                let name_at = names.len() as u32;
                names.extend_from_slice(self.raw_name(n));
                Saved {
                    parent: n.parent,
                    name_at,
                    name_len: n.name_len,
                    flags: n.flags,
                    markers: n.markers,
                    size: n.size,
                    shared: n.shared,
                    files: n.files,
                    mtime: n.mtime,
                    own_mtime: n.own_mtime,
                    inode: n.inode,
                }
            })
            .collect();
        (nodes, names, [&self.real_root, &self.shown_root])
    }

    /// Kebalikan dari [`Tree::export`]. `None` kalau susunannya tidak masuk akal.
    pub(crate) fn import(saved: Vec<Saved>, names: Vec<u8>, real_root: PathBuf, shown_root: PathBuf) -> Option<Self> {
        let nodes: Vec<Node> = saved
            .into_iter()
            .map(|n| Node {
                parent: n.parent,
                name_at: n.name_at,
                name_len: n.name_len,
                flags: n.flags,
                markers: n.markers,
                depth: 0,
                size: n.size,
                shared: n.shared,
                files: n.files,
                mtime: n.mtime,
                own_mtime: n.own_mtime,
                inode: n.inode,
                child_at: 0,
                child_len: 0,
            })
            .collect();
        let mut tree = Tree { nodes, names, children: Vec::new(), real_root, shown_root };
        tree.link_children();
        // Setiap simpul harus terjangkau dari akar, supaya tidak ada jalur yang berputar.
        let mut reached = 0;
        let mut stack = vec![ROOT];
        while let Some(id) = stack.pop() {
            reached += 1;
            stack.extend_from_slice(tree.children(id));
        }
        (reached == tree.nodes.len()).then_some(tree)
    }

    /// Menjumlahkan isi dari folder terdalam ke atas.
    fn roll_up(&mut self) {
        let max = self.nodes.iter().map(|n| n.depth).max().unwrap_or(0) as usize;
        let mut starts = vec![0u32; max + 2];
        for n in &self.nodes {
            starts[n.depth as usize + 1] += 1;
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let mut order = vec![0u32; self.nodes.len()];
        for (i, n) in self.nodes.iter().enumerate() {
            let slot = &mut starts[n.depth as usize];
            order[*slot as usize] = i as u32;
            *slot += 1;
        }
        for &id in order.iter().rev() {
            let n = &self.nodes[id as usize];
            if n.has(flag::REFUSED) || guard::name_needs_care(self.raw_name(n)) {
                self.nodes[id as usize].flags |= flag::CAREFUL;
            }
            if id == ROOT {
                continue;
            }
            let (parent, size, shared, files, mtime, careful) = {
                let n = &self.nodes[id as usize];
                (n.parent, n.size, n.shared, n.files, n.mtime, n.flags & flag::CAREFUL)
            };
            let p = &mut self.nodes[parent as usize];
            p.flags |= careful;
            p.size += size;
            p.shared += shared;
            p.files = p.files.saturating_add(files);
            p.mtime = p.mtime.max(mtime);
        }
    }

    fn link_children(&mut self) {
        for i in 1..self.nodes.len() {
            let parent = self.nodes[i].parent as usize;
            self.nodes[parent].child_len += 1;
        }
        let mut at = 0;
        for n in &mut self.nodes {
            n.child_at = at;
            at += n.child_len;
        }
        let mut fill: Vec<u32> = self.nodes.iter().map(|n| n.child_at).collect();
        self.children = vec![0; at as usize];
        for i in 1..self.nodes.len() {
            let slot = &mut fill[self.nodes[i].parent as usize];
            self.children[*slot as usize] = i as u32;
            *slot += 1;
        }
        let (nodes, names) = (&self.nodes, &self.names);
        let name = |n: &Node| &names[n.name_at as usize..][..n.name_len as usize];
        for n in nodes {
            let range = n.child_at as usize..(n.child_at + n.child_len) as usize;
            self.children[range].sort_unstable_by(|a, b| {
                let (a, b) = (&nodes[*a as usize], &nodes[*b as usize]);
                b.size.cmp(&a.size).then_with(|| name(a).cmp(name(b)))
            });
        }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id as usize]
    }
    /// Isi folder, dari yang terbesar.
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        let n = self.node(id);
        &self.children[n.child_at as usize..(n.child_at + n.child_len) as usize]
    }
    pub fn name(&self, id: NodeId) -> &OsStr {
        if id == ROOT {
            return self.shown_root.file_name().unwrap_or(self.shown_root.as_os_str());
        }
        let n = self.node(id);
        // SAFETY: potongan ini persis satu nama utuh yang ditulis pemindai.
        unsafe { os::name_from_bytes(self.raw_name(n)) }
    }
    fn raw_name(&self, n: &Node) -> &[u8] {
        &self.names[n.name_at as usize..][..n.name_len as usize]
    }
    pub fn shown_root(&self) -> &Path {
        &self.shown_root
    }
    pub fn real_root(&self) -> &Path {
        &self.real_root
    }

    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut chain = Vec::new();
        let mut at = id;
        while at != ROOT {
            chain.push(at);
            at = self.node(at).parent;
        }
        let mut path = self.shown_root.clone();
        path.extend(chain.into_iter().rev().map(|i| self.name(i)));
        path
    }

    pub fn child(&self, id: NodeId, name: &OsStr) -> Option<NodeId> {
        self.children(id).iter().copied().find(|&c| self.name(c) == name)
    }

    /// Seperti [`Tree::child`], tetapi di Windows huruf besar dan kecil dianggap sama.
    pub fn child_like(&self, id: NodeId, name: &OsStr) -> Option<NodeId> {
        self.child(id, name).or_else(|| {
            cfg!(windows).then(|| self.children(id).iter().copied().find(|&c| self.name(c).eq_ignore_ascii_case(name))).flatten()
        })
    }

    pub fn find(&self, path: &Path) -> Option<NodeId> {
        let rest = path.strip_prefix(&self.shown_root).ok()?;
        let mut at = ROOT;
        for part in rest.components() {
            let Component::Normal(name) = part else { return None };
            at = self.child(at, name)?;
        }
        Some(at)
    }

    /// Jumlah berkas kecil yang tidak disimpan satu per satu di folder ini, beserta ukurannya.
    pub fn small_files(&self, id: NodeId) -> (u32, u64) {
        let n = self.node(id);
        let (mut files, mut size) = (n.files, n.size);
        for &c in self.children(id) {
            let c = self.node(c);
            if !c.has(flag::REMOVED) {
                files = files.saturating_sub(c.files);
                size = size.saturating_sub(c.size);
            }
        }
        (files, size)
    }

    /// Menandai simpul sudah dipindahkan dan mengurangi ukuran semua folder di atasnya.
    pub fn mark_removed(&mut self, id: NodeId) {
        if id == ROOT || self.node(id).has(flag::REMOVED) {
            return;
        }
        self.nodes[id as usize].flags |= flag::REMOVED;
        self.adjust_ancestors(id, |total, part| total.saturating_sub(part));
    }

    /// Kebalikan dari [`Tree::mark_removed`], dipakai saat barang dikembalikan.
    pub fn unmark_removed(&mut self, id: NodeId) {
        if !self.node(id).has(flag::REMOVED) {
            return;
        }
        self.nodes[id as usize].flags &= !flag::REMOVED;
        self.adjust_ancestors(id, |total, part| total.saturating_add(part));
    }

    /// Berhenti di folder yang sudah ditandai pindah: ukurannya sudah tidak dihitung di atasnya.
    fn adjust_ancestors(&mut self, id: NodeId, apply: impl Fn(u64, u64) -> u64) {
        let n = self.node(id);
        let (size, shared, files) = (n.size, n.shared, n.files);
        let mut at = id;
        while at != ROOT {
            at = self.nodes[at as usize].parent;
            let p = &mut self.nodes[at as usize];
            p.size = apply(p.size, size);
            p.shared = apply(p.shared, shared);
            p.files = apply(p.files as u64, files as u64).min(u32::MAX as u64) as u32;
            if p.has(flag::REMOVED) {
                break;
            }
        }
    }
}
