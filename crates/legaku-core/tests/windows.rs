//! Tes khusus Windows: alamat, Recycle Bin sungguhan, dan pencopot. Semuanya memakai berkas dan
//! catatan registry buatan tes ini sendiri.
#![cfg(windows)]

mod umum;

use legaku_core::apps;
use legaku_core::guard::{Refusal, Target};
use legaku_core::history::{History, State};
use legaku_core::rules::{Category, Level};
use legaku_core::sample;
use legaku_core::scan::{Options, scan};
use legaku_core::system::{Apps, RunningApp};
use legaku_core::trash::{SystemBin, move_one};
use legaku_core::tree::ROOT;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use umum::*;
use windows_registry::CURRENT_USER;

/// Pengaturan Recycle Bin berlaku untuk satu akun, jadi tes yang memakainya bergantian.
static BIN: Mutex<()> = Mutex::new(());

#[test]
fn tempat_yang_selalu_ditolak() {
    let h = Home::new();
    let g = h.guard();
    let home = |p: &str| g.check_path(&h.at(p));
    for p in [r"C:\", r"C:\Windows", r"C:\Windows\System32", r"C:\Program Files\X", r"C:\Users", r"D:\x"] {
        assert_eq!(g.check_path(Path::new(p)), Err(Refusal::OutsideHome), "{p}");
    }
    assert_eq!(g.check_path(&h.home), Err(Refusal::MainFolder));
    for p in ["Desktop", "Documents", "documents", "Downloads", "AppData", "appdata", "Pictures", "Videos", "Music"] {
        assert_eq!(home(p), Err(Refusal::MainFolder), "{p}");
    }
    for p in [
        "AppData/Local",
        "AppData/Roaming",
        "AppData/Local/Temp",
        "AppData/Local/Packages/X/LocalState/a",
        "AppData/Local/Packages/X/LocalCache/a",
        "AppData/Local/Microsoft/Credentials/x",
        "AppData/Local/Microsoft/Windows/UsrClass.dat",
        "AppData/Local/Google/Chrome/User Data/Default",
        "AppData/Local/Google/Chrome/User Data/Default/Login Data",
        "AppData/Roaming/Slack",
        "AppData/Roaming/Catatan/data.sqlite",
        "AppData/Roaming/Microsoft/Protect/x",
        "NTUSER.DAT",
        "ntuser.dat.LOG1",
        "Saved Games/x",
        "Favorites/x",
        ".gitconfig",
        ".nuget",
    ] {
        assert_eq!(home(p), Err(Refusal::AppData), "{p}");
    }
    for p in ["OneDrive", "OneDrive/Documents/a", "OneDrive - Kantor/a", "onedrive/a", "Dropbox/a", "iCloudDrive/a"] {
        assert_eq!(home(p), Err(Refusal::Cloud), "{p}");
    }
    assert_eq!(home(".ssh/id"), Err(Refusal::Secret));
}

#[test]
fn alamat_yang_mengecoh_ditolak() {
    let h = Home::new();
    let g = h.guard();
    let base = h.home.display().to_string();
    for p in [
        format!(r"\\?\{base}\Downloads\a"),
        format!(r"{base}\Downloads\a."),
        format!(r"{base}\Downloads\a "),
        format!(r"{base}\Downloads\a:rahasia"),
        format!(r"{base}\Downloads\..\AppData"),
        format!(r"{base}\Downloads\*"),
        format!("{base}/Downloads/a"),
        r"\\server\berbagi\a".into(),
        r"Downloads\a".into(),
        r"C:Downloads\a".into(),
        r"\\.\C:".into(),
    ] {
        assert_eq!(g.check_path(Path::new(&p)), Err(Refusal::BadPath), "{p}");
    }
}

#[test]
fn tempat_yang_boleh() {
    let h = Home::new();
    let g = h.guard();
    for p in [
        "AppData/Local/Temp/x",
        "AppData/Local/CrashDumps/x.dmp",
        "AppData/Local/pip/cache",
        "AppData/Local/npm-cache/_cacache",
        "AppData/Local/Google/Chrome/User Data/Profile 1/Cache",
        "AppData/Roaming/Slack/Cache",
        ".nuget/packages",
        "Downloads/x.msi",
        "Documents/Kerja/a.zip",
        "Projects/a/node_modules",
    ] {
        assert_eq!(g.check_path(&h.at(p)), Ok(()), "{p}");
    }
}

