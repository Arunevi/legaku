//! Aplikasi yang terpasang, dan cara mencopotnya sampai ke data yang ditinggalkannya.
//!
//! Di Mac, aplikasinya dipindahkan ke Tong Sampah, lalu datanya. Di Windows, aplikasinya dicopot
//! lewat pencopot resminya, dan baru setelah itu sisa datanya bisa dibuang.
//!
//! Data yang ditinggalkan tidak pernah ditebak-tebak: hanya alamat yang namanya persis sama dengan
//! identitas atau nama aplikasinya, dari daftar di [`places`].

#[cfg_attr(windows, path = "apps/windows.rs")]
#[cfg_attr(not(windows), path = "apps/mac.rs")]
mod system;

pub use system::*;

use crate::guard::{Guard, Refusal, Target};
use crate::os;
use crate::system::Apps;
use crate::trash::{Bin, Failure, Moved};
use crate::tree::{NodeId, Tree};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct App {
    /// Bundle ID di Mac, letak catatannya di registry di Windows.
    pub id: String,
    pub name: String,
    pub publisher: Option<String>,
    pub version: Option<String>,
    /// Paket `.app` di Mac, folder pemasangannya di Windows.
    pub path: Option<PathBuf>,
    pub node: Option<NodeId>,
    pub size: u64,
    pub last_used: Option<i64>,
    pub installed: Option<i64>,
    /// Bisa dicopot dari Legaku atau tidak.
    pub allowed: Result<(), Refusal>,
    pub leftovers: Vec<Leftover>,
    /// Perintah pencopot resminya. Hanya ada di Windows.
    pub uninstaller: Option<String>,
    /// Berkas tempat ikonnya disimpan.
    pub icon: Option<PathBuf>,
}

impl App {
    /// Aplikasi beserta semua datanya.
    pub fn total(&self) -> u64 {
        self.size + self.leftovers.iter().map(|l| l.target.size).sum::<u64>()
    }
}

/// Satu tempat data aplikasi.
#[derive(Clone, Debug)]
pub struct Leftover {
    pub node: Option<NodeId>,
    pub target: Target,
    pub kind: Kind,
    /// Alamatnya memakai identitas aplikasi, jadi pasti miliknya. Yang hanya cocok namanya tidak
    /// pernah dicentang sendiri.
    pub sure: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Data,
    Settings,
    Cache,
    Logs,
}

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Kind::Data => "Data aplikasi",
            Kind::Settings => "Pengaturan",
            Kind::Cache => "Cache",
            Kind::Logs => "Catatan (log)",
        }
    }
}

/// Satu alamat yang mungkin dipakai sebuah aplikasi.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub path: PathBuf,
    pub kind: Kind,
    pub sure: bool,
}

/// Nama folder yang dipakai bersama banyak aplikasi, jadi tidak pernah dianggap milik satu aplikasi.
const SHARED_NAMES: &[&str] = &[
    "adobe",
    "amd",
    "android",
    "apple",
    "apple computer",
    "application support",
    "apps",
    "autodesk",
    "bin",
    "cache",
    "caches",
    "common",
    "common files",
    "comms",
    "containers",
    "crashreporter",
    "data",
    "default",
    "docker",
    "documents",
    "google",
    "group containers",
    "history",
    "http",
    "intel",
    "java",
    "jetbrains",
    "library",
    "local",
    "locallow",
    "logs",
    "microsoft",
    "mozilla",
    "node",
    "npm",
    "nvidia",
    "nvidia corporation",
    "oracle",
    "package cache",
    "packages",
    "pip",
    "preferences",
    "programs",
    "publishers",
    "python",
    "roaming",
    "steam",
    "system",
    "temp",
    "update",
    "updater",
    "users",
    "windows",
];

/// Nama yang aman dipakai sebagai nama folder dan cukup khas untuk satu aplikasi.
pub(crate) fn distinct_name(name: &str) -> bool {
    let clean =
        !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0']) && !name.starts_with('.') && !name.ends_with(['.', ' ']);
    clean && name.trim() == name && name.chars().count() >= 3 && !SHARED_NAMES.contains(&&*name.to_lowercase())
}

/// Tempat data aplikasi yang benar-benar ada saat ini.
fn leftovers(tree: &Tree, home: &Path, app: &App) -> Vec<Leftover> {
    places(home, app)
        .into_iter()
        .filter_map(|p| {
            let meta = os::meta(&p.path).ok().filter(|m| !m.is_link)?;
            let node = tree.find(&p.path);
            // Berkas kecil tidak ada di pohon, jadi keterangannya diambil langsung dari disk.
            let size = node.map_or(if meta.is_dir { 0 } else { meta.len }, |n| tree.node(n).reclaimable());
            let target = Target { path: p.path, inode: meta.inode, is_dir: meta.is_dir, size, mtime: meta.mtime };
            Some(Leftover { node, target, kind: p.kind, sure: p.sure })
        })
        .collect()
}

/// Memindahkan satu tempat data milik `app`. Alamatnya dihitung ulang dari identitas aplikasinya,
/// jadi alamat lain tidak mungkin lolos walaupun tampilan keliru.
pub fn move_leftover(guard: &Guard, bin: &dyn Bin, running: &Apps, app: &App, others: &[App], target: &Target) -> Result<Moved, Failure> {
    let refuse = |r| Err(Failure::Refused(r));
    if !places(guard.home(), app).iter().any(|p| p.path == target.path) {
        return refuse(Refusal::AppData);
    }
    if let Some(name) = is_running(running, app) {
        return refuse(Refusal::InUse(name));
    }
    if still_installed(app) {
        return Err(Failure::System("aplikasinya masih terpasang".into()));
    }
    // Dua salinan aplikasi yang sama memakai data yang sama.
    let shared =
        others.iter().any(|o| o.path != app.path && (o.id == app.id || o.name.eq_ignore_ascii_case(&app.name)) && still_installed(o));
    if shared {
        return refuse(Refusal::SharedData);
    }
    guard.check_leftover(target).map_err(Failure::Refused)?;
    let trashed = bin.put(&target.path).map_err(|e| Failure::System(e.to_string()))?;
    Ok(Moved { target: target.clone(), trashed })
}
