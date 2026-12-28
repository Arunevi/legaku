//! Tes mesin di folder sementara buatan sendiri. Tidak ada satu pun yang menyentuh berkas
//! di luar folder sementara itu.

use legaku_core::guard::{Guard, Refusal, Target};
use legaku_core::history::{History, State};
use legaku_core::rules::{Category, Context, Level, Suggestion, suggest};
use legaku_core::sample::{self, file};
use legaku_core::scan::{Options, Progress, scan};
use legaku_core::system::{Apps, RunningApp};
use legaku_core::trash::{Bin, Failure, FolderBin, Moved, move_one, rename_new};
use legaku_core::tree::{ROOT, Tree, flag};
use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

const MB: u64 = 1_000_000;

struct Home {
    _temp: TempDir,
    home: PathBuf,
    outside: PathBuf,
    bin: FolderBin,
}

impl Home {
    fn new() -> Self {
        let temp = TempDir::new().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let home = base.join("rumah");
        let outside = base.join("luar");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&outside).unwrap();
        Self { bin: FolderBin(base.join("sampah")), home, outside, _temp: temp }
    }
    fn file(&self, path: &str, size: u64, age: u64) -> PathBuf {
        let p = self.home.join(path);
        file(&p, size, age).unwrap();
        p
    }
    fn scan(&self) -> Tree {
        scan(&Options::new(&self.home), &Arc::default()).unwrap()
    }
    fn guard(&self) -> Guard {
        Guard::new(&self.home).unwrap()
    }
    fn suggest(&self, tree: &Tree, apps: &Apps) -> Vec<Suggestion> {
        suggest(&Context { tree, guard: &self.guard(), apps, now: now(), installed_name: &|_| None })
    }
    fn target(&self, path: &str) -> Target {
        let tree = self.scan();
        Target::from_tree(&tree, tree.find(&self.home.join(path)).unwrap())
    }
    fn go(&self, target: &Target) -> Result<Moved, Failure> {
        move_one(&self.guard(), &self.bin, &Apps::default(), target, None)
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

fn refused(r: Result<Moved, Failure>) -> Refusal {
    match r {
        Err(Failure::Refused(r)) => r,
        other => panic!("seharusnya ditolak, ternyata {other:?}"),
    }
}

// ---------- Pemindai ----------

/// Penjumlahan sederhana satu jalur, sebagai pembanding untuk pemindai paralel.
fn slow_sum(dir: &Path) -> (u64, u64) {
    fs::read_dir(dir).unwrap().flatten().fold((0, 0), |(size, files), e| {
        let m = e.metadata().unwrap();
        if m.is_dir() {
            let (s, f) = slow_sum(&e.path());
            (size + s, files + f)
        } else {
            (size + m.blocks() * 512, files + 1)
        }
    })
}

#[test]
fn jumlah_sama_dengan_cara_lambat() {
    let h = Home::new();
    for a in 0..12 {
        for b in 0..12 {
            for c in 0..6 {
                h.file(&format!("a{a}/b{b}/c{c}"), 3000 * (c + 1), 1);
            }
        }
        h.file(&format!("a{a}/besar.bin"), 2 * 1024 * 1024 + a * 4096, 1);
    }
    let tree = h.scan();
    let (size, files) = slow_sum(&h.home);
    let dirs: u64 = (0..tree.len() as u32)
        .filter(|&i| i != ROOT && tree.node(i).is_dir())
        .map(|i| fs::metadata(tree.path(i)).unwrap().blocks() * 512)
        .sum();
    assert_eq!(tree.node(ROOT).files as u64, files);
    // Mac tidak menghitung ukuran catatan foldernya sendiri, Linux menghitungnya.
    let total = tree.node(ROOT).size;
    assert!(total == size || total == size + dirs, "{total} vs {size} + {dirs}");
    // Berkas besar disimpan sendiri, yang kecil hanya dijumlahkan.
    let a0 = tree.find(&h.home.join("a0")).unwrap();
    assert!(tree.children(a0).iter().any(|&c| tree.name(c) == "besar.bin"));
    let b0 = tree.find(&h.home.join("a0/b0")).unwrap();
    assert!(tree.children(b0).is_empty());
    assert_eq!(tree.small_files(b0).0, 6);
}

#[test]
fn jumlah_pekerja_tidak_mengubah_hasil() {
    let h = Home::new();
    sample::home(&h.home, 1).unwrap();
    let shape = |threads| {
        let tree = scan(&Options { threads, ..Options::new(&h.home) }, &Arc::default()).unwrap();
        let mut all: Vec<_> = (0..tree.len() as u32).map(|i| (tree.path(i), tree.node(i).size, tree.node(i).files)).collect();
        all.sort();
        all
    };
    let one = shape(1);
    for threads in [2, 7, 32] {
        assert_eq!(one, shape(threads));
    }
}

#[test]
fn hard_link_dihitung_sekali() {
    let h = Home::new();
    let first = h.file("satu.bin", 5 * MB, 1);
    let alone = h.scan().node(ROOT).size;
    fs::hard_link(&first, h.home.join("dua.bin")).unwrap();
    let tree = h.scan();
    assert_eq!(tree.node(ROOT).size, alone);
    // Menghapus salah satunya tidak membuat ruang lega, jadi tidak boleh dijanjikan.
    assert_eq!(tree.node(ROOT).reclaimable(), 0);
}

#[test]
fn symlink_tidak_diikuti() {
    let h = Home::new();
    file(&h.outside.join("rahasia.bin"), 50 * MB, 1).unwrap();
    symlink(&h.outside, h.home.join("pintu")).unwrap();
    symlink(&h.home, h.home.join("putar")).unwrap();
    assert!(h.scan().node(ROOT).size < MB);
}

#[test]
fn folder_terlarang_ditandai() {
    use std::os::unix::fs::PermissionsExt;
    // SAFETY: hanya membaca.
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("dilewati: root selalu boleh membaca");
        return;
    }
    let h = Home::new();
    h.file("tertutup/a.bin", 5 * MB, 1);
    let dir = h.home.join("tertutup");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).unwrap();
    let progress = Arc::new(Progress::default());
    let tree = scan(&Options::new(&h.home), &progress).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    let id = tree.find(&dir).unwrap();
    assert!(tree.node(id).has(flag::DENIED));
    assert_eq!(h.guard().check_tree(&tree, id), Err(Refusal::Unseen));
}

