//! Jejak ukuran folder dari tiap pemindaian, supaya kelihatan apa yang bertambah.

use crate::rules;
use crate::tree::{NodeId, ROOT, Tree, flag};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const DAY: i64 = 86_400;

/// Folder yang lebih kecil dari ini tidak dicatat.
const MIN_KEPT: u64 = 20_000_000;
const MAX_KEPT: usize = 20_000;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub time: i64,
    /// Ruang disk yang terpakai saat itu.
    pub used: u64,
    pub root: String,
    /// Ada folder yang tidak bisa dilihat saat itu, jadi angkanya mungkin kurang lengkap.
    pub partial: bool,
    /// (nomor induk, nama, ukuran). Induk selalu lebih dulu dari isinya; yang pertama akarnya.
    pub folders: Vec<(u32, String, u64)>,
}

impl Snapshot {
    pub fn take(tree: &Tree, time: i64, used: u64, partial: bool) -> Self {
        let mut folders = vec![(0, String::new(), tree.node(ROOT).size)];
        let mut queue = std::collections::VecDeque::from([(ROOT, 0u32)]);
        while let Some((id, at)) = queue.pop_front() {
            for &c in tree.children(id) {
                let n = tree.node(c);
                // Isi folder urut dari yang terbesar.
                if n.size < MIN_KEPT || folders.len() >= MAX_KEPT {
                    break;
                }
                if n.is_dir() && !n.has(flag::REMOVED) {
                    folders.push((at, tree.name(c).to_string_lossy().into_owned(), n.size));
                    queue.push_back((c, folders.len() as u32 - 1));
                }
            }
        }
        Self { time, used, root: tree.shown_root().to_string_lossy().into_owned(), partial, folders }
    }

    fn valid(&self) -> bool {
        !self.folders.is_empty() && self.folders.iter().enumerate().skip(1).all(|(i, f)| (f.0 as usize) < i)
    }
}

/// Folder berisi semua jejak, satu berkas untuk tiap pemindaian.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Waktu semua jejak, dari yang paling lama.
    pub fn times(&self) -> Vec<i64> {
        let mut times: Vec<i64> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json")?.parse().ok())
            .collect();
        times.sort_unstable();
        times
    }

    pub fn load(&self, time: i64) -> Option<Snapshot> {
        let bytes = fs::read(self.file(time)).ok()?;
        serde_json::from_slice::<Snapshot>(&bytes).ok().filter(Snapshot::valid)
    }

    pub fn save(&self, s: &Snapshot) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let temp = self.dir.join("baru.tmp");
        fs::write(&temp, serde_json::to_vec(s)?)?;
        fs::rename(&temp, self.file(s.time))?;
        for time in crowded(&self.times()) {
            // Hanya berkas jejak buatan Legaku sendiri, dan namanya selalu angka.
            let _ = fs::remove_file(self.file(time));
        }
        Ok(())
    }

    fn file(&self, time: i64) -> PathBuf {
        self.dir.join(format!("{time}.json"))
    }
}

/// Jejak yang tidak perlu disimpan lagi: satu per hari untuk dua minggu terakhir, lalu satu per
/// minggu sampai setahun. Yang pertama di tiap hari atau minggu yang disimpan.
fn crowded(times: &[i64]) -> Vec<i64> {
    let Some(&newest) = times.last() else { return Vec::new() };
    let mut last_slot = None;
    let mut out = Vec::new();
    for &t in times {
        let age = newest - t;
        let slot = if age <= 14 * DAY { (1, t / DAY) } else { (7, t / (7 * DAY)) };
        if age > 366 * DAY || last_slot == Some(slot) && t != newest {
            out.push(t);
        } else {
            last_slot = Some(slot);
        }
    }
    out
}

/// Jejak yang paling dekat dengan `days` hari lalu. Yang terbaru sendiri tidak ikut dipilih.
pub fn closest(times: &[i64], now: i64, days: i64) -> Option<i64> {
    times.iter().copied().min_by_key(|t| (t - (now - days * DAY)).abs())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Kosong kalau foldernya sudah tidak ada.
    pub node: Option<NodeId>,
    pub path: PathBuf,
    /// Bertambah (positif) atau berkurang (negatif) berapa byte.
    pub delta: i64,
    /// Ukurannya sekarang.
    pub size: u64,
    /// Dulu belum ada, atau masih terlalu kecil untuk dicatat.
    pub new: bool,
    /// Berkas besar di dalamnya yang baru muncul atau berubah sejak saat itu.
    pub fresh: Vec<NodeId>,
}

struct Old<'a> {
    snapshot: &'a Snapshot,
    children: HashMap<u32, Vec<u32>>,
}

impl Old<'_> {
    fn child(&self, at: u32, name: &OsStr) -> Option<u32> {
        let name = name.to_string_lossy();
        self.children.get(&at)?.iter().copied().find(|&c| self.snapshot.folders[c as usize].1 == name)
    }
    fn size(&self, at: u32) -> u64 {
        self.snapshot.folders[at as usize].2
    }
}

/// Folder yang paling berubah sejak `old`, dari yang paling bertambah. Yang dilaporkan adalah
/// folder terdalam yang masih menjelaskan sebagian besar perubahannya, supaya langsung berguna.
pub fn compare(old: &Snapshot, tree: &Tree, home: &Path, min: u64) -> Vec<Change> {
    if !old.valid() || old.root != tree.shown_root().to_string_lossy() {
        return Vec::new();
    }
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (i, f) in old.folders.iter().enumerate().skip(1) {
        children.entry(f.0).or_default().push(i as u32);
    }
    let mut walk = Walk { old: Old { snapshot: old, children }, tree, home, min: min as i64, out: Vec::new() };
    walk.folder(ROOT, Some(0));
    let mut out = walk.out;
    out.sort_by(|a, b| b.delta.cmp(&a.delta).then_with(|| a.path.cmp(&b.path)));
    out
}

