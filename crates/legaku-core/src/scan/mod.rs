//! Pemindai paralel.
//!
//! Tiap pekerja mengambil satu folder, membaca isinya, lalu menaruh subfoldernya ke antrean.
//! Hasil ditulis ke memori milik pekerja sendiri, jadi tidak ada kunci yang diperebutkan;
//! semuanya baru digabung di akhir oleh [`Tree::assemble`].

mod generic;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use crate::os;
use crate::tree::{BIG_FILE, INDEX_BITS, NO_PARENT, PART_BITS, RawNode, RawPart, RawSums, Tree, flag, marker};
use crossbeam_deque::{Injector, Steal, Stealer, Worker};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Options {
    /// Folder yang dibaca.
    pub root: PathBuf,
    /// Alamat yang ditampilkan untuk folder itu. Di Mac, `/System/Volumes/Data` dikenal sebagai `/`.
    pub shown_root: PathBuf,
    pub threads: usize,
    /// Memakai pembaca bawaan Rust, bukan cara cepat milik sistemnya. Hanya untuk membandingkan kecepatan.
    pub plain: bool,
    /// Ukuran penampung isi folder, dalam KB.
    pub buffer: usize,
}

impl Options {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self { shown_root: root.clone(), root, threads: default_threads(), plain: false, buffer: 128 }
    }
}

/// Pekerja lebih banyak menunggu sistem daripada menghitung, jadi jumlahnya lebih banyak dari inti
/// prosesor. Di Mac dengan 3 inti, 16 pekerja sekitar seperempat lebih cepat dari 6. Di Windows
/// lebih dari 4 tidak menambah apa pun.
pub fn default_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    if cfg!(target_os = "macos") { 16 } else { (cores * 2).clamp(6, 16) }
}

/// Angka berjalan yang boleh dibaca kapan saja oleh tampilan.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    pub denied: AtomicU64,
    cancel: AtomicBool,
    current: Mutex<PathBuf>,
}

impl Progress {
    pub fn cancel(&self) {
        self.cancel.store(true, Relaxed);
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Relaxed)
    }
    /// Salah satu folder yang baru saja dibaca.
    pub fn current(&self) -> PathBuf {
        self.current.lock().map(|p| p.clone()).unwrap_or_default()
    }
}

/// Satu isi folder seperti dilaporkan sistem berkas.
pub(crate) struct Entry<'a> {
    pub name: &'a [u8],
    pub kind: Kind,
    pub size: u64,
    /// Bagian yang dipakai bersama salinan APFS.
    pub shared: u64,
    /// Berapa nama yang menunjuk ke berkas ini. Nol berarti sistemnya tidak memberi tahu.
    pub links: u32,
    pub inode: u64,
    pub mtime: i64,
    pub flags: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    File,
    Dir,
    Other,
}

struct Job {
    path: PathBuf,
    /// Folder induknya yang masih terbuka, supaya sistem tidak perlu menelusuri alamatnya dari awal.
    parent: Option<Handle>,
    /// Nomor gabungan folder ini.
    node: u32,
    depth: u16,
}

/// Berkas dengan banyak nama (hard link) hanya boleh dihitung sekali.
struct Links {
    /// Nomor berkas ke simpul tempat ia pertama kali ditemukan.
    shards: Vec<Mutex<HashMap<u64, First, BuildHasherDefault<Spread>>>>,
}

struct First {
    node: u32,
    /// Nama keduanya sudah pernah ditemukan.
    again: bool,
}

/// Nomor berkas sudah unik, jadi cukup disebar dengan satu perkalian.
#[derive(Default)]
struct Spread(u64);

impl Hasher for Spread {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!("kuncinya selalu u64")
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = spread(n);
    }
}

fn spread(n: u64) -> u64 {
    let n = n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    n ^ (n >> 32)
}

enum Seen {
    First,
    /// Nama kedua. Simpul pertamanya perlu dicatat berbagi ruang.
    Second(u32),
    Later,
}

impl Links {
    fn new() -> Self {
        Self { shards: (0..64).map(|_| Mutex::default()).collect() }
    }
    fn see(&self, inode: u64, node: u32) -> Seen {
        use std::collections::hash_map::Entry::{Occupied, Vacant};
        // Bit tengah, supaya tidak sama dengan bit yang dipakai HashMap di dalamnya.
        let shard = (spread(inode) >> 40) as usize % self.shards.len();
        match self.shards[shard].lock().unwrap().entry(inode) {
            Vacant(v) => {
                v.insert(First { node, again: false });
                Seen::First
            }
            Occupied(mut o) if !o.get().again => {
                o.get_mut().again = true;
                Seen::Second(o.get().node)
            }
            Occupied(_) => Seen::Later,
        }
    }
}