#[test]
fn bisa_dibatalkan() {
    let h = Home::new();
    h.file("a/b/c", 10, 1);
    let progress = Arc::new(Progress::default());
    progress.cancel();
    assert!(scan(&Options::new(&h.home), &progress).is_err());
}

#[test]
fn tandai_pindah_dan_kembali() {
    let h = Home::new();
    h.file("a/b/satu.bin", 5 * MB, 1);
    h.file("a/dua.bin", 3 * MB, 1);
    let mut tree = h.scan();
    let id = |t: &Tree, p: &str| t.find(&h.home.join(p)).unwrap();
    let (a, b, one) = (id(&tree, "a"), id(&tree, "a/b"), id(&tree, "a/b/satu.bin"));
    let before: Vec<_> = [ROOT, a, b].map(|i| tree.node(i).size).to_vec();
    tree.mark_removed(one);
    assert_eq!(tree.node(ROOT).size, before[0] - tree.node(one).size);
    tree.mark_removed(a);
    tree.unmark_removed(one);
    tree.unmark_removed(a);
    assert_eq!([ROOT, a, b].map(|i| tree.node(i).size).to_vec(), before);
}

// ---------- Penjaga ----------

#[test]
fn tempat_yang_selalu_ditolak() {
    let h = Home::new();
    let g = h.guard();
    let home = |p: &str| g.check_path(&h.home.join(p));
    for p in ["/", "/System", "/usr/bin", "/Applications/Safari.app", "/Library/Caches/x", "/Users"] {
        assert_eq!(g.check_path(Path::new(p)), Err(Refusal::OutsideHome), "{p}");
    }
    assert_eq!(g.check_path(&h.home), Err(Refusal::MainFolder));
    assert_eq!(g.check_path(Path::new("relatif/x")), Err(Refusal::BadPath));
    assert_eq!(home("Documents/../.ssh/id"), Err(Refusal::BadPath));
    assert_eq!(home("Documents/../../luar"), Err(Refusal::BadPath));
    assert_eq!(home("Documents//x"), Err(Refusal::BadPath));
    assert_eq!(home("Documents/x/"), Err(Refusal::BadPath));
    for p in ["Desktop", "Documents", "Downloads", "Library", "library", "Pictures", "Movies", "Music"] {
        assert_eq!(home(p), Err(Refusal::MainFolder), "{p}");
    }
    for p in [
        "Library/Caches",
        "Library/Preferences/x.plist",
        "Library/Mail/V10",
        "Library/Messages/chat.db",
        "Library/Application Support/Notes",
        "Library/Application Support/Cache",
        "Library/Application Support/Notes/data/Cache/x/y",
        "Library/Containers/com.x/Data",
        "Library/Containers/com.x/Data/Library/Caches",
        "Library/Developer/CoreSimulator/Devices/A1",
        "Library/Developer/Xcode/DerivedData",
        "LIBRARY/Preferences",
        ".zshrc",
        ".config/x",
        ".npm",
        ".cache",
        ".cargo",
        ".ollama/models",
    ] {
        assert_eq!(home(p), Err(Refusal::AppData), "{p}");
    }
    for p in [".Trash", ".Trash/x"] {
        assert_eq!(home(p), Err(Refusal::InTrash), "{p}");
    }
    for p in [".ssh", ".ssh/id_ed25519", ".gnupg/x", "Library/Keychains/login.keychain-db", "Projects/a/.aws/credentials", ".SSH/id"] {
        assert_eq!(home(p), Err(Refusal::Secret), "{p}");
    }
    for p in [
        "Pictures/Photos Library.photoslibrary",
        "Pictures/Photos Library.photoslibrary/originals/0",
        "Movies/A.fcpbundle",
        "Pictures/X.PhotosLibrary",
    ] {
        assert_eq!(home(p), Err(Refusal::Library), "{p}");
    }
    for p in ["Projects/a/.git", "Projects/a/.git/objects", "Downloads/X.app/Contents", "Documents/vm.utm/Data"] {
        assert_eq!(home(p), Err(Refusal::InsidePackage), "{p}");
    }
    for p in ["Library/Mobile Documents/com~apple~CloudDocs/x", "Library/CloudStorage/GoogleDrive/x"] {
        assert_eq!(home(p), Err(Refusal::Cloud), "{p}");
    }
}

