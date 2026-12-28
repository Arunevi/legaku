//! Folder rumah buatan untuk semua tes. Tidak ada yang menyentuh berkas di luar folder sementaranya.
#![allow(dead_code)]

use legaku_core::guard::{Guard, Refusal, Target};
use legaku_core::os;
use legaku_core::rules::{Context, Suggestion, suggest};
use legaku_core::sample::file;
use legaku_core::scan::{Options, scan};
use legaku_core::system::Apps;
use legaku_core::trash::{Failure, FolderBin, Moved, move_one};
use legaku_core::tree::Tree;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

pub const MB: u64 = 1_000_000;

pub struct Home {
    _temp: TempDir,
    pub home: PathBuf,
    pub outside: PathBuf,
    pub bin: FolderBin,
}

impl Home {
    pub fn new() -> Self {
        let temp = TempDir::new().unwrap();
        let base = os::canonical(temp.path()).unwrap();
        let home = base.join("rumah");
        let outside = base.join("luar");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&outside).unwrap();
        Self { bin: FolderBin(base.join("sampah")), home, outside, _temp: temp }
    }
    /// Alamat di dalam rumah, dengan pemisah folder yang sesuai sistemnya.
    pub fn at(&self, path: &str) -> PathBuf {
        path.split('/').fold(self.home.clone(), |p, part| p.join(part))
    }
    pub fn file(&self, path: &str, size: u64, age: u64) -> PathBuf {
        let p = self.at(path);
        file(&p, size, age).unwrap();
        p
    }
    pub fn text(&self, path: &str, text: &str) -> PathBuf {
        let p = self.at(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, text).unwrap();
        p
    }
    pub fn scan(&self) -> Tree {
        scan(&Options::new(&self.home), &Arc::default()).unwrap()
    }
    pub fn guard(&self) -> Guard {
        Guard::new(&self.home).unwrap()
    }
    pub fn suggest(&self, tree: &Tree, apps: &Apps) -> Vec<Suggestion> {
        suggest(&Context { tree, guard: &self.guard(), apps, now: now(), installed_name: &|_| None })
    }
    pub fn target(&self, path: &str) -> Target {
        let tree = self.scan();
        Target::from_tree(&tree, tree.find(&self.at(path)).unwrap())
    }
    pub fn go(&self, target: &Target) -> Result<Moved, Failure> {
        move_one(&self.guard(), &self.bin, &Apps::default(), target, None)
    }
}

/// Barang yang ada di disk sekarang, tanpa lewat pemindai.
pub fn target_now(path: &Path) -> Target {
    let m = os::meta(path).unwrap();
    Target { path: path.to_owned(), inode: m.inode, is_dir: m.is_dir, size: m.len, mtime: m.mtime }
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

pub fn refused(r: Result<Moved, Failure>) -> Refusal {
    match r {
        Err(Failure::Refused(r)) => r,
        other => panic!("seharusnya ditolak, ternyata {other:?}"),
    }
}

/// Symlink ke folder atau berkas. Di Windows ini butuh izin admin atau mode pengembang.
pub fn symlink(to: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, link).unwrap();
    #[cfg(windows)]
    if to.is_dir() {
        std::os::windows::fs::symlink_dir(to, link).unwrap();
    } else {
        std::os::windows::fs::symlink_file(to, link).unwrap();
    }
}