/// Folder yang sedang terbuka. Tertutup sendiri setelah semua isinya selesai dibaca.
#[cfg(target_os = "macos")]
type Handle = Arc<std::os::fd::OwnedFd>;
#[cfg(windows)]
type Handle = Arc<std::os::windows::io::OwnedHandle>;
#[cfg(not(any(target_os = "macos", windows)))]
type Handle = std::convert::Infallible;

struct Shared<'a> {
    progress: &'a Progress,
    queue: Injector<Job>,
    stealers: Vec<Stealer<Job>>,
    /// Folder yang sudah masuk antrean tetapi belum selesai dibaca.
    pending: AtomicUsize,
    links: Links,
    device: u64,
    plain: bool,
    buffer: usize,
}

pub fn scan(options: &Options, progress: &Arc<Progress>) -> io::Result<Tree> {
    let meta = os::meta(&options.root)?;
    if !meta.is_dir {
        return Err(io::Error::new(io::ErrorKind::NotADirectory, "yang dipindai harus folder"));
    }
    #[cfg(target_os = "macos")]
    macos::prepare();

    let threads = options.threads.clamp(1, 1 << PART_BITS);
    let workers: Vec<Worker<Job>> = (0..threads).map(|_| Worker::new_lifo()).collect();
    let shared = Shared {
        progress,
        queue: Injector::new(),
        stealers: workers.iter().map(Worker::stealer).collect(),
        pending: AtomicUsize::new(1),
        links: Links::new(),
        device: meta.dev,
        plain: options.plain,
        buffer: options.buffer.max(8) * 1024 / size_of::<u64>(),
    };

    let mut root_part = RawPart::default();
    root_part.nodes.push(RawNode {
        parent: NO_PARENT,
        name_at: 0,
        name_len: 0,
        depth: 0,
        flags: flag::DIR,
        size: 0,
        shared: 0,
        files: 0,
        mtime: 0,
        inode: meta.inode,
    });
    shared.queue.push(Job { path: options.root.clone(), parent: None, node: 0, depth: 0 });

    let mut first = Some(root_part);
    let parts = std::thread::scope(|scope| {
        let handles: Vec<_> = workers
            .into_iter()
            .enumerate()
            .map(|(index, queue)| {
                let part = first.take().unwrap_or_default();
                let shared = &shared;
                scope.spawn(move || Crew { index, queue, part, shared, tick: 0 }.run())
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("pekerja pemindai berhenti mendadak")).collect()
    });

    if progress.cancelled() {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "dibatalkan"));
    }
    Ok(Tree::assemble(parts, options.root.clone(), options.shown_root.clone()))
}

struct Crew<'a> {
    index: usize,
    queue: Worker<Job>,
    part: RawPart,
    shared: &'a Shared<'a>,
    tick: u32,
}