#[test]
fn tempat_yang_boleh() {
    let h = Home::new();
    let g = h.guard();
    for p in [
        "Library/Caches/com.spotify.client",
        "Library/Logs/x",
        "Library/Containers/com.x/Data/Library/Caches/y",
        "Library/Application Support/Slack/Cache",
        "Library/Developer/Xcode/DerivedData/a",
        ".npm/_cacache",
        ".cargo/registry/cache",
        ".cache/pip",
        "Downloads/x.dmg",
        "Projects",
        "Projects/a/node_modules",
        "Documents/Kerja/a.zip",
        "Downloads/X.app",
    ] {
        assert_eq!(g.check_path(&h.home.join(p)), Ok(()), "{p}");
    }
}

#[test]
fn folder_berisi_hal_terlindung_ditolak() {
    let h = Home::new();
    h.file("Pictures/Lama/Foto.photoslibrary/originals/a", 2 * MB, 1);
    h.file("Projects/server/.ssh/kunci", 10, 1);
    h.file("Projects/biasa/a.bin", 2 * MB, 1);
    let tree = h.scan();
    let check = |p: &str| h.guard().check_tree(&tree, tree.find(&h.home.join(p)).unwrap());
    assert_eq!(check("Pictures/Lama"), Err(Refusal::Library));
    assert_eq!(check("Projects/server"), Err(Refusal::Secret));
    assert_eq!(check("Projects"), Err(Refusal::Secret));
    assert_eq!(check("Projects/biasa"), Ok(()));
}

