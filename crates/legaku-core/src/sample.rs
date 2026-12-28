//! Folder rumah buatan untuk tes dan mode contoh. Berkasnya kosong, tetapi ruang disknya
//! benar-benar dipesan supaya angkanya sama seperti berkas sungguhan.

use std::fs::{self, File};
use std::io::{self, Write};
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

/// NTFS langsung memesan ruangnya saat berkas dipanjangkan.
#[cfg(windows)]
fn reserve(f: &File, size: u64) -> io::Result<()> {
    f.set_len(size)
}

#[cfg(unix)]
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
const PERSONAL: &[(&str, u64, u64)] = &[
    ("Downloads/film-liburan.mov", 1250, 210),
    ("Downloads/laporan.pdf", 4, 2),
    ("Documents/Kerja/presentasi.key", 85, 14),
    ("Documents/Kerja/cadangan-server.zip", 1600, 380),
    ("Documents/Keluarga/scan.pdf", 32, 700),
    ("Projects/toko/package.json", 0, 190),
    ("Projects/toko/node_modules/lib/a.js", 640, 190),
    ("Projects/mesin/Cargo.toml", 0, 75),
    ("Projects/mesin/target/debug/mesin", 1350, 75),
    ("Projects/mesin/src/main.rs", 0, 75),
    ("Projects/baru/package.json", 0, 1),
    ("Projects/baru/node_modules/lib/b.js", 310, 1),
    ("Music/Lagu/album.flac", 380, 900),
];

#[cfg(not(windows))]
const SYSTEM: &[(&str, u64, u64)] = &[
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
    ("Movies/Rekaman/wawancara.mov", 2300, 260),
    ("Movies/Rekaman/klip-baru.mov", 700, 4),
    ("Pictures/Photos Library.photoslibrary/originals/0/a.heic", 3600, 1),
    (".Trash/lama.zip", 870, 15),
    ("Applications/Studio Video.app/Contents/MacOS/studio", 1900, 240),
    ("Applications/Catatan Cepat.app/Contents/MacOS/catatan", 210, 3),
    ("Applications/Peta Dunia.app/Contents/MacOS/peta", 640, 400),
    ("Library/Application Support/com.contoh.studiovideo/proyek.db", 720, 240),
    ("Library/Caches/com.contoh.studiovideo/pratinjau", 330, 240),
    ("Library/Preferences/com.contoh.studiovideo.plist", 0, 240),
    ("Library/Application Support/Peta Dunia/ubin.db", 480, 400),
    ("Library/Preferences/com.contoh.petadunia.plist", 0, 400),
];

#[cfg(windows)]
const SYSTEM: &[(&str, u64, u64)] = &[
    ("AppData/Local/Google/Chrome/User Data/Default/Cache/Cache_Data/data_1", 1480, 0),
    ("AppData/Local/Spotify/Storage/a.file", 920, 3),
    ("AppData/Local/Mozilla/Firefox/Profiles/x/cache2/big", 410, 20),
    ("AppData/Local/pip/Cache/http/a", 210, 60),
    ("AppData/Local/Temp/pemasang-lama/setup.tmp", 640, 40),
    ("AppData/Local/Temp/baru.tmp", 130, 0),
    ("AppData/Local/CrashDumps/aplikasi.exe.1234.dmp", 95, 30),
    ("AppData/Local/Docker/wsl/disk/docker_data.vhdx", 2900, 5),
    ("AppData/Roaming/Code/CachedData/a/b.code", 280, 6),
    ("AppData/Roaming/Slack/Cache/data", 350, 1),
    ("AppData/Roaming/Catatan/data.sqlite", 460, 0),
    ("AppData/Roaming/Apple Computer/MobileSync/Backup/0001/a", 3100, 420),
    ("AppData/Local/npm-cache/_cacache/content-v2/a", 780, 12),
    (".nuget/packages/paket/1.0/a.nupkg", 2100, 90),
    (".cargo/registry/cache/x.crate", 330, 9),
    (".ssh/id_ed25519", 0, 500),
    (".ollama/models/blobs/sha256-1", 2400, 70),
    ("Downloads/Pemasang Aplikasi.exe", 540, 80),
    ("Downloads/Editor-3.2.msi", 260, 160),
    ("Videos/Rekaman/wawancara.mov", 2300, 260),
    ("Videos/Rekaman/klip-baru.mov", 700, 4),
    ("Pictures/Liburan/a.heic", 3600, 1),
    ("$Recycle.Bin/lama.zip", 870, 15),
];

