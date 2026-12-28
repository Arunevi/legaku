//! Folder rumah buatan untuk tes dan mode contoh. Berkasnya kosong, tetapi ruang disknya
//! benar-benar dipesan supaya angkanya sama seperti berkas sungguhan.

use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

const MB: u64 = 1_000_000;

/// Membuat berkas dengan ukuran dan umur tertentu.
pub fn file(path: &Path, size: u64, days_old: u64) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let f = File::create_new(path)?;
    reserve(&f, size)?;
    f.set_modified(SystemTime::now() - Duration::from_secs(days_old * 86_400))
}

fn reserve(f: &File, size: u64) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    if size == 0 {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    // SAFETY: fd milik `f` yang masih hidup.
    unsafe {
        match libc::posix_fallocate(f.as_raw_fd(), 0, size as i64) {
            0 => Ok(()),
            e => Err(io::Error::from_raw_os_error(e)),
        }
    }
    #[cfg(target_os = "macos")]
    // SAFETY: fd milik `f` yang masih hidup dan struktur diisi lengkap.
    unsafe {
        let mut store = libc::fstore_t {
            fst_flags: libc::F_ALLOCATEALL,
            fst_posmode: libc::F_PEOFPOSMODE,
            fst_offset: 0,
            fst_length: size as i64,
            fst_bytesalloc: 0,
        };
        if libc::fcntl(f.as_raw_fd(), libc::F_PREALLOCATE, &mut store) == -1 {
            return Err(io::Error::last_os_error());
        }
        f.set_len(size)
    }
}

/// (alamat, ukuran dalam MB, umur dalam hari). Ukuran 0 berarti berkas penanda kecil.
const HOME: &[(&str, u64, u64)] = &[
    ("Library/Caches/Google/Chrome/Default/Cache/data_1", 1480, 0),
    ("Library/Caches/com.spotify.client/Data/a.file", 920, 3),
    ("Library/Caches/Firefox/Profiles/x/cache2/big", 410, 20),
    ("Library/Caches/Homebrew/downloads/qt.tar.gz", 640, 40),
    ("Library/Caches/pip/http/a", 210, 60),
    ("Library/Caches/com.apple.Safari/Cache.db", 120, 1),
    ("Library/Application Support/Code/CachedData/a/b.code", 280, 6),
    ("Library/Application Support/Slack/Cache/data", 350, 1),
    ("Library/Application Support/Notes/data.sqlite", 460, 0),
    ("Library/Application Support/MobileSync/Backup/0001/a", 3100, 420),
    ("Library/Developer/Xcode/DerivedData/Sapa-abc/Build/x", 2100, 90),
    ("Library/Developer/Xcode/DerivedData/Toko-def/Build/y", 900, 200),
    ("Library/Developer/Xcode/iOS DeviceSupport/17.2 (21C62)/Symbols/a", 1700, 300),
    ("Library/Developer/CoreSimulator/Devices/A1/data/x", 1900, 100),
    ("Library/Logs/Aplikasi/lama.log", 95, 30),
    (".npm/_cacache/content-v2/a", 780, 12),
    (".cargo/registry/cache/x.crate", 330, 9),
    (".ssh/id_ed25519", 0, 500),
    (".ollama/models/blobs/sha256-1", 2400, 70),
    ("Downloads/Pemasang Aplikasi.dmg", 540, 80),
    ("Downloads/Editor-3.2.pkg", 260, 160),
    ("Downloads/film-liburan.mov", 1250, 210),
    ("Downloads/laporan.pdf", 4, 2),
    ("Documents/Kerja/presentasi.key", 85, 14),
    ("Documents/Kerja/cadangan-server.zip", 1600, 380),
    ("Documents/Keluarga/scan.pdf", 32, 700),
    ("Movies/Rekaman/wawancara.mov", 2300, 260),
    ("Movies/Rekaman/klip-baru.mov", 700, 4),
    ("Pictures/Photos Library.photoslibrary/originals/0/a.heic", 3600, 1),
    ("Projects/toko/package.json", 0, 190),
    ("Projects/toko/node_modules/lib/a.js", 640, 190),
    ("Projects/mesin/Cargo.toml", 0, 75),
    ("Projects/mesin/target/debug/mesin", 1350, 75),
    ("Projects/mesin/src/main.rs", 0, 75),
    ("Projects/baru/package.json", 0, 1),
    ("Projects/baru/node_modules/lib/b.js", 310, 1),
    ("Music/Lagu/album.flac", 380, 900),
    (".Trash/lama.zip", 870, 15),
];

/// Membuat folder rumah contoh. `percent` mengecilkan semua ukuran.
pub fn home(root: &Path, percent: u64) -> io::Result<()> {
    for &(path, size, age) in HOME {
        let bytes = if size == 0 { 200 } else { size * MB * percent / 100 };
        file(&root.join(path), bytes, age)?;
    }
    Ok(())
}