// ---------- Memindahkan ----------

#[test]
fn pindah_lalu_kembalikan() {
    let h = Home::new();
    h.file("Downloads/a/film.mov", 5 * MB, 1);
    fs::write(h.home.join("Downloads/a/catatan.txt"), "isi asli").unwrap();
    let target = h.target("Downloads/a");
    let moved = h.go(&target).unwrap();
    assert!(!target.path.exists());
    assert!(moved.trashed.join("film.mov").exists());

    let file = h.outside.join("riwayat.jsonl");
    let mut history = History::open(file.clone());
    history.add("Folder a", &moved, 100).unwrap();
    // Catatannya harus terbaca lagi setelah aplikasi ditutup.
    let mut history = {
        drop(history);
        History::open(file.clone())
    };
    assert_eq!(History::state(&history.records()[0]), State::InTrash);
    history.restore(0).unwrap();
    assert_eq!(fs::read_to_string(h.home.join("Downloads/a/catatan.txt")).unwrap(), "isi asli");
    assert_eq!(History::state(&History::open(file).records()[0]), State::Restored);
    assert!(history.restore(0).is_err());
}

#[test]
fn kembalikan_tidak_pernah_menimpa() {
    let h = Home::new();
    fs::create_dir_all(h.home.join("Downloads")).unwrap();
    fs::write(h.home.join("Downloads/x.txt"), "lama").unwrap();
    let meta = fs::metadata(h.home.join("Downloads/x.txt")).unwrap();
    let target = Target { path: h.home.join("Downloads/x.txt"), inode: meta.ino(), is_dir: false, size: 4, mtime: meta.mtime() };
    let moved = h.go(&target).unwrap();
    fs::write(h.home.join("Downloads/x.txt"), "baru").unwrap();
    let mut history = History::open(h.outside.join("r"));
    history.add("x", &moved, 1).unwrap();
    assert!(history.restore(0).unwrap_err().contains("bernama sama"));
    assert_eq!(fs::read_to_string(h.home.join("Downloads/x.txt")).unwrap(), "baru");
    assert_eq!(fs::read_to_string(&moved.trashed).unwrap(), "lama");
}

#[test]
fn tong_sampah_dikosongkan() {
    let h = Home::new();
    h.file("Downloads/a.bin", 2 * MB, 1);
    let moved = h.go(&h.target("Downloads/a.bin")).unwrap();
    let mut history = History::open(h.outside.join("r"));
    history.add("a", &moved, 1).unwrap();
    fs::remove_file(&moved.trashed).unwrap();
    // Nama yang sama tetapi berkas lain bukan milik kita.
    fs::write(&moved.trashed, "milik orang lain").unwrap();
    if fs::metadata(&moved.trashed).unwrap().ino() != moved.target.inode {
        assert_eq!(History::state(&history.records()[0]), State::Emptied);
        assert!(history.restore(0).is_err());
    }
}

#[test]
fn nama_sama_di_tong_sampah() {
    let h = Home::new();
    h.file("Downloads/a/x.bin", 2 * MB, 1);
    h.file("Downloads/b/x.bin", 3 * MB, 1);
    let one = h.go(&h.target("Downloads/a/x.bin")).unwrap();
    let two = h.go(&h.target("Downloads/b/x.bin")).unwrap();
    assert_ne!(one.trashed, two.trashed);
    assert!(one.trashed.exists() && two.trashed.exists());
}