#[test]
fn nama_pendek_dan_junction_ditolak() {
    let h = Home::new();
    let secret = h.outside.join("data").join("penting.bin");
    sample::file(&secret, 2 * MB, 1).unwrap();
    fs::create_dir_all(h.at("Downloads")).unwrap();
    // Junction tidak butuh izin admin, jadi paling mungkin ditemui.
    let ok =
        std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(h.at("Downloads/data")).arg(h.outside.join("data")).status();
    assert!(ok.unwrap().success());
    let target = Target { path: h.at("Downloads/data/penting.bin"), ..target_now(&secret) };
    assert_eq!(refused(h.go(&target)), Refusal::Link);
    let link = target_now(&h.at("Downloads/data"));
    assert_eq!(refused(h.go(&link)), Refusal::Link);
    assert!(secret.exists());
    // Pemindai juga tidak masuk lewat junction.
    assert!(h.scan().node(ROOT).size < MB);

    let long = h.file("Downloads/nama yang panjang sekali.bin", 2 * MB, 1);
    let short = h.at("Downloads/NAMAYA~1.BIN");
    if short.exists() {
        assert_eq!(refused(h.go(&Target { path: short, ..target_now(&long) })), Refusal::BadPath);
        assert!(long.exists());
    }
}

#[test]
fn pemindai_cepat_sama_dengan_cara_biasa() {
    let h = Home::new();
    sample::home(&h.home, 2).unwrap();
    for i in 0..3000 {
        h.text(&format!("Projects/banyak/{}/berkas-{i}-é-日本.txt", i % 37), &"x".repeat(5000 + i));
    }
    let shape = |plain| {
        let tree = scan(&Options { plain, ..Options::new(&h.home) }, &Arc::default()).unwrap();
        let mut all: Vec<_> = (0..tree.len() as u32).map(|i| (tree.path(i), tree.node(i).files, tree.node(i).mtime)).collect();
        all.sort();
        (all, tree.node(ROOT).size)
    };
    let ((fast, a), (slow, b)) = (shape(false), shape(true));
    assert_eq!(fast, slow);
    assert!(a.abs_diff(b) * 50 < b, "{a} vs {b}");
}

