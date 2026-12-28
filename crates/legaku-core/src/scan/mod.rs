//! Pemindai paralel.
//!
//! Tiap pekerja mengambil satu folder, membaca isinya, lalu menaruh subfoldernya ke antrean.
//! Hasil ditulis ke memori milik pekerja sendiri, jadi tidak ada kunci yang diperebutkan;
//! semuanya baru digabung di akhir oleh [`Tree::assemble`].

mod generic;
#[cfg(target_os = "macos")]
mod macos;

use crate::tree::{BIG_FILE, INDEX_BITS, NO_PARENT, PART_BITS, RawNode, RawPart, RawSums, Tree, flag, marker};
use crossbeam_deque::{Injector, Steal, Stealer, Worker};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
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
}

impl Options {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self { shown_root: root.clone(), root, threads: default_threads() }
    }
}

/// Pekerja lebih banyak menunggu disk daripada menghitung, jadi jumlahnya dibuat lebih banyak dari
/// inti prosesor. Di Mac dengan 3 inti, 6 sampai 8 pekerja dua kali lebih cepat dari 3.
pub fn default_threads() -> usize {
    (std::thread::available_parallelism().map_or(4, |n| n.get()) * 2).clamp(6, 16)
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
    /// Nomor gabungan folder ini.
    node: u32,
    depth: u16,
}

/// Berkas dengan banyak nama (hard link) hanya boleh dihitung sekali.
struct Links {
    shards: Vec<Mutex<HashSet<u64>>>,
}

impl Links {
    fn new() -> Self {
        Self { shards: (0..64).map(|_| Mutex::default()).collect() }
    }
    fn first_time(&self, inode: u64) -> bool {
        let shard = (inode.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as usize;
        self.shards[shard].lock().unwrap().insert(inode)
    }
}

struct Shared<'a> {
    progress: &'a Progress,
    queue: Injector<Job>,
    stealers: Vec<Stealer<Job>>,
    /// Folder yang sudah masuk antrean tetapi belum selesai dibaca.
    pending: AtomicUsize,
    links: Links,
    device: u64,
}

pub fn scan(options: &Options, progress: &Arc<Progress>) -> io::Result<Tree> {
    let meta = std::fs::symlink_metadata(&options.root)?;
    if !meta.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotADirectory, "yang dipindai harus folder"));
    }
    #[cfg(target_os = "macos")]
    macos::never_download_from_icloud();

    let threads = options.threads.clamp(1, 1 << PART_BITS);
    let workers: Vec<Worker<Job>> = (0..threads).map(|_| Worker::new_lifo()).collect();
    let shared = Shared {
        progress,
        queue: Injector::new(),
        stealers: workers.iter().map(Worker::stealer).collect(),
        pending: AtomicUsize::new(1),
        links: Links::new(),
        device: meta.dev(),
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
        inode: meta.ino(),
    });
    shared.queue.push(Job { path: options.root.clone(), node: 0, depth: 0 });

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
        let mut buffer = vec![0u8; 128 * 1024];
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

    fn read(&mut self, job: Job, buffer: &mut [u8]) {
        let progress = self.shared.progress;
        self.tick = self.tick.wrapping_add(1);
        if self.tick % 64 == 1
            && let Ok(mut current) = progress.current.try_lock()
        {
            current.clone_from(&job.path);
        }

        // Berkas kecil dijumlahkan dulu di sini, lalu ditulis sekaligus ke simpul foldernya.
        let mut here = Sums::default();
        let result = read_dir(&job.path, self.shared.device, buffer, &mut |entry| self.take(&job, entry, &mut here));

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

    fn take(&mut self, job: &Job, entry: Entry, here: &mut Sums) {
        let (mut size, mut shared) = (entry.size, entry.shared);
        if entry.kind == Kind::Dir {
            let id = self.push(job, &entry, size, shared, 0);
            // Folder iCloud yang belum diunduh tidak boleh dibuka: membukanya bisa memicu unduhan.
            if entry.flags & (flag::CLOUD | flag::MOUNT) == 0 && job.depth < u16::MAX - 2 {
                self.shared.pending.fetch_add(1, SeqCst);
                self.queue.push(Job { path: job.path.join(OsStr::from_bytes(entry.name)), node: id, depth: job.depth + 1 });
            }
            return;
        }

        here.markers |= marker::of(entry.name);
        here.all_files += 1;
        if entry.links > 1 {
            if self.shared.links.first_time(entry.inode) {
                shared = size;
            } else {
                (size, shared) = (0, 0);
            }
        }
        here.all_bytes += size;
        if entry.kind == Kind::File && size >= BIG_FILE {
            self.push(job, &entry, size, shared, 1);
        } else {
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

fn read_dir(path: &Path, device: u64, buffer: &mut [u8], each: &mut dyn FnMut(Entry)) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        macos::read_dir(path, device, buffer, each)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = buffer;
        generic::read_dir(path, device, each)
    }
}