#[test]
fn berubah_sejak_dipindai() {
    let h = Home::new();
    h.file("Downloads/a.bin", 2 * MB, 30);
    let target = h.target("Downloads/a.bin");
    // Isinya diganti di tempat yang sama.
    fs::write(&target.path, "tulisan baru").unwrap();
    assert_eq!(refused(h.go(&target)), Refusal::Changed);
    assert!(target.path.exists());

    // Folder diganti folder lain dengan nama sama.
    h.file("Downloads/dir/a.bin", 2 * MB, 30);
    let target = h.target("Downloads/dir");
    fs::rename(&target.path, h.home.join("Downloads/dir-lama")).unwrap();
    h.file("Downloads/dir/penting.txt", 10, 0);
    assert_eq!(refused(h.go(&target)), Refusal::Changed);
    assert!(h.home.join("Downloads/dir/penting.txt").exists());

    fs::remove_dir_all(h.home.join("Downloads/dir")).unwrap();
    assert_eq!(refused(h.go(&target)), Refusal::Gone);
}

#[test]
fn symlink_tidak_bisa_mengecoh() {
    let h = Home::new();
    let secret = h.outside.join("data/penting.bin");
    file(&secret, 2 * MB, 1).unwrap();

    // Barangnya sendiri diganti symlink.
    h.file("Downloads/a.bin", 2 * MB, 1);
    let target = h.target("Downloads/a.bin");
    fs::remove_file(&target.path).unwrap();
    symlink(&secret, &target.path).unwrap();
    assert_eq!(refused(h.go(&target)), Refusal::Link);

    // Folder di atasnya symlink ke luar rumah.
    symlink(h.outside.join("data"), h.home.join("Downloads/data")).unwrap();
    let meta = fs::metadata(&secret).unwrap();
    let target = Target { path: h.home.join("Downloads/data/penting.bin"), inode: meta.ino(), is_dir: false, size: 1, mtime: meta.mtime() };
    assert_eq!(refused(h.go(&target)), Refusal::Link);
    assert!(secret.exists());
}

#[test]
fn aplikasi_terbuka_menahan_cache() {
    let h = Home::new();
    h.file("Library/Caches/com.spotify.client/a", 20 * MB, 1);
    let target = h.target("Library/Caches/com.spotify.client");
    let apps = Apps(vec![RunningApp { bundle_id: "com.spotify.client".into(), name: "Spotify".into() }]);
    let r = move_one(&h.guard(), &h.bin, &apps, &target, Some("com.spotify.client"));
    assert_eq!(refused(r), Refusal::InUse("Spotify".into()));
    assert!(target.path.exists());
}

#[test]
fn mengenali_aplikasi_terbuka() {
    let app = |bundle_id: &str, name: &str| RunningApp { bundle_id: bundle_id.into(), name: name.into() };
    let apps = Apps(vec![
        app("com.jetbrains.intellij", "IntelliJ IDEA"),
        app("com.adobe.Photoshop", "Adobe Photoshop 2026"),
        app("com.apple.archiveutility", "Archive Utility"),
    ]);
    assert_eq!(apps.running("com.jetbrains.").as_deref(), Some("IntelliJ IDEA"));
    assert_eq!(apps.running("Adobe").as_deref(), Some("Adobe Photoshop 2026"));
    assert_eq!(apps.running("COM.ADOBE.photoshop").as_deref(), Some("Adobe Photoshop 2026"));
    assert_eq!(apps.running("Arc"), None);
    assert_eq!(apps.running("com.adobe"), None);
}

