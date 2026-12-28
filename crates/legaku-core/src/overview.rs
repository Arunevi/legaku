//! Gambaran besar: ruang disk terpakai untuk apa saja.

use crate::disk::Disk;
use crate::tree::{NodeId, ROOT, Tree, flag};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Apps,
    Media,
    Documents,
    Projects,
    AppData,
    System,
}

impl Part {
    pub const ALL: [Part; 6] = [Part::Apps, Part::Media, Part::Documents, Part::Projects, Part::AppData, Part::System];

    pub fn title(self) -> &'static str {
        match self {
            Part::Apps => "Aplikasi",
            Part::Media => "Foto, video, musik",
            Part::Documents => "Dokumen dan unduhan",
            Part::Projects => "Koding dan folder lain",
            Part::AppData => "Data aplikasi",
            Part::System => {
                if cfg!(windows) {
                    "Windows dan lainnya"
                } else {
                    "macOS dan lainnya"
                }
            }
        }
    }
}

/// Ukuran tiap bagian, urut seperti [`Part::ALL`]. Jumlahnya sama dengan ruang yang terpakai.
pub fn parts(tree: &Tree, home: &Path, disk: &Disk) -> [(Part, u64); 6] {
    let mut sizes = [0u64; 6];
    let mut add = |part: Part, size: u64| sizes[part as usize] += size;

    let app_folders: &[&str] = if cfg!(windows) { &["C:\\Program Files", "C:\\Program Files (x86)"] } else { &["/Applications"] };
    for folder in app_folders {
        // Folder rumah contoh juga punya "Applications", tetapi itu dihitung di bawah.
        if let Some(apps) = tree.find(Path::new(folder)) {
            add(Part::Apps, tree.node(apps).size);
        }
    }
    if let Some(home) = tree.find(home) {
        for &c in tree.children(home) {
            let n = tree.node(c);
            if n.has(flag::REMOVED) {
                continue;
            }
            let part = match tree.name(c).to_str().unwrap_or("") {
                "Applications" => Part::Apps,
                "Pictures" | "Movies" | "Videos" | "Music" => Part::Media,
                "Documents" | "Desktop" | "Downloads" => Part::Documents,
                "Library" => {
                    // Alat Xcode bisa puluhan GB dan bukan data aplikasi biasa.
                    let dev = tree.child(c, "Developer".as_ref()).map_or(0, |d| tree.node(d).size);
                    add(Part::Projects, dev);
                    add(Part::AppData, n.size.saturating_sub(dev));
                    continue;
                }
                "AppData" => Part::AppData,
                ".Trash" | "$Recycle.Bin" => Part::System,
                _ => Part::Projects,
            };
            add(part, n.size);
        }
    }
    let known: u64 = sizes.iter().sum::<u64>() - sizes[Part::System as usize];
    sizes[Part::System as usize] = disk.used().saturating_sub(known);
    Part::ALL.map(|p| (p, sizes[p as usize]))
}

/// Folder-folder terbesar yang paling berguna untuk dibuka: turun terus selama satu anak
/// memuat hampir semua isi induknya, supaya tidak hanya muncul "Users" lalu "nama".
pub fn biggest_folders(tree: &Tree, home: &Path, limit: usize) -> Vec<NodeId> {
    let start = tree.find(home).unwrap_or(ROOT);
    let mut queue: Vec<NodeId> = tree.children(start).to_vec();
    let mut found = Vec::new();
    while let Some(at) = queue.iter().enumerate().max_by_key(|(_, id)| tree.node(**id).size).map(|(i, _)| i) {
        let id = queue.swap_remove(at);
        let n = tree.node(id);
        if !n.is_dir() || n.has(flag::REMOVED) {
            continue;
        }
        let first = tree.children(id).first().map(|&c| tree.node(c));
        let package = Path::new(tree.name(id)).extension().is_some();
        match first {
            Some(c)
                if !package && c.is_dir() && (c.size * 10 >= n.size * 8 || tree.name(id) == "Library" || tree.name(id) == "AppData") =>
            {
                queue.extend_from_slice(tree.children(id))
            }
            _ => found.push(id),
        }
        if found.len() == limit {
            break;
        }
    }
    found
}
