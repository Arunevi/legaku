//! Hasil satu pemindaian beserta semua yang dihitung darinya. Semuanya dihitung di belakang,
//! supaya tampilan tidak pernah tersendat.

use crate::config::Config;
use legaku_core::disk::Disk;
use legaku_core::growth::{self, Change, Snapshot, Store};
use legaku_core::guard::Guard;
use legaku_core::overview::{self, Part};
use legaku_core::rules::{Category, Context as Rules, Level, Suggestion, suggest};
use legaku_core::system::{self, Apps};
use legaku_core::tree::{NodeId, ROOT, Tree};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

pub struct Found {
    pub tree: Arc<Tree>,
    pub derived: Derived,
    pub at: i64,
    /// Yang dipindahkan ke Tong Sampah sejak dipindai.
    pub moved: u64,
    /// Dibuka dari hasil yang disimpan, jadi isi folder bisa sudah berubah.
    pub saved: bool,
}

/// Semua yang berubah kalau ada barang yang dipindahkan atau dikembalikan.
pub struct Derived {
    pub suggestions: Vec<Suggestion>,
    pub disk: Disk,
    pub parts: [(Part, u64); 6],
    pub biggest: Vec<NodeId>,
}

impl Derived {
    pub fn new(tree: &Tree, config: &Config, guard: &Guard) -> Self {
        let disk = config.disk(tree.node(ROOT).size);
        let names: RefCell<HashMap<String, Option<String>>> = RefCell::default();
        let installed_name = |id: &str| names.borrow_mut().entry(id.to_owned()).or_insert_with(|| system::installed_name(id)).clone();
        Self {
            suggestions: suggest(&Rules { tree, guard, apps: &Apps::now(), now: crate::app::now(), installed_name: &installed_name }),
            parts: overview::parts(tree, guard.home(), &disk),
            biggest: overview::biggest_folders(tree, guard.home(), 5),
            disk,
        }
    }
}

impl Found {
    pub fn new(tree: Tree, config: &Config, guard: &Guard, at: i64) -> Self {
        let derived = Derived::new(&tree, config, guard);
        Self { tree: Arc::new(tree), derived, at, moved: 0, saved: false }
    }

    pub fn of(&self, level: Level) -> impl Iterator<Item = &Suggestion> {
        self.derived.suggestions.iter().filter(move |s| s.level == level)
    }
    /// Perkiraan isi Tong Sampah saat ini.
    pub fn in_trash(&self) -> u64 {
        self.derived.suggestions.iter().filter(|s| s.category == Category::Trash).map(|s| s.size).sum::<u64>() + self.moved
    }

    /// Pohonnya untuk diubah. Kalau sedang dibaca pekerjaan di belakang, disalin dulu.
    pub fn tree_mut(&mut self) -> &mut Tree {
        Arc::make_mut(&mut self.tree)
    }
}

/// Isi layar Bertambah untuk satu rentang waktu.
pub struct Growth {
    pub days: i64,
    /// Jejak yang dibandingkan. Kosong kalau baru ada satu.
    pub since: Option<i64>,
    /// Salah satu jejaknya dibuat tanpa izin penuh, jadi angkanya bisa meleset.
    pub partial: bool,
    pub changes: Vec<Change>,
    /// (waktu, ruang terpakai) semua jejak, dari yang paling lama.
    pub line: Vec<(i64, u64)>,
}

/// Menyimpan jejak pemindaian yang baru selesai.
pub fn leave_trail(config: &Config, tree: &Tree, at: i64, used: u64, partial: bool) {
    if let Err(e) = Store::new(config.trail()).save(&Snapshot::take(tree, at, used, partial)) {
        eprintln!("Jejak tidak bisa disimpan: {e}");
    }
}

pub fn growth(config: &Config, guard: &Guard, tree: &Tree, at: i64, used: u64, days: i64) -> Growth {
    let store = Store::new(config.trail());
    let times: Vec<i64> = store.times().into_iter().filter(|&t| t < at).collect();
    let mut line: Vec<(i64, u64)> = times.iter().filter_map(|&t| Some((t, store.load(t)?.used))).filter(|p| p.1 > 0).collect();
    line.push((at, used));
    let since = growth::closest(&times, at, days);
    let old = since.and_then(|t| store.load(t));
    Growth {
        days,
        since: old.as_ref().map(|o| o.time),
        partial: old.as_ref().is_some_and(|o| o.partial),
        changes: old.map(|o| growth::compare(&o, tree, guard.home(), config.min_change())).unwrap_or_default(),
        line,
    }
}
