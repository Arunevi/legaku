//! Berkas kembar: berkas pribadi yang isinya sama persis.
//!
//! Urutannya dari yang paling murah: panjangnya harus sama, lalu cuplikan awal, tengah, dan
//! akhirnya, lalu sidik jari seluruh isinya. Sidik jari hanya dipakai untuk menemukan. Tepat sebelum
//! satu salinan dipindahkan, isinya dibandingkan lagi byte demi byte dengan salinan yang disimpan.

use crate::guard::{Guard, Refusal, Target};
use crate::os;
use crate::rules;
use crate::trash::{Bin, Failure, Moved};
use crate::tree::{NodeId, ROOT, Tree, flag};
use std::collections::HashMap;
use std::hash::Hash;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};

const SAMPLE: usize = 16 * 1024;
const CHUNK: usize = 1024 * 1024;

#[derive(Default)]
pub struct Progress {
    /// Byte yang sudah dibaca dan yang perlu dibaca, untuk mengisi batang kemajuan.
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub files: AtomicU64,
    cancel: AtomicBool,
}

impl Progress {
    pub fn cancel(&self) {
        self.cancel.store(true, Relaxed);
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Relaxed)
    }
}

#[derive(Clone, Debug)]
pub struct Copy {
    pub node: NodeId,
    pub target: Target,
    /// Boleh dipindahkan atau tidak. Yang tidak boleh tetap ditampilkan karena bisa jadi salinan
    /// yang disimpan.
    pub allowed: Result<(), Refusal>,
}

#[derive(Clone, Debug)]
pub struct Group {
    /// Ruang yang dipakai satu salinan.
    pub size: u64,
    pub copies: Vec<Copy>,
    /// Salinan yang disarankan untuk disimpan.
    pub keep: usize,
}

impl Group {
    /// Ruang yang lega kalau hanya satu yang disimpan.
    pub fn extra(&self) -> u64 {
        self.copies.iter().enumerate().filter(|(i, c)| *i != self.keep && c.allowed.is_ok()).map(|(_, c)| c.target.size).sum()
    }
}

/// Berkas yang layak dibandingkan: berkas pribadi mulai 1 MB, di luar folder aplikasi, folder
/// tersembunyi, paket, dan hasil build.
pub fn candidates(tree: &Tree, home: &Path, from: Option<NodeId>) -> Vec<NodeId> {
    let Some(home) = tree.find(home) else { return Vec::new() };
    let app_folders: &[&str] = if cfg!(windows) { &["AppData", "Application Data"] } else { &["Library", "Applications"] };
    let mut stack: Vec<NodeId> =
        tree.children(home).iter().copied().filter(|&c| !app_folders.iter().any(|a| tree.name(c).eq_ignore_ascii_case(a))).collect();
    let mut out = Vec::new();
    while let Some(id) = stack.pop() {
        let n = tree.node(id);
        // Membuka berkas yang masih di awan akan mengunduhnya.
        if n.has(flag::REMOVED | flag::CLOUD | flag::MOUNT) {
            continue;
        }
        if !n.is_dir() {
            out.push(id);
            continue;
        }
        let name = tree.name(id).to_string_lossy();
        if name.starts_with('.') || rules::is_package(&name) || rules::build_folder(tree, id).is_some() {
            continue;
        }
        stack.extend_from_slice(tree.children(id));
    }
    if let Some(from) = from {
        out.retain(|&id| under(tree, id, from));
    }
    out
}

fn under(tree: &Tree, mut id: NodeId, folder: NodeId) -> bool {
    loop {
        if id == folder {
            return true;
        }
        if id == ROOT {
            return false;
        }
        id = tree.node(id).parent;
    }
}

struct File {
    node: NodeId,
    path: PathBuf,
    len: u64,
    dev: u64,
    inode: u64,
}