/// Isi yang sama persis di beberapa tempat: (isinya, alamat, ukuran dalam MB, umur).
const COPIES: &[(u8, &str, u64, u64)] = &[
    (1, "Documents/Keluarga/video-wisuda.mp4", 620, 300),
    (1, "Downloads/video-wisuda (1).mp4", 620, 120),
    (1, "Desktop/video-wisuda.mp4", 620, 90),
    (2, "Documents/Kerja/katalog-2026.pdf", 180, 60),
    (2, "Downloads/katalog-2026.pdf", 180, 61),
    (3, "Music/Lagu/konser.flac", 240, 500),
    (3, "Documents/Lama/konser copy.flac", 240, 480),
];

/// Membuat folder rumah contoh. `percent` mengecilkan semua ukuran.
pub fn home(root: &Path, percent: u64) -> io::Result<()> {
    for &(path, size, age) in PERSONAL.iter().chain(SYSTEM) {
        let bytes = if size == 0 { 200 } else { size * MB * percent / 100 };
        file(&root.join(path), bytes, age)?;
    }
    for &(content, path, size, age) in COPIES {
        let to = root.join(path);
        file(&to, size * MB * percent / 100, age)?;
        // Beda satu byte sudah cukup supaya kelompoknya tidak tercampur.
        let mut f = File::options().write(true).open(&to)?;
        f.write_all(&[content; 64])?;
        f.set_modified(SystemTime::now() - Duration::from_secs(age * 86_400))?;
    }
    for (name, id, age) in [
        ("Studio Video", "com.contoh.studiovideo", 240),
        ("Catatan Cepat", "com.contoh.catatan", 3),
        ("Peta Dunia", "com.contoh.petadunia", 400),
    ] {
        if !cfg!(windows) {
            let bundle = root.join("Applications").join(format!("{name}.app"));
            app_info(&bundle, id, "2.1")?;
            let info = File::options().write(true).open(bundle.join("Contents/Info.plist"))?;
            info.set_modified(SystemTime::now() - Duration::from_secs(age * 86_400))?;
        }
    }
    Ok(())
}

/// Keterangan aplikasi seperti yang ada di setiap paket `.app`.
pub fn app_info(bundle: &Path, id: &str, version: &str) -> io::Result<()> {
    fs::create_dir_all(bundle.join("Contents"))?;
    let text = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{id}</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
</dict></plist>
"#
    );
    fs::write(bundle.join("Contents/Info.plist"), text)
}

/// Jejak pemindaian buatan untuk dua bulan terakhir, supaya layar Bertambah ada isinya di mode contoh.
pub fn trail(home: &Path, dir: &Path, now: i64) -> io::Result<()> {
    use crate::growth::{Snapshot, Store};
    use crate::scan::{Options, scan};
    let tree = scan(&Options::new(home), &std::sync::Arc::default())?;
    let store = Store::new(dir.to_owned());
    // (hari lalu, bagian dari pertumbuhannya yang belum terjadi saat itu, dalam persen)
    for (days, missing) in [(56, 100), (42, 92), (28, 80), (21, 66), (14, 55), (7, 38), (3, 18), (1, 6)] {
        let mut s = Snapshot::take(&tree, now - days * 86_400, 0, false);
        for (path, share) in [("Movies/Rekaman", 60), ("Videos/Rekaman", 60), ("Projects/mesin", 85), ("Documents/Keluarga", 70)] {
            // Mengurangi foldernya dan semua folder di atasnya.
            let mut chain = vec![0usize];
            for part in path.split('/') {
                let at = *chain.last().unwrap();
                let Some(next) = (1..s.folders.len()).find(|&i| s.folders[i].0 as usize == at && s.folders[i].1 == part) else { break };
                chain.push(next);
            }
            if chain.len() == path.split('/').count() + 1 {
                let less = s.folders[*chain.last().unwrap()].2 * share / 100 * missing / 100;
                chain.iter().for_each(|&i| s.folders[i].2 -= less);
            }
        }
        s.used = s.folders[0].2 + 58_000_000_000;
        store.save(&s)?;
    }
    Ok(())
}
