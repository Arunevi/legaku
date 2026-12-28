//! Tes berkas kembar: yang dipindahkan harus selalu punya salinan yang sama persis.

mod umum;

use legaku_core::dups::{self, Group, Progress};
use legaku_core::guard::Refusal;
use legaku_core::tree::Tree;
use legaku_core::{os, sample};
use std::fs;
use std::path::Path;
use umum::*;

/// Berkas 3 MB yang isinya ditentukan `seed`.
fn write(h: &Home, path: &str, seed: u8) -> std::path::PathBuf {
    write_sized(h, path, seed, 3 * 1024 * 1024)
}

fn write_sized(h: &Home, path: &str, seed: u8, len: usize) -> std::path::PathBuf {
    let p = h.at(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, (0..len).map(|i| (i / 7 % 251) as u8 ^ seed).collect::<Vec<_>>()).unwrap();
    p
}

fn find(h: &Home, tree: &Tree) -> Vec<Group> {
    dups::find(tree, &h.guard(), &dups::candidates(tree, &h.home, None), &Progress::default()).unwrap()
}

fn names(g: &Group) -> Vec<String> {
    g.copies.iter().map(|c| c.target.path.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

#[test]
fn hanya_yang_isinya_sama_persis() {
    let h = Home::new();
    write(&h, "Documents/a.bin", 1);
    write(&h, "Downloads/a (1).bin", 1);
    // Panjang sama, isi beda.
    write(&h, "Documents/b.bin", 2);
    // Panjang, awal, tengah, dan akhir sama; hanya satu byte di sela-selanya yang beda.
    let tricky = write(&h, "Documents/c.bin", 1);
    let mut bytes = fs::read(&tricky).unwrap();
    bytes[700_000] ^= 1;
    fs::write(&tricky, bytes).unwrap();

    let groups = find(&h, &h.scan());
    assert_eq!(groups.len(), 1);
    assert_eq!(names(&groups[0]), ["a.bin", "a (1).bin"]);
    // Yang di Dokumen lebih rapi daripada unduhan bernomor.
    assert_eq!(groups[0].keep, 0);
}

#[test]
fn folder_aplikasi_dan_hasil_build_tidak_ikut() {
    let h = Home::new();
    write(&h, "Documents/a.bin", 1);
    for p in [
        "Library/Application Support/X/a.bin",
        "AppData/Roaming/X/a.bin",
        ".rahasia/a.bin",
        "Pictures/Foto.photoslibrary/originals/a.bin",
        "Projects/web/node_modules/a.bin",
    ] {
        write(&h, p, 1);
    }
    h.text("Projects/web/package.json", "{}");
    let tree = h.scan();
    let found: Vec<String> = dups::candidates(&tree, &h.home, None).iter().map(|&n| tree.path(n).display().to_string()).collect();
    if cfg!(windows) {
        assert_eq!(found.len(), 2, "{found:?}"); // "Library" di Windows hanya folder biasa.
    } else {
        assert_eq!(found.len(), 2, "{found:?}"); // Begitu juga "AppData" di Mac.
    }
    assert!(!found.iter().any(|f| f.contains("rahasia") || f.contains("photoslibrary") || f.contains("node_modules")));
}

#[test]
fn hard_link_bukan_salinan() {
    let h = Home::new();
    let a = write(&h, "Documents/a.bin", 1);
    fs::hard_link(&a, h.at("Documents/b.bin")).unwrap();
    assert!(find(&h, &h.scan()).is_empty());
    // Walaupun tampilan keliru memintanya, mesinnya tetap menolak.
    let r = dups::move_copy(&h.guard(), &h.bin, &target_now(&h.at("Documents/b.bin")), &target_now(&a));
    assert_eq!(refused(r), Refusal::NoCopy);
    assert!(h.at("Documents/b.bin").exists());
}

#[test]
fn salinan_dipindahkan_yang_asli_tetap() {
    let h = Home::new();
    let a = write(&h, "Documents/a.bin", 1);
    let b = write(&h, "Downloads/a.bin", 1);
    let g = &find(&h, &h.scan())[0];
    assert_eq!(g.copies[g.keep].target.path, a);
    let extra = &g.copies[1 - g.keep].target;
    let moved = dups::move_copy(&h.guard(), &h.bin, extra, &g.copies[g.keep].target).unwrap();
    assert!(a.exists() && !b.exists() && moved.trashed.exists());
    assert_eq!(fs::read(&a).unwrap(), fs::read(&moved.trashed).unwrap());
}

/// Inti janjinya: kalau salinan yang disimpan hilang, berubah, atau tidak sama, tidak ada yang pindah.
#[test]
fn tanpa_salinan_tidak_ada_yang_dipindahkan() {
    let h = Home::new();
    let a = write(&h, "Documents/a.bin", 1);
    let b = write(&h, "Downloads/a.bin", 1);
    let (keep, extra) = (target_now(&a), target_now(&b));
    let go = |keep: &_, extra: &_| refused(dups::move_copy(&h.guard(), &h.bin, extra, keep));

    assert_eq!(go(&extra, &extra), Refusal::NoCopy, "dirinya sendiri bukan salinan");

    // Isi yang disimpan berubah, walaupun tanggal dan panjangnya dibuat sama.
    let time = fs::metadata(&a).unwrap().modified().unwrap();
    let mut bytes = fs::read(&a).unwrap();
    bytes[1_234_567] ^= 0xFF;
    fs::write(&a, &bytes).unwrap();
    fs::File::options().write(true).open(&a).unwrap().set_modified(time).unwrap();
    assert_eq!(os::meta(&a).unwrap().mtime, keep.mtime);
    assert_eq!(go(&keep, &extra), Refusal::NoCopy);

    // Yang disimpan sudah hilang.
    fs::rename(&a, h.at("Documents/lain.bin")).unwrap();
    assert_eq!(go(&keep, &extra), Refusal::NoCopy);

    // Diganti symlink ke salinan yang mau dibuang.
    symlink(&b, &a);
    assert_eq!(go(&keep, &extra), Refusal::NoCopy);
    assert!(b.exists());
}

#[test]
fn berkas_awan_dan_terlindung_boleh_jadi_simpanan() {
    let h = Home::new();
    // Folder layanan awan tidak boleh disentuh, tetapi salinannya di sana tetap dihitung.
    write(&h, "Dropbox/a.bin", 1);
    write(&h, "Documents/a.bin", 1);
    let groups = find(&h, &h.scan());
    assert_eq!(groups.len(), 1);
    let g = &groups[0];
    assert!(g.copies[g.keep].target.path.starts_with(h.at("Dropbox")));
    assert_eq!(g.copies[g.keep].allowed, Err(Refusal::Cloud));
    // Yang di awan sendiri ditolak kalau diminta dipindahkan.
    let r = dups::move_copy(&h.guard(), &h.bin, &g.copies[g.keep].target, &g.copies[1 - g.keep].target);
    assert_eq!(refused(r), Refusal::Cloud);
}

#[test]
fn bisa_dibatalkan() {
    let h = Home::new();
    write(&h, "Documents/a.bin", 1);
    write(&h, "Downloads/a.bin", 1);
    let tree = h.scan();
    let progress = Progress::default();
    progress.cancel();
    assert!(dups::find(&tree, &h.guard(), &dups::candidates(&tree, &h.home, None), &progress).is_none());
}

#[test]
fn rumah_contoh_punya_tiga_kelompok() {
    let h = Home::new();
    sample::home(&h.home, 5).unwrap();
    let groups = find(&h, &h.scan());
    assert_eq!(groups.len(), 3, "{:?}", groups.iter().map(names).collect::<Vec<_>>());
    assert_eq!(groups[0].copies.len(), 3);
    let kept = |g: &Group| g.copies[g.keep].target.path.parent().and_then(Path::file_name).unwrap().to_owned();
    assert_eq!(kept(&groups[0]), "Keluarga");
    assert!(groups.windows(2).all(|w| w[0].extra() >= w[1].extra()));
}