#[test]
fn rename_tidak_menimpa() {
    let h = Home::new();
    let (a, b) = (h.file("a", 10, 1), h.file("b", 20, 1));
    assert_eq!(rename_new(&a, &b).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
    assert!(a.exists());
}

#[test]
fn gagal_memindahkan_tidak_menghilangkan() {
    struct Broken;
    impl Bin for Broken {
        fn put(&self, _: &Path) -> std::io::Result<PathBuf> {
            Err(std::io::Error::other("penuh"))
        }
    }
    let h = Home::new();
    h.file("Downloads/a.bin", 2 * MB, 1);
    let target = h.target("Downloads/a.bin");
    assert!(matches!(move_one(&h.guard(), &Broken, &Apps::default(), &target, None), Err(Failure::System(_))));
    assert!(target.path.exists());
}

// ---------- Rekomendasi ----------

#[test]
fn rekomendasi_rumah_contoh() {
    let h = Home::new();
    // Dibuat seperlima ukuran asli supaya tes ringan; ambang ukuran ikut terlewati.
    sample::home(&h.home, 25).unwrap();
    let tree = h.scan();
    let found = h.suggest(&tree, &Apps::default());
    let get = |title: &str| {
        found
            .iter()
            .find(|s| s.title == title)
            .unwrap_or_else(|| panic!("tidak ada: {title}\n{:#?}", found.iter().map(|s| &s.title).collect::<Vec<_>>()))
    };

    assert_eq!(get("Cache Google Chrome").level, Level::Safe);
    assert_eq!(get("Cache Slack").level, Level::Safe);
    assert_eq!(get("Cache Visual Studio Code").level, Level::Safe);
    assert_eq!(get("Unduhan Homebrew").level, Level::Safe);
    assert_eq!(get("Hasil build Xcode").targets.len(), 2);
    assert_eq!(get("Cache npm").level, Level::Safe);
    assert_eq!(get("Pemasang Aplikasi.dmg").category, Category::Installer);
    assert_eq!(get("film-liburan.mov").category, Category::BigFile);
    assert_eq!(get("node_modules di toko").level, Level::Review);
    assert!(get("node_modules di toko").summary.contains("bulan lalu"));
    assert!(get("node_modules di baru").summary.contains("masih baru"));
    assert_eq!(get("target di mesin").level, Level::Review);
    assert_eq!(get("Perpustakaan Foto").level, Level::Guide);
    assert_eq!(get("Cadangan iPhone dan iPad").level, Level::Guide);

    // Yang tidak boleh muncul sama sekali.
    for bad in ["com.apple.Safari", "Notes", ".ssh", "klip-baru", "presentasi"] {
        assert!(!found.iter().any(|s| s.targets.iter().any(|t| t.path.to_string_lossy().contains(bad))), "{bad}");
    }
}

/// Aturan emas: apa pun yang diusulkan harus lolos penjaga, tidak tumpang tindih,
/// dan hanya golongan aman yang boleh tercentang sendiri.
#[test]
fn semua_usulan_aman_dan_tidak_dobel() {
    let h = Home::new();
    sample::home(&h.home, 25).unwrap();
    let tree = h.scan();
    let g = h.guard();
    let found = h.suggest(&tree, &Apps::default());
    let mut seen: Vec<&Path> = Vec::new();
    for s in &found {
        assert!(!s.why.is_empty() && !s.summary.is_empty(), "{}", s.title);
        match s.level {
            Level::Guide => assert!(s.targets.is_empty() && !s.steps.is_empty(), "{}", s.title),
            _ => assert!(!s.targets.is_empty() && !s.effect.is_empty(), "{}", s.title),
        }
        assert!(!s.preselected() || s.level == Level::Safe);
        for t in &s.targets {
            assert_eq!(g.check_now(t), Ok(()), "{}", t.path.display());
            for other in &seen {
                assert!(!t.path.starts_with(other) && !other.starts_with(&t.path), "{} dan {}", t.path.display(), other.display());
            }
            seen.push(&t.path);
        }
    }
}

#[test]
fn aplikasi_terbuka_tidak_tercentang() {
    let h = Home::new();
    h.file("Library/Caches/com.spotify.client/a", 20 * MB, 1);
    let tree = h.scan();
    let apps = Apps(vec![RunningApp { bundle_id: "com.spotify.client".into(), name: "Spotify".into() }]);
    let found = h.suggest(&tree, &apps);
    assert_eq!(found[0].running.as_deref(), Some("Spotify"));
    assert!(!found[0].preselected());
    assert!(h.suggest(&tree, &Apps::default())[0].preselected());
}

#[test]
fn folder_mirip_tetapi_bukan_hasil_build() {
    let h = Home::new();
    // Tanpa penanda di sebelahnya, "target" dan "build" hanyalah folder biasa milik pengguna.
    h.file("Documents/target/penjualan.bin", 80 * MB, 400);
    h.file("Documents/build/rumah.bin", 80 * MB, 400);
    h.file("Documents/venv/x.bin", 80 * MB, 400);
    h.file("Documents/node_modules/x.bin", 80 * MB, 400);
    let tree = h.scan();
    assert!(h.suggest(&tree, &Apps::default()).is_empty());
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use legaku_core::trash::SystemBin;

    /// Tong Sampah asli, tetapi hanya dengan berkas buatan tes ini sendiri.
    #[test]
    fn tong_sampah_asli() {
        let h = Home::new();
        let name = format!("legaku-tes-{}", std::process::id());
        h.file(&format!("Downloads/{name}/a.bin"), 2 * MB, 1);
        let target = h.target(&format!("Downloads/{name}"));
        let moved = move_one(&h.guard(), &SystemBin, &Apps::default(), &target, None).unwrap();
        assert!(!target.path.exists());
        assert!(moved.trashed.join("a.bin").exists());
        let mut history = History::open(h.outside.join("r"));
        history.add("tes", &moved, 1).unwrap();
        history.restore(0).unwrap();
        assert!(target.path.join("a.bin").exists());
        assert!(!moved.trashed.exists());
    }

    /// Salinan APFS memakai blok yang sama, jadi menghapus satu tidak membuat ruang lega.
    #[test]
    fn salinan_apfs_tidak_dijanjikan_lega() {
        let h = Home::new();
        let a = h.home.join("a.bin");
        fs::write(&a, vec![7u8; 8 * 1024 * 1024]).unwrap();
        let ok = std::process::Command::new("cp").arg("-c").arg(&a).arg(h.home.join("b.bin")).status().unwrap();
        assert!(ok.success());
        let tree = h.scan();
        let b = tree.node(tree.find(&h.home.join("b.bin")).unwrap());
        assert!(b.size >= 8 * 1024 * 1024);
        assert!(b.reclaimable() < MB, "dijanjikan lega {}", b.reclaimable());
    }

    #[test]
    fn berkas_terkunci_ditolak() {
        let h = Home::new();
        let p = h.file("Documents/kunci/a.bin", 2 * MB, 1);
        std::process::Command::new("chflags").arg("uchg").arg(&p).status().unwrap();
        let tree = h.scan();
        let id = tree.find(&h.home.join("Documents/kunci")).unwrap();
        let result = h.guard().check_tree(&tree, id);
        std::process::Command::new("chflags").arg("nouchg").arg(&p).status().unwrap();
        assert_eq!(result, Err(Refusal::Locked));
    }
}

#[test]
fn gambaran_besar_pas_dengan_isi_disk() {
    use legaku_core::{disk::Disk, overview};
    let h = Home::new();
    sample::home(&h.home, 5).unwrap();
    let tree = h.scan();
    let disk = Disk { total: 100_000 * MB, free: 40_000 * MB, purgeable: 0 };
    let parts = overview::parts(&tree, &h.home, &disk);
    assert_eq!(parts.iter().map(|p| p.1).sum::<u64>(), disk.used());
    let biggest = overview::biggest_folders(&tree, &h.home, 5);
    assert_eq!(biggest.len(), 5);
    assert!(Disk::read(&h.home).unwrap().total > 0);
}