/// Mencari kelompok berkas kembar, dari yang paling melegakan. `None` kalau dibatalkan.
pub fn find(tree: &Tree, guard: &Guard, nodes: &[NodeId], progress: &Progress) -> Option<Vec<Group>> {
    let files: Vec<File> = parallel(nodes, progress, |&node| {
        let path = tree.path(node);
        let meta = os::meta(&path).ok()?;
        let n = tree.node(node);
        // Yang berubah sejak dipindai dilewati; ukurannya di pohon sudah tidak benar.
        let same = meta.inode == n.inode && meta.mtime == n.mtime && !meta.is_dir && !meta.is_link && !meta.cloud;
        same.then_some(File { node, path, len: meta.len, dev: meta.dev, inode: meta.inode })
    })?
    .into_iter()
    .flatten()
    .collect();

    // Dua nama untuk berkas yang sama bukan salinan: menghapus salah satunya tidak melegakan apa pun.
    let mut seen = std::collections::HashSet::new();
    let files: Vec<File> = files.into_iter().filter(|f| f.len > 0 && seen.insert((f.dev, f.inode))).collect();
    let files = only_shared(files, |f| f.len);

    let sampled = parallel(&files, progress, |f| sample(&f.path, f.len).ok())?;
    let files = only_shared(files.into_iter().zip(sampled).filter_map(|(f, s)| Some((f, s?))).collect(), |(f, s)| (f.len, *s));

    progress.total.store(files.iter().map(|(f, _)| f.len).sum(), Relaxed);
    progress.files.store(files.len() as u64, Relaxed);
    let hashed = parallel(&files, progress, |(f, _)| hash(&f.path, f.len, progress).ok())?;

    let mut groups: HashMap<(u64, [u8; 32]), Vec<File>> = HashMap::new();
    for ((f, _), h) in files.into_iter().zip(hashed) {
        if let Some(h) = h {
            groups.entry((f.len, h)).or_default().push(f);
        }
    }
    let mut out: Vec<Group> = groups.into_values().filter(|g| g.len() > 1).filter_map(|g| group(tree, guard, g)).collect();
    out.sort_by(|a, b| b.extra().cmp(&a.extra()).then_with(|| a.copies[0].target.path.cmp(&b.copies[0].target.path)));
    Some(out)
}

fn group(tree: &Tree, guard: &Guard, mut files: Vec<File>) -> Option<Group> {
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let copies: Vec<Copy> = files
        .into_iter()
        .map(|f| Copy { node: f.node, target: Target::from_tree(tree, f.node), allowed: guard.check_tree(tree, f.node) })
        .collect();
    let keep = best_to_keep(&copies, guard.home());
    let group = Group { size: copies.iter().map(|c| tree.node(c.node).size).max()?, copies, keep };
    // Salinan APFS berbagi ruang di disk, jadi membuangnya tidak melegakan apa pun.
    (group.extra() * 2 > group.size).then_some(group)
}

/// Yang disarankan disimpan: yang memang tidak boleh dipindahkan, lalu yang letaknya paling rapi,
/// lalu yang paling lama.
fn best_to_keep(copies: &[Copy], home: &Path) -> usize {
    let messy = |p: &Path| {
        let text = p.strip_prefix(home).unwrap_or(p).to_string_lossy().to_lowercase();
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        let place = ["downloads", "desktop", "temp", "tmp"].iter().any(|w| text.split(['/', '\\']).any(|part| part == *w));
        let numbered = stem.ends_with(')') && stem.rsplit('(').next().is_some_and(|n| n.trim_end_matches(')').parse::<u32>().is_ok());
        let copy = stem.ends_with(" copy") || stem.contains("salinan") || stem.contains("- copy") || stem.starts_with("copy of ");
        place as u8 + (numbered || copy) as u8 * 2
    };
    (0..copies.len())
        .min_by_key(|&i| {
            let c = &copies[i];
            (c.allowed.is_ok(), messy(&c.target.path), c.target.mtime, c.target.path.as_os_str().len())
        })
        .unwrap_or(0)
}

/// Hanya menyisakan yang kuncinya dimiliki lebih dari satu barang.
fn only_shared<T, K: Hash + Eq>(items: Vec<T>, key: impl Fn(&T) -> K) -> Vec<T> {
    let mut count: HashMap<K, u32> = HashMap::new();
    for i in &items {
        *count.entry(key(i)).or_default() += 1;
    }
    items.into_iter().filter(|i| count[&key(i)] > 1).collect()
}

