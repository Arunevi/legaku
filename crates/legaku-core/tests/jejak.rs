//! Tes jejak ukuran folder dan hasil pindai yang disimpan.

mod umum;

use legaku_core::cache;
use legaku_core::growth::{Snapshot, Store, compare};
use legaku_core::tree::{ROOT, Tree};
use std::fs;
use umum::*;

fn snapshot(tree: &Tree, time: i64) -> Snapshot {
    Snapshot::take(tree, time, tree.node(ROOT).size, false)
}

#[test]
fn menyebut_folder_yang_bertambah() {
    let h = Home::new();
    h.file("Movies/Rekaman/lama.mov", 60 * MB, 100);
    h.file("Documents/Kerja/a.bin", 40 * MB, 100);
    h.file("Documents/Tetap/b.bin", 90 * MB, 100);
    h.file("Downloads/x/hapus.bin", 50 * MB, 100);
    let old = snapshot(&h.scan(), now() - 86_400);

    let fresh = h.file("Movies/Rekaman/baru.mov", 80 * MB, 0);
    h.file("Pictures/Liburan/foto.bin", 30 * MB, 0);
    fs::remove_dir_all(h.at("Downloads/x")).unwrap();
    let tree = h.scan();
    let changes = compare(&old, &tree, &h.home, 10 * MB);
    let short: Vec<(String, i64, bool)> = changes
        .iter()
        .map(|c| {
            let path = c.path.strip_prefix(&h.home).unwrap().to_string_lossy().replace('\\', "/");
            (path, (c.delta as f64 / MB as f64).round() as i64, c.new)
        })
        .collect();
    assert_eq!(short, [("Movies/Rekaman".into(), 80, false), ("Pictures".into(), 30, true), ("Downloads/x".into(), -50, false)]);
    assert_eq!(changes[0].fresh.iter().map(|&n| tree.path(n)).collect::<Vec<_>>(), [fresh]);
    // Jumlah semua perubahan sama dengan perubahan totalnya.
    let total = tree.node(ROOT).size as i64 - old.folders[0].2 as i64;
    assert!((changes.iter().map(|c| c.delta).sum::<i64>() - total).abs() < 10 * MB as i64);
}

#[test]
fn tidak_berubah_tidak_ada_laporan() {
    let h = Home::new();
    h.file("Documents/a.bin", 60 * MB, 100);
    let tree = h.scan();
    assert!(compare(&snapshot(&tree, 1), &tree, &h.home, 10 * MB).is_empty());
}

#[test]
fn folder_lain_tidak_dibandingkan() {
    let (a, b) = (Home::new(), Home::new());
    a.file("x/a.bin", 60 * MB, 1);
    b.file("x/a.bin", 90 * MB, 1);
    assert!(compare(&snapshot(&a.scan(), 1), &b.scan(), &b.home, MB).is_empty());
}

#[test]
fn jejak_disimpan_dan_dibaca_lagi() {
    let h = Home::new();
    h.file("Documents/catatan é 日本.d/a.bin", 60 * MB, 100);
    let s = snapshot(&h.scan(), 1000);
    let store = Store::new(h.outside.join("jejak"));
    assert!(store.times().is_empty());
    store.save(&s).unwrap();
    assert_eq!(store.times(), [1000]);
    assert_eq!(store.load(1000), Some(s));
    fs::write(h.outside.join("jejak").join("2000.json"), "{rusak").unwrap();
    assert_eq!(store.load(2000), None);
}

#[test]
fn hasil_pindai_disimpan_utuh() {
    let h = Home::new();
    legaku_core::sample::home(&h.home, 1).unwrap();
    h.file("Documents/nama é 日本/a.bin", 3 * MB, 1);
    let mut tree = h.scan();
    let removed = tree.find(&h.at("Documents/Kerja")).unwrap();
    tree.mark_removed(removed);
    let file = h.outside.join("hasil");
    let info = cache::Info { time: 77, files: 5 };
    cache::save(&file, &tree, info).unwrap();
    let (again, read) = cache::load(&file).unwrap();
    assert_eq!(read, info);
    assert_eq!(again.len(), tree.len());
    for id in 0..tree.len() as u32 {
        let (a, b) = (tree.node(id), again.node(id));
        assert_eq!(tree.path(id), again.path(id));
        assert_eq!((a.size, a.shared, a.files, a.flags, a.mtime, a.inode), (b.size, b.shared, b.files, b.flags, b.mtime, b.inode));
        // Urutannya disusun ulang dari ukuran terbaru, jadi yang dibandingkan isinya.
        let sorted = |t: &Tree| {
            let mut c = t.children(id).to_vec();
            c.sort();
            c
        };
        assert_eq!(sorted(&tree), sorted(&again));
    }

    // Berkas yang rusak atau terpotong diabaikan, tidak pernah membuat aplikasi berhenti.
    let bytes = fs::read(&file).unwrap();
    for cut in [0, 5, 40, 100, bytes.len() - 1] {
        fs::write(&file, &bytes[..cut]).unwrap();
        assert!(cache::load(&file).is_none());
    }
    let mut broken = bytes.clone();
    broken[bytes.len() / 2] ^= 1;
    fs::write(&file, broken).unwrap();
    assert!(cache::load(&file).is_none());
}