#[test]
fn folder_terlarang_ditandai() {
    let h = Home::new();
    h.file("tertutup/a.bin", 5 * MB, 1);
    let dir = h.at("tertutup");
    let access =
        |arguments: &[&str]| assert!(std::process::Command::new("icacls").arg(&dir).args(arguments).output().unwrap().status.success());
    access(&["/deny", "*S-1-1-0:(RD)"]);
    let progress = Arc::new(legaku_core::scan::Progress::default());
    let tree = scan(&Options::new(&h.home), &progress);
    access(&["/remove:d", "*S-1-1-0"]);
    let tree = tree.unwrap();
    let id = tree.find(&dir).unwrap();
    assert!(tree.node(id).has(legaku_core::tree::flag::DENIED));
    assert_eq!(progress.denied.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(h.guard().check_tree(&tree, id), Err(Refusal::Unseen));
}

#[test]
fn hard_link_dicatat_berbagi() {
    let h = Home::new();
    let first = h.file("satu.bin", 5 * MB, 1);
    let small = h.text("kecil/a.txt", &"x".repeat(200_000));
    let alone = h.scan().node(ROOT).size;
    fs::hard_link(&first, h.at("dua.bin")).unwrap();
    fs::hard_link(&first, h.at("tiga.bin")).unwrap();
    fs::hard_link(&small, h.at("kecil/b.txt")).unwrap();
    let tree = h.scan();
    assert_eq!(tree.node(ROOT).size, alone);
    assert!(tree.node(ROOT).reclaimable() < 100_000, "{}", tree.node(ROOT).reclaimable());
}

#[test]
fn recycle_bin_pindah_dan_kembali() {
    let _turn = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let h = Home::new();
    let name = format!("legaku-tes-{}", std::process::id());
    h.file(&format!("Downloads/{name}/a.bin"), 2 * MB, 1);
    h.text(&format!("Downloads/{name}/dalam/catatan.txt"), "isi asli");
    h.text(&format!("Downloads/{name}.txt"), "berkas tunggal");
    let mut history = History::open(h.outside.join("r"));
    for (i, path) in [format!("Downloads/{name}"), format!("Downloads/{name}.txt")].iter().enumerate() {
        let target = target_now(&h.at(path));
        let moved = move_one(&h.guard(), &SystemBin, &Apps::default(), &target, None).unwrap();
        assert!(!target.path.exists());
        assert!(moved.trashed.to_string_lossy().contains("$Recycle.Bin"), "{}", moved.trashed.display());
        history.add("tes", &moved, 1).unwrap();
        assert_eq!(History::state(&history.records()[i]), State::InTrash);
        let note = moved.trashed.to_string_lossy().replace("$R", "$I").replace("$Iecycle", "$Recycle");
        assert!(Path::new(&note).exists(), "{note}");
        history.restore(i, &SystemBin).unwrap();
        assert!(target.path.exists() && !moved.trashed.exists());
        assert!(!Path::new(&note).exists(), "catatannya tertinggal: {note}");
        assert_eq!(target_now(&target.path).inode, target.inode);
    }
    assert_eq!(fs::read_to_string(h.at(&format!("Downloads/{name}/dalam/catatan.txt"))).unwrap(), "isi asli");
    assert_eq!(fs::read_to_string(h.at(&format!("Downloads/{name}.txt"))).unwrap(), "berkas tunggal");
}

/// Kalau Recycle Bin dimatikan, Windows akan menghapus permanen. Legaku harus menolak.
#[test]
fn tidak_pernah_menghapus_permanen() {
    let _turn = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let h = Home::new();
    let targets = [
        target_now(&h.text("Downloads/jangan-hilang.txt", "penting")),
        target_now(h.text("Downloads/folder/jangan-hilang.txt", "penting").parent().unwrap()),
    ];
    // Recycle Bin dimatikan.
    for (t, r) in targets.iter().zip(with_bin(&h, 1, 5000, || targets.iter().map(|t| put(&h, t)).collect::<Vec<_>>())) {
        let e = r.expect_err("seharusnya ditolak");
        assert!(e.contains("Recycle Bin"), "{e}");
        assert!(t.path.exists(), "{} hilang", t.path.display());
    }
    assert_eq!(fs::read_to_string(&targets[0].path).unwrap(), "penting");
}

/// Recycle Bin menyala, tetapi barangnya lebih besar dari jatahnya. Biasanya Windows menghapusnya permanen.
#[test]
fn yang_terlalu_besar_tidak_hilang() {
    let _turn = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let h = Home::new();
    let file = target_now(&h.file("Downloads/besar.bin", 40 * MB, 1));
    h.file("Downloads/folder/a.bin", 20 * MB, 1);
    let folder = target_now(h.file("Downloads/folder/b.bin", 20 * MB, 1).parent().unwrap());
    let targets = [file, folder];
    let results = with_bin(&h, 0, 5, || targets.iter().map(|t| put(&h, t)).collect::<Vec<_>>());
    for (t, r) in targets.iter().zip(results) {
        let e = r.expect_err("seharusnya ditolak");
        assert!(e.contains("ruang Recycle Bin tidak cukup"), "{e}");
        assert!(t.path.exists(), "{} hilang", t.path.display());
    }
    assert_eq!(fs::metadata(&targets[0].path).unwrap().len(), 40 * MB);
    assert_eq!(fs::read_dir(&targets[1].path).unwrap().count(), 2);

    // Yang kedua muat sendirian, tetapi Windows akan membuang yang pertama supaya cukup.
    let [first, second] = ["satu", "dua"].map(|n| target_now(&h.file(&format!("Downloads/{n}.bin"), 30 * MB, 1)));
    let first = with_bin(&h, 0, 50_000, || put(&h, &first)).unwrap();
    let e = with_bin(&h, 0, 40, || put(&h, &second)).expect_err("seharusnya ditolak");
    assert!(e.contains("ruang Recycle Bin tidak cukup"), "{e}");
    assert!(first.exists() && second.path.exists());
}

fn put(h: &Home, target: &Target) -> Result<PathBuf, String> {
    move_one(&h.guard(), &SystemBin, &Apps::default(), target, None).map(|m| m.trashed).map_err(|e| e.to_string())
}

/// Menjalankan sesuatu dengan pengaturan Recycle Bin tertentu, lalu mengembalikannya seperti semula.
fn with_bin<T>(h: &Home, off: u32, capacity: u32, run: impl FnOnce() -> T) -> T {
    let place = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume";
    let key = CURRENT_USER.create(format!(r"{place}\{}", volume_id(&h.home))).unwrap();
    let settings = [("NukeOnDelete", off), ("MaxCapacity", capacity)];
    let before = settings.map(|(name, _)| key.get_u32(name).ok());
    for (name, value) in settings {
        key.set_u32(name, value).unwrap();
    }
    let result = run();
    for ((name, _), old) in settings.iter().zip(before) {
        match old {
            Some(v) => key.set_u32(name, v).unwrap(),
            None => key.remove_value(name).unwrap(),
        }
    }
    result
}

fn volume_id(path: &Path) -> String {
    let drive = &path.display().to_string()[..2];
    let out = std::process::Command::new("mountvol").args([&format!("{drive}\\"), "/L"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let start = text.find('{').unwrap_or_else(|| panic!("{text}"));
    text[start..=text.find('}').unwrap()].to_owned()
}

#[test]
fn saran_untuk_rumah_contoh() {
    let h = Home::new();
    sample::home(&h.home, 25).unwrap();
    let tree = h.scan();
    let found = h.suggest(&tree, &Apps::default());
    let get = |title: &str| {
        found
            .iter()
            .find(|s| s.title == title)
            .unwrap_or_else(|| panic!("tidak ada: {title}\n{:#?}", found.iter().map(|s| &s.title).collect::<Vec<_>>()))
    };
    for title in
        ["Cache Google Chrome", "Cache Spotify", "Cache Slack", "Cache Visual Studio Code", "Berkas sementara Windows", "Cache npm"]
    {
        assert_eq!(get(title).level, Level::Safe, "{title}");
    }
    assert_eq!(get("Pemasang Aplikasi.exe").category, Category::Installer);
    assert_eq!(get("Data Docker").level, Level::Guide);
    assert_eq!(get("Recycle Bin").level, Level::Guide);
    assert_eq!(get("Cadangan iPhone dan iPad").level, Level::Guide);
    for bad in ["Catatan", ".ssh", "klip-baru", "baru.tmp"] {
        assert!(!found.iter().any(|s| s.targets.iter().any(|t| t.path.to_string_lossy().contains(bad))), "{bad}");
    }
    let open = Apps(vec![RunningApp { bundle_id: "chrome".into(), name: "Google Chrome".into(), path: String::new() }]);
    let found = h.suggest(&tree, &open);
    assert_eq!(found.iter().find(|s| s.title == "Cache Google Chrome").unwrap().running.as_deref(), Some("Google Chrome"));
}

#[test]
fn aplikasi_dicopot_lewat_pencopotnya() {
    let h = Home::new();
    let name = format!("Legaku Tes {}", std::process::id());
    let place = format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{name}");
    let program = h.at("AppData/Local/Programs").join(&name);
    sample::file(&program.join("tes.dat"), 5 * MB, 1).unwrap();
    // Pencopot buatan: menghapus catatannya sendiri, seperti pencopot sungguhan.
    let script = program.join("copot.cmd");
    fs::write(&script, format!("@reg delete \"HKCU\\{place}\" /f >nul\r\n")).unwrap();
    let key = CURRENT_USER.create(&place).unwrap();
    for (k, v) in [
        ("DisplayName", format!("{name} 1.2.3")),
        ("DisplayVersion", "1.2.3".into()),
        ("Publisher", "PT Contoh".into()),
        ("InstallLocation", program.display().to_string()),
        ("UninstallString", format!("\"{}\" /hapus", script.display())),
    ] {
        key.set_string(k, v).unwrap();
    }
    let data = h.at("AppData/Roaming/PT Contoh").join(&name).join("data.db");
    sample::file(&data, 3 * MB, 1).unwrap();
    let other = h.at("AppData/Roaming/PT Contoh/Lain/data.db");
    sample::file(&other, 3 * MB, 1).unwrap();

    let tree = h.scan();
    let app = apps::list(&tree, &h.guard()).into_iter().find(|a| a.name == name).expect("tercatat di daftar aplikasi");
    assert!(app.size >= 5 * MB);
    assert_eq!(app.leftovers.len(), 1);
    assert!(app.leftovers[0].sure);
    let target = &app.leftovers[0].target;
    let go = |t: &_| apps::move_leftover(&h.guard(), &h.bin, &Apps::default(), &app, &[], t);

    assert!(apps::still_installed(&app));
    assert!(go(target).is_err(), "datanya tidak boleh pindah selama masih terpasang");
    assert!(data.exists());

    apps::run_uninstaller(&app).unwrap();
    for _ in 0..100 {
        if !apps::still_installed(&app) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(!apps::still_installed(&app));
    go(target).unwrap();
    assert!(!data.exists() && other.exists());
    assert_eq!(refused(go(&target_now(&h.at("AppData/Roaming/PT Contoh")))), Refusal::AppData);
}

#[test]
fn membaca_keadaan_windows() {
    let running = Apps::now();
    let own = std::env::current_exe().unwrap();
    assert!(running.0.iter().any(|a| Path::new(&a.path) == own), "proses tes ini sendiri harus terlihat");
    let icon = legaku_core::system::icon_of(Path::new(r"C:\Windows\explorer.exe")).expect("ikon Explorer");
    assert!(icon.starts_with(b"\x89PNG"));
}