/// Mengerjakan semua barang dengan beberapa pekerja, hasilnya tetap urut. `None` kalau dibatalkan.
fn parallel<T: Sync, R: Send>(items: &[T], progress: &Progress, work: impl Fn(&T) -> R + Sync) -> Option<Vec<R>> {
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::with_capacity(items.len()));
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8).min(items.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut mine = Vec::new();
                while !progress.cancelled() {
                    let i = next.fetch_add(1, Relaxed);
                    let Some(item) = items.get(i) else { break };
                    mine.push((i, work(item)));
                }
                results.lock().unwrap().append(&mut mine);
            });
        }
    });
    if progress.cancelled() {
        return None;
    }
    let mut results = results.into_inner().unwrap();
    results.sort_unstable_by_key(|r| r.0);
    Some(results.into_iter().map(|r| r.1).collect())
}

/// Sidik jari dari awal, tengah, dan akhir berkas. Cukup untuk menggugurkan hampir semua yang beda.
fn sample(path: &Path, len: u64) -> io::Result<[u8; 32]> {
    let mut f = os::open_read(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0u8; SAMPLE];
    for at in [0, len / 2, len.saturating_sub(SAMPLE as u64)] {
        f.seek(SeekFrom::Start(at))?;
        let n = fill(&mut f, &mut buffer)?;
        hasher.update(&buffer[..n]);
    }
    Ok(*hasher.finalize().as_bytes())
}

fn hash(path: &Path, len: u64, progress: &Progress) -> io::Result<[u8; 32]> {
    let mut f = os::open_read(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; CHUNK];
    let mut total = 0;
    loop {
        if progress.cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = fill(&mut f, &mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        total += n as u64;
        progress.done.fetch_add(n as u64, Relaxed);
    }
    if total != len {
        return Err(io::Error::other("berubah saat dibaca"));
    }
    Ok(*hasher.finalize().as_bytes())
}

/// Membaca sampai buffer penuh atau berkasnya habis.
fn fill(f: &mut impl Read, buffer: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buffer.len() {
        match f.read(&mut buffer[n..]) {
            Ok(0) => break,
            Ok(m) => n += m,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

fn same_content(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (os::open_read(a)?, os::open_read(b)?);
    let (mut x, mut y) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    loop {
        let (n, m) = (fill(&mut a, &mut x)?, fill(&mut b, &mut y)?);
        if x[..n] != y[..m] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

/// Memindahkan satu salinan, hanya kalau salinan yang disimpan masih ada dan isinya sama persis.
pub fn move_copy(guard: &Guard, bin: &dyn Bin, target: &Target, keep: &Target) -> Result<Moved, Failure> {
    let refuse = |r| Err(Failure::Refused(r));
    guard.check_now(target).map_err(Failure::Refused)?;
    let kept = match os::meta(&keep.path) {
        Ok(m) if !m.is_link && !m.is_dir && !m.cloud && m.inode == keep.inode && m.mtime == keep.mtime => m,
        _ => return refuse(Refusal::NoCopy),
    };
    let own = os::meta(&target.path).map_err(|_| Failure::Refused(Refusal::Gone))?;
    // Nama lain untuk berkas yang sama bukan salinan.
    if (own.dev, own.inode) == (kept.dev, kept.inode) || target.path == keep.path || own.len != kept.len {
        return refuse(Refusal::NoCopy);
    }
    if !same_content(&target.path, &keep.path).unwrap_or(false) {
        return refuse(Refusal::NoCopy);
    }
    // Membandingkan bisa lama, jadi keduanya diperiksa sekali lagi sebelum dipindahkan.
    guard.check_now(target).map_err(Failure::Refused)?;
    if os::meta(&keep.path).ok() != Some(kept) {
        return refuse(Refusal::NoCopy);
    }
    let trashed = bin.put(&target.path).map_err(|e| Failure::System(e.to_string()))?;
    Ok(Moved { target: target.clone(), trashed })
}
