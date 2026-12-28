//! Tes mencopot aplikasi Mac, dengan aplikasi buatan di folder rumah buatan.
#![cfg(not(windows))]

mod umum;

use legaku_core::apps::{self, App, Kind};
use legaku_core::guard::{Guard, Refusal};
use legaku_core::sample::app_info;
use legaku_core::system::{Apps, RunningApp};
use legaku_core::trash::Failure;
use std::fs;
use std::path::Path;
use umum::*;

fn install(h: &Home, name: &str, id: &str) {
    let bundle = format!("Applications/{name}.app");
    h.file(&format!("{bundle}/Contents/MacOS/program"), 5 * MB, 10);
    app_info(&h.at(&bundle), id, "1.0").unwrap();
}

/// Hanya aplikasi di rumah buatan; folder /Applications yang asli tidak ikut terbaca.
fn list(h: &Home) -> Vec<App> {
    apps::list(&h.scan(), &h.guard())
}

fn one(h: &Home, name: &str) -> App {
    list(h).into_iter().find(|a| a.name == name).unwrap()
}

#[test]
fn hanya_data_yang_pasti_miliknya() {
    let h = Home::new();
    install(&h, "Studio", "com.contoh.studio");
    let own = [
        "Library/Application Support/com.contoh.studio/a.db",
        "Library/Caches/com.contoh.studio/b",
        "Library/Containers/com.contoh.studio/Data/c",
        "Library/Preferences/com.contoh.studio.plist",
    ];
    let by_name = "Library/Application Support/Studio/d";
    let foreign = [
        "Library/Application Support/com.contoh.studio2/a",
        "Library/Application Support/com.contoh/a",
        "Library/Application Support/Studio Lain/a",
        "Library/Caches/com.contoh.studi/a",
        "Library/Preferences/com.contoh.studiopro.plist",
        "Library/Group Containers/group.com.contoh.studio/a",
        "Documents/Studio/karya.bin",
        "Documents/com.contoh.studio/karya.bin",
    ];
    for p in own.iter().chain([&by_name]).chain(&foreign) {
        h.file(p, 2 * MB, 5);
    }
    let app = one(&h, "Studio");
    assert_eq!(app.allowed, Ok(()));
    let sure: Vec<&Path> = app.leftovers.iter().filter(|l| l.sure).map(|l| &*l.target.path).collect();
    assert_eq!(sure.len(), 4, "{sure:?}");
    let unsure: Vec<&Path> = app.leftovers.iter().filter(|l| !l.sure).map(|l| &*l.target.path).collect();
    assert_eq!(unsure, [h.at("Library/Application Support/Studio")]);
    for f in &foreign {
        let f = h.at(f);
        assert!(!app.leftovers.iter().any(|l| f.starts_with(&l.target.path)), "{}", f.display());
    }

    // Data tidak bisa dipindahkan selama aplikasinya masih ada.
    let go = |app: &App, target: &_| apps::move_leftover(&h.guard(), &h.bin, &Apps::default(), app, &[], target);
    assert!(matches!(go(&app, &app.leftovers[0].target), Err(Failure::System(_))));

    let moved = apps::move_app(&h.guard(), &h.bin, &Apps::default(), &app).unwrap();
    assert!(!h.at("Applications/Studio.app").exists() && moved.trashed.exists());
    for l in app.leftovers.iter().filter(|l| l.sure) {
        go(&app, &l.target).unwrap();
        assert!(!l.target.path.exists());
    }
    for f in foreign.iter().chain([&by_name]) {
        assert!(h.at(f).exists(), "{f}");
    }
    // Alamat lain tidak bisa diselundupkan lewat jalur ini.
    for f in ["Documents/Studio", "Library/Application Support/Studio Lain", "Library/Application Support", "Library"] {
        assert_eq!(refused(go(&app, &target_now(&h.at(f)))), Refusal::AppData, "{f}");
        assert!(h.at(f).exists());
    }
}

#[test]
fn pindah_lalu_kembali_utuh() {
    use legaku_core::history::History;
    let h = Home::new();
    install(&h, "Studio", "com.contoh.studio");
    h.text("Library/Preferences/com.contoh.studio.plist", "pilihanku");
    let app = one(&h, "Studio");
    let mut history = History::open(h.outside.join("r"));
    let moved = apps::move_app(&h.guard(), &h.bin, &Apps::default(), &app).unwrap();
    history.add("Studio", &moved, 1).unwrap();
    let moved = apps::move_leftover(&h.guard(), &h.bin, &Apps::default(), &app, &[], &app.leftovers[0].target).unwrap();
    history.add("Studio, pengaturan", &moved, 1).unwrap();
    history.restore(1, &h.bin).unwrap();
    history.restore(0, &h.bin).unwrap();
    assert_eq!(fs::read_to_string(h.at("Library/Preferences/com.contoh.studio.plist")).unwrap(), "pilihanku");
    assert!(h.at("Applications/Studio.app/Contents/MacOS/program").exists());
    assert_eq!(one(&h, "Studio").id, "com.contoh.studio");
}