impl Crew<'_> {
    fn run(mut self) -> RawPart {
        let mut buffer = vec![0u64; self.shared.buffer];
        let mut idle = 0u32;
        loop {
            if self.shared.progress.cancelled() {
                break;
            }
            let Some(job) = self.next() else {
                if self.shared.pending.load(SeqCst) == 0 {
                    break;
                }
                idle += 1;
                if idle < 64 {
                    std::thread::yield_now();
                } else {
                    std::thread::sleep(Duration::from_micros(200));
                }
                continue;
            };
            idle = 0;
            self.read(job, &mut buffer);
            self.shared.pending.fetch_sub(1, SeqCst);
        }
        self.part
    }

    fn next(&self) -> Option<Job> {
        self.queue.pop().or_else(|| {
            loop {
                let found = self
                    .shared
                    .queue
                    .steal_batch_and_pop(&self.queue)
                    .or_else(|| self.shared.stealers.iter().map(|s| s.steal_batch_and_pop(&self.queue)).collect());
                match found {
                    Steal::Success(job) => return Some(job),
                    Steal::Empty => return None,
                    Steal::Retry => {}
                }
            }
        })
    }

    fn read(&mut self, job: Job, buffer: &mut [u64]) {
        let progress = self.shared.progress;
        self.tick = self.tick.wrapping_add(1);
        if self.tick % 64 == 1
            && let Ok(mut current) = progress.current.try_lock()
        {
            current.clone_from(&job.path);
        }

        // Berkas kecil dijumlahkan dulu di sini, lalu ditulis sekaligus ke simpul foldernya.
        let mut here = Sums::default();
        let result = self.read_dir(&job, buffer, &mut here);

        let extra = match result {
            Ok(()) => 0,
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                progress.denied.fetch_add(1, Relaxed);
                flag::DENIED
            }
            // Folder yang hilang di tengah pemindaian bukan masalah.
            Err(_) => 0,
        };

        progress.dirs.fetch_add(1, Relaxed);
        progress.files.fetch_add(here.all_files, Relaxed);
        progress.bytes.fetch_add(here.all_bytes, Relaxed);

        // Simpul folder ini mungkin milik pekerja lain, jadi jumlahnya dititipkan dan baru
        // dilebur saat penggabungan.
        self.part.sums.push(RawSums {
            dir: job.node,
            flags: extra | here.flags,
            markers: here.markers,
            size: here.size,
            shared: here.shared,
            files: here.files,
            mtime: here.mtime,
        });
    }

    #[cfg(any(target_os = "macos", windows))]
    fn read_dir(&mut self, job: &Job, buffer: &mut [u64], here: &mut Sums) -> io::Result<()> {
        #[cfg(target_os = "macos")]
        use macos as system;
        #[cfg(windows)]
        use windows as system;
        let device = self.shared.device;
        if self.shared.plain {
            return generic::read_dir(&job.path, device, &mut |entry| self.take(job, None, entry, here));
        }
        let handle = Arc::new(system::open(&job.path, job.parent.as_deref())?);
        system::read_dir(&handle, &job.path, device, buffer, &mut |entry| self.take(job, Some(&handle), entry, here))
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    fn read_dir(&mut self, job: &Job, _: &mut [u64], here: &mut Sums) -> io::Result<()> {
        let _ = (&job.parent, self.shared.plain);
        generic::read_dir(&job.path, self.shared.device, &mut |entry| self.take(job, None, entry, here))
    }

    fn take(&mut self, job: &Job, handle: Option<&Handle>, entry: Entry, here: &mut Sums) {
        let (mut size, mut shared) = (entry.size, entry.shared);
        if entry.kind == Kind::Dir {
            let id = self.push(job, &entry, size, shared, 0);
            // Folder iCloud yang belum diunduh tidak boleh dibuka: membukanya bisa memicu unduhan.
            if entry.flags & (flag::CLOUD | flag::MOUNT) == 0 && job.depth < u16::MAX - 2 {
                self.shared.pending.fetch_add(1, SeqCst);
                // SAFETY: namanya baru saja ditulis oleh pembaca folder.
                let name = unsafe { os::name_from_bytes(entry.name) };
                self.queue.push(Job { path: job.path.join(name), parent: handle.cloned(), node: id, depth: job.depth + 1 });
            }
            return;
        }

        here.markers |= marker::of(entry.name);
        here.all_files += 1;
        let mut big = entry.kind == Kind::File && size >= BIG_FILE;
        let node = big.then(|| self.push(job, &entry, size, shared, 1));
        if entry.links != 1 && size > 0 {
            match self.shared.links.see(entry.inode, node.unwrap_or(job.node)) {
                // Namanya pasti lebih dari satu: kalau yang ini dihapus, ruangnya belum tentu lega.
                Seen::First if entry.links > 1 => shared = size,
                Seen::First => {}
                Seen::Second(first) => {
                    if entry.links == 0 {
                        self.part.sums.push(RawSums::sharing(first, size));
                    }
                    (size, shared) = (0, 0);
                }
                Seen::Later => (size, shared) = (0, 0),
            }
            if big && size == 0 {
                // Nama lain dari berkas yang sudah ada tidak perlu kotak sendiri.
                self.part.nodes.pop();
                self.part.names.truncate(self.part.names.len() - entry.name.len());
                big = false;
            } else if big {
                self.part.nodes.last_mut().expect("baru saja ditambahkan").shared = shared;
            }
        }
        here.all_bytes += size;
        if !big {
            here.size += size;
            here.shared += shared;
            here.files += 1;
            if entry.flags & flag::CLOUD != 0 {
                here.flags |= flag::HOLDS_CLOUD;
            }
            if entry.flags & flag::LOCKED != 0 {
                here.flags |= flag::HOLDS_LOCKED;
            }
            here.mtime = here.mtime.max(entry.mtime);
        }
    }

    fn push(&mut self, job: &Job, entry: &Entry, size: u64, shared: u64, files: u32) -> u32 {
        let index = self.part.nodes.len() as u32;
        assert!(index < 1 << INDEX_BITS, "terlalu banyak folder untuk satu pemindaian");
        let name_at = self.part.names.len() as u32;
        self.part.names.extend_from_slice(entry.name);
        self.part.nodes.push(RawNode {
            parent: job.node,
            name_at,
            name_len: entry.name.len() as u16,
            depth: job.depth + 1,
            flags: entry.flags | if entry.kind == Kind::Dir { flag::DIR } else { 0 },
            size,
            shared,
            files,
            // Waktu folder berubah tiap kali isinya ditambah; yang berguna adalah waktu isinya.
            mtime: if entry.kind == Kind::Dir { 0 } else { entry.mtime },
            inode: entry.inode,
        });
        ((self.index as u32) << INDEX_BITS) | index
    }
}

#[derive(Default)]
struct Sums {
    size: u64,
    shared: u64,
    files: u32,
    mtime: i64,
    markers: u8,
    flags: u16,
    all_files: u64,
    all_bytes: u64,
}