struct Walk<'a> {
    old: Old<'a>,
    tree: &'a Tree,
    home: &'a Path,
    min: i64,
    out: Vec<Change>,
}

impl Walk<'_> {
    fn folder(&mut self, id: NodeId, was: Option<u32>) {
        let tree = self.tree;
        let now = tree.node(id).size as i64;
        let before = was.map_or(0, |w| self.old.size(w)) as i64;
        let path = tree.path(id);

        let mut parts: Vec<(NodeId, Option<u32>, i64)> = Vec::new();
        let mut gone: Vec<u32> = Vec::new();
        if !self.whole(id, &path) {
            for &c in tree.children(id) {
                let n = tree.node(c);
                if !n.is_dir() || n.has(flag::REMOVED) {
                    continue;
                }
                let old = was.and_then(|w| self.old.child(w, tree.name(c)));
                let delta = n.size as i64 - old.map_or(0, |o| self.old.size(o)) as i64;
                if delta.abs() >= self.min {
                    parts.push((c, old, delta));
                }
            }
            for &o in was.and_then(|w| self.old.children.get(&w)).into_iter().flatten() {
                let here = tree.children(id).iter().any(|&c| {
                    tree.name(c).to_string_lossy() == self.old.snapshot.folders[o as usize].1 && !tree.node(c).has(flag::REMOVED)
                });
                if !here && self.old.size(o) as i64 >= self.min {
                    gone.push(o);
                }
            }
        }

        // Sisa perubahan yang tidak dijelaskan oleh folder di dalamnya.
        let explained: i64 = parts.iter().map(|p| p.2).sum::<i64>() - gone.iter().map(|&o| self.old.size(o) as i64).sum::<i64>();
        let rest = now - before - explained;
        let new_folder = was.is_none() && now >= self.min;
        // Folder yang seluruhnya baru lebih jelas disebut sekali daripada dipecah-pecah.
        if new_folder && id != ROOT && !self.above_home(&path) {
            let fresh = self.fresh(id);
            self.out.push(Change { node: Some(id), path, delta: now, size: now as u64, new: true, fresh });
            return;
        }
        for (c, old, _) in parts {
            self.folder(c, old);
        }
        for o in gone {
            let path = path.join(&self.old.snapshot.folders[o as usize].1);
            self.out.push(Change { node: None, path, delta: -(self.old.size(o) as i64), size: 0, new: false, fresh: Vec::new() });
        }
        if rest.abs() >= self.min && id != ROOT {
            // Hanya sisanya yang dihitung, supaya jumlahnya tidak dobel dengan folder di dalamnya.
            let fresh = self.fresh(id);
            self.out.push(Change { node: Some(id), path, delta: rest, size: now as u64, new: false, fresh });
        }
    }

    /// Induk folder rumah tidak pernah dilaporkan utuh.
    fn above_home(&self, path: &Path) -> bool {
        self.home.starts_with(path)
    }

    /// Folder yang tidak dipecah lagi: paket, hasil build, dan data satu aplikasi. Lebih dalam dari
    /// itu namanya sudah tidak berarti apa-apa bagi pengguna.
    fn whole(&self, id: NodeId, path: &Path) -> bool {
        let name = self.tree.name(id).to_string_lossy();
        if rules::is_package(&name) || id != ROOT && rules::build_folder(self.tree, id).is_some() {
            return true;
        }
        match path.strip_prefix(self.home) {
            Ok(rest) => {
                let first = rest.iter().next().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                let depth = rest.iter().count();
                if first == "Library" || first == "AppData" { depth >= 3 } else { first.starts_with('.') && depth >= 2 || depth >= 6 }
            }
            Err(_) => !self.above_home(path) && path.iter().count() >= 5,
        }
    }

    /// Berkas besar yang berubah setelah jejak itu dibuat, paling banyak tiga.
    fn fresh(&self, id: NodeId) -> Vec<NodeId> {
        let mut found = Vec::new();
        let mut stack = vec![id];
        while let Some(at) = stack.pop() {
            for &c in self.tree.children(at) {
                let n = self.tree.node(c);
                if n.has(flag::REMOVED) || (n.size as i64) < self.min / 10 || n.mtime < self.old.snapshot.time {
                    continue;
                }
                if n.is_dir() { stack.push(c) } else { found.push(c) }
            }
        }
        found.sort_by_key(|&c| std::cmp::Reverse(self.tree.node(c).size));
        found.truncate(3);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jejak_lama_dijarangkan() {
        let now = 20_000 * DAY;
        // Empat kali sehari selama 60 hari.
        let times: Vec<i64> = (0..240).map(|i| now - (239 - i) * DAY / 4).collect();
        let gone = crowded(&times);
        let kept: Vec<i64> = times.iter().copied().filter(|t| !gone.contains(t)).collect();
        assert!(kept.contains(&now));
        assert!((18..=26).contains(&kept.len()), "{}", kept.len());
        // Sekali dijarangkan, tidak ada lagi yang dibuang kecuali waktunya maju.
        assert!(crowded(&kept).is_empty());
    }

    #[test]
    fn jejak_terdekat() {
        let now = 100 * DAY;
        let times = [now - 40 * DAY, now - 8 * DAY, now - DAY];
        assert_eq!(closest(&times, now, 7), Some(now - 8 * DAY));
        assert_eq!(closest(&times, now, 30), Some(now - 40 * DAY));
        assert_eq!(closest(&[], now, 7), None);
    }
}