#[test]
fn letak_dan_jenis_aplikasi_dibatasi() {
    let h = Home::new();
    let g = h.guard();
    let ok = "com.contoh.x";
    assert_eq!(g.check_app(Path::new("/Applications/X.app"), ok), Ok(()));
    assert_eq!(g.check_app(Path::new("/Applications/Paket/X.app"), ok), Ok(()));
    assert_eq!(g.check_app(&h.at("Applications/X.app"), ok), Ok(()));
    for p in [
        "/System/Applications/Mail.app",
        "/Applications",
        "/Applications/Utilities",
        "/Applications/X.app/Contents",
        "/Applications/X.app/Contents/Y.app",
        "/Applications/X.app/Y.app",
        "/Applications/A/B/X.app",
        "/usr/X.app",
        "/Library/X.app",
    ] {
        assert_eq!(g.check_app(Path::new(p), ok), Err(Refusal::OutsideHome), "{p}");
    }
    assert_eq!(g.check_app(Path::new("/Applications/../X.app"), ok), Err(Refusal::BadPath));
    assert_eq!(g.check_app(&h.at("Documents/X.app"), ok), Err(Refusal::OutsideHome));
    assert_eq!(g.check_app(Path::new("/Applications/Legaku.app"), "com.arunevi.legaku"), Err(Refusal::SystemApp));
}

#[test]
fn identitas_aneh_tidak_menghasilkan_alamat() {
    let h = Home::new();
    for (name, id) in [
        ("Satu", ""),
        ("Dua", "."),
        ("Tiga", ".."),
        ("Empat", "../../Documents"),
        ("Lima", "com.apple.mail"),
        ("Enam", "com/contoh"),
        ("Tujuh", "tanpatitik"),
        ("Delapan", "com..x"),
    ] {
        install(&h, name, id);
        let app = App { id: id.into(), ..one_or_blank(&h, name) };
        assert!(apps::places(&h.home, &app).is_empty(), "{id:?}");
    }
    // Nama yang umum tidak pernah dianggap milik satu aplikasi.
    for name in ["Google", "Caches", "Adobe", "..", "a", "Microsoft", "x/y"] {
        let app = App { id: "com.contoh.x".into(), name: name.into(), ..blank() };
        assert!(apps::places(&h.home, &app).iter().all(|p| p.sure), "{name}");
    }
}

fn one_or_blank(h: &Home, name: &str) -> App {
    list(h).into_iter().find(|a| a.name == name).unwrap_or_else(blank)
}

fn blank() -> App {
    App {
        id: String::new(),
        name: "Kosong".into(),
        publisher: None,
        version: None,
        path: None,
        node: None,
        size: 0,
        last_used: None,
        installed: None,
        allowed: Ok(()),
        leftovers: Vec::new(),
        uninstaller: None,
        icon: None,
    }
}

#[test]
fn yang_sedang_terbuka_atau_berganti_ditolak() {
    let h = Home::new();
    install(&h, "Studio", "com.contoh.studio");
    let app = one(&h, "Studio");
    let open = Apps(vec![RunningApp { bundle_id: "com.contoh.studio".into(), name: "Studio".into(), path: String::new() }]);
    assert_eq!(refused(apps::move_app(&h.guard(), &h.bin, &open, &app)), Refusal::InUse("Studio".into()));

    // Diganti aplikasi lain dengan nama berkas yang sama.
    fs::remove_dir_all(h.at("Applications/Studio.app")).unwrap();
    install(&h, "Studio", "com.lain.studio");
    assert_eq!(refused(apps::move_app(&h.guard(), &h.bin, &Apps::default(), &app)), Refusal::Changed);
    assert!(h.at("Applications/Studio.app").exists());
}

#[test]
fn data_yang_dipakai_salinan_lain_dibiarkan() {
    let h = Home::new();
    install(&h, "Studio", "com.contoh.studio");
    install(&h, "Studio Beta", "com.contoh.studio");
    h.file("Library/Application Support/com.contoh.studio/a", 2 * MB, 1);
    let all = list(&h);
    let app = all.iter().find(|a| a.name == "Studio").unwrap();
    apps::move_app(&h.guard(), &h.bin, &Apps::default(), app).unwrap();
    let r = apps::move_leftover(&h.guard(), &h.bin, &Apps::default(), app, &all, &app.leftovers[0].target);
    assert_eq!(refused(r), Refusal::SharedData);
}

#[test]
fn data_yang_ternyata_symlink_ditolak() {
    let h = Home::new();
    install(&h, "Studio", "com.contoh.studio");
    file_outside(&h);
    fs::create_dir_all(h.at("Library/Caches")).unwrap();
    symlink(&h.outside.join("penting"), &h.at("Library/Caches/com.contoh.studio"));
    let app = one(&h, "Studio");
    assert!(app.leftovers.is_empty());
    apps::move_app(&h.guard(), &h.bin, &Apps::default(), &app).unwrap();
    let r = apps::move_leftover(&h.guard(), &h.bin, &Apps::default(), &app, &[], &target_now(&h.at("Library/Caches/com.contoh.studio")));
    assert_eq!(refused(r), Refusal::Link);
}

fn file_outside(h: &Home) {
    legaku_core::sample::file(&h.outside.join("penting/a"), 2 * MB, 1).unwrap();
}

#[test]
fn rumah_contoh_punya_tiga_aplikasi() {
    let h = Home::new();
    legaku_core::sample::home(&h.home, 5).unwrap();
    let all = list(&h);
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].name, "Studio Video");
    assert_eq!(all[0].leftovers.iter().map(|l| l.kind).collect::<Vec<_>>(), [Kind::Data, Kind::Settings, Kind::Cache]);
    assert!(Guard::new(&h.home).is_ok());
}
