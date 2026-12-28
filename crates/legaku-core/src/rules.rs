//! Aturan rekomendasi: apa yang disarankan, seberapa aman, dan alasannya dalam bahasa sehari-hari.
//!
//! Aturan hanya mengusulkan. Semua usulan tetap disaring [`Guard`] di sini, lalu diperiksa sekali
//! lagi tepat sebelum dipindahkan.

#[cfg_attr(windows, path = "rules/windows.rs")]
#[cfg_attr(not(windows), path = "rules/mac.rs")]
mod system;

use crate::fmt;
use crate::guard::{Guard, Target};
use crate::system::Apps;
use crate::tree::{BIG_FILE, NodeId, ROOT, Tree, flag, marker};
use crate::words;
use std::ffi::OsStr;
use std::path::Path;

const MB: u64 = 1_000_000;
const DAY: i64 = 86_400;

/// Usulan yang lebih kecil dari ini hanya menambah panjang daftar.
const MIN_SAFE: u64 = 10 * MB;
const MIN_REVIEW: u64 = 50 * MB;
const MIN_BIG_FILE: u64 = 250 * MB;
const MAX_BIG_FILES: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Dibuat ulang sendiri oleh aplikasinya. Boleh dipilih otomatis.
    Safe,
    /// Mungkin masih dipakai. Pengguna yang memutuskan, tidak pernah dipilih otomatis.
    Review,
    /// Besar, tetapi harus diurus lewat aplikasinya. Legaku hanya memberi petunjuk.
    Guide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    AppCache,
    DevCache,
    Log,
    Installer,
    BigFile,
    Project,
    Xcode,
    AiModel,
    Backup,
    Docker,
    Photos,
    Trash,
}

#[derive(Clone, Debug)]
pub struct Suggestion {
    /// Tetap sama antar-pemindaian untuk tempat yang sama.
    pub id: String,
    pub category: Category,
    pub level: Level,
    pub title: String,
    /// Satu kalimat pendek di bawah judul.
    pub summary: String,
    /// Apa isinya dan kenapa disarankan.
    pub why: String,
    /// Apa yang terjadi setelah dihapus.
    pub effect: String,
    /// Langkah untuk [`Level::Guide`].
    pub steps: Vec<String>,
    pub targets: Vec<Target>,
    pub nodes: Vec<NodeId>,
    /// Perkiraan ruang yang lega, dihitung hati-hati.
    pub size: u64,
    /// Sebagian isinya dipakai bersama berkas lain.
    pub shares_space: bool,
    pub mtime: i64,
    /// Aplikasi pemiliknya, diperiksa lagi sebelum dipindahkan.
    pub owner: Option<String>,
    /// Nama aplikasi pemilik kalau sedang terbuka saat dipindai.
    pub running: Option<String>,
}

impl Suggestion {
    /// Yang boleh langsung tercentang saat layar dibuka.
    pub fn preselected(&self) -> bool {
        self.level == Level::Safe && self.running.is_none() && !self.targets.is_empty()
    }
}

pub struct Context<'a> {
    pub tree: &'a Tree,
    pub guard: &'a Guard,
    pub apps: &'a Apps,
    pub now: i64,
    /// Nama aplikasi terpasang untuk sebuah bundle ID.
    pub installed_name: &'a dyn Fn(&str) -> Option<String>,
}

/// Bahan satu usulan sebelum disaring.
struct Draft {
    category: Category,
    level: Level,
    title: String,
    summary: String,
    why: &'static str,
    effect: String,
    owner: Option<String>,
}

pub fn suggest(cx: &Context) -> Vec<Suggestion> {
    let mut out = Builder { cx, found: Vec::new() };
    let Some(home) = cx.tree.find(cx.guard.home()) else {
        return Vec::new();
    };
    system::collect(&mut out, home);
    personal_files(&mut out, home);

    let mut found = out.found;
    found.sort_by(|a, b| a.level.cmp(&b.level).then(b.size.cmp(&a.size)).then(a.id.cmp(&b.id)));
    found
}

struct Builder<'a, 'b> {
    cx: &'a Context<'b>,
    found: Vec<Suggestion>,
}

impl Builder<'_, '_> {
    fn at(&self, from: NodeId, path: &str) -> Option<NodeId> {
        path.split('/').try_fold(from, |at, part| self.cx.tree.child_like(at, OsStr::new(part)))
    }

    fn name(&self, id: NodeId) -> String {
        self.cx.tree.name(id).to_string_lossy().into_owned()
    }

    /// Menyaring tempat yang tidak boleh disentuh, lalu menyimpan usulannya kalau cukup besar.
    fn add(&mut self, draft: Draft, nodes: impl IntoIterator<Item = NodeId>) {
        let tree = self.cx.tree;
        let nodes: Vec<NodeId> = nodes
            .into_iter()
            .filter(|&n| tree.node(n).size > 0 && !tree.node(n).has(flag::REMOVED) && self.cx.guard.check_tree(tree, n).is_ok())
            .collect();
        let targets: Vec<Target> = nodes.iter().map(|&n| Target::from_tree(tree, n)).collect();
        let size: u64 = targets.iter().map(|t| t.size).sum();
        let min = if draft.level == Level::Safe { MIN_SAFE } else { MIN_REVIEW };
        if size < min {
            return;
        }
        let shared: u64 = nodes.iter().map(|&n| tree.node(n).shared).sum();
        self.found.push(Suggestion {
            id: format!("{:?}:{}", draft.category, targets[0].path.display()),
            category: draft.category,
            level: draft.level,
            title: draft.title,
            summary: draft.summary,
            why: words::fill(draft.why),
            effect: words::fill(&draft.effect),
            steps: Vec::new(),
            mtime: nodes.iter().map(|&n| tree.node(n).mtime).max().unwrap_or(0),
            running: draft.owner.as_deref().and_then(|o| self.cx.apps.running(o)),
            owner: draft.owner,
            shares_space: shared * 20 > size,
            size,
            targets,
            nodes,
        });
    }

    fn guide(&mut self, category: Category, title: &str, summary: &str, why: &str, steps: &[&str], node: Option<NodeId>) {
        let Some(node) = node else { return };
        let n = self.cx.tree.node(node);
        if n.size < 500 * MB && category != Category::Trash || n.size < MIN_REVIEW {
            return;
        }
        self.found.push(Suggestion {
            id: format!("{category:?}:{}", self.cx.tree.path(node).display()),
            category,
            level: Level::Guide,
            title: words::fill(title),
            summary: words::fill(summary),
            why: words::fill(why),
            effect: String::new(),
            steps: steps.iter().map(|s| words::fill(s)).collect(),
            targets: Vec::new(),
            nodes: vec![node],
            size: n.size,
            shares_space: false,
            mtime: n.mtime,
            owner: None,
            running: None,
        });
    }
}

/// Cache biasa milik satu aplikasi.
fn cache_draft(title: &str, owner: Option<String>) -> Draft {
    Draft {
        category: Category::AppCache,
        level: Level::Safe,
        title: format!("Cache {title}"),
        summary: "Berkas sementara, dibuat ulang otomatis".into(),
        why: "Cache adalah salinan sementara supaya aplikasi terasa cepat, misalnya gambar dari internet. Datamu, akun, dan pengaturannya tidak ada di sini.",
        effect: format!(
            "{title} mungkin sedikit lebih lambat saat pertama dibuka, lalu normal lagi. Cache-nya akan terisi lagi seiring dipakai."
        ),
        owner,
    }
}

/// Unduhan alat koding yang bisa diunduh lagi.
fn dev_draft(title: &str, tool: &str) -> Draft {
    Draft {
        category: Category::DevCache,
        level: Level::Safe,
        title: title.into(),
        summary: "Unduhan pembantu untuk koding, bisa diunduh lagi".into(),
        why: "Ini paket dan hasil unduhan yang disimpan supaya tidak perlu diunduh dua kali. Kode proyekmu tidak ada di sini.",
        effect: format!("Pemakaian {tool} berikutnya butuh internet dan sedikit lebih lama karena mengunduh ulang."),
        owner: None,
    }
}

fn maven_draft() -> Draft {
    Draft {
        category: Category::DevCache,
        level: Level::Review,
        title: "Paket Maven (Java)".into(),
        summary: "Bisa diunduh lagi, kecuali paket buatan sendiri".into(),
        why: "Kebanyakan isinya unduhan. Tetapi kalau kamu pernah memasang paket buatan sendiri di sini, paket itu tidak bisa diunduh lagi.",
        effect: "Proyek Java perlu internet untuk mengunduh ulang paketnya.".into(),
        owner: None,
    }
}

fn ollama_guide(out: &mut Builder, home: NodeId) {
    let node = out.at(home, ".ollama/models");
    out.guide(
        Category::AiModel,
        "Model AI Ollama",
        "Hapus per model lewat Ollama",
        "Beberapa model bisa memakai potongan berkas yang sama, jadi hapus lewat Ollama supaya model lain tidak rusak.",
        &["Di Terminal jalankan: ollama list", "Pilih yang sudah tidak dipakai, lalu jalankan: ollama rm nama-model"],
        node,
    );
}

/// Model AI yang letaknya sama di semua sistem.
fn ai_models(out: &mut Builder, home: NodeId) {
    let tree = out.cx.tree;
    for (path, app) in [
        (".cache/huggingface", "Hugging Face"),
        (".cache/whisper", "Whisper"),
        (".cache/torch", "PyTorch"),
        (".cache/lm-studio", "LM Studio"),
    ] {
        let node = out.at(home, path);
        out.add(ai_draft(format!("Model AI {app}")), node);
    }
    if let Some(models) = out.at(home, ".lmstudio/models") {
        for &maker in tree.children(models) {
            for &model in tree.children(maker) {
                let name = out.name(model);
                out.add(ai_draft(format!("Model AI {name}")), [model]);
            }
        }
    }
}

fn ai_draft(title: String) -> Draft {
    Draft {
        category: Category::AiModel,
        level: Level::Review,
        title,
        summary: "Bisa diunduh lagi, tetapi ukurannya besar".into(),
        why: "Model AI yang pernah diunduh untuk dijalankan di {komputer} ini. Hapus kalau sudah tidak dipakai.",
        effect: "Kalau dibutuhkan lagi, modelnya harus diunduh ulang.".into(),
        owner: None,
    }
}

/// Berkas video, arsip, dan sejenisnya, dengan sebutan yang dikenal pengguna.
fn kind_of(name: &str) -> &'static str {
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match &*ext {
        "mp4" | "mov" | "mkv" | "avi" | "m4v" | "webm" => "Video",
        "zip" | "rar" | "7z" | "gz" | "tar" | "xz" | "tgz" | "zst" => "Arsip",
        "dmg" | "iso" | "img" | "pkg" | "xip" | "ipsw" | "exe" | "msi" | "msix" => "Berkas pemasang",
        "sql" | "bak" | "dump" => "Cadangan data",
        "gguf" | "safetensors" | "ckpt" => "Model AI",
        "vmdk" | "qcow2" | "vdi" | "vhd" | "vhdx" | "hdd" => "Mesin virtual",
        "wav" | "flac" | "aiff" | "mp3" | "m4a" => "Audio",
        "psd" | "ai" | "tif" | "tiff" | "raw" | "dng" => "Gambar",
        "pdf" => "PDF",
        _ => "Berkas",
    }
}

fn is_installer(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let kinds: &[&str] = if cfg!(windows) {
        &[".exe", ".msi", ".msix", ".msixbundle", ".appx", ".appxbundle", ".iso"]
    } else {
        &[".dmg", ".pkg", ".xip", ".iso", ".ipsw", ".mpkg"]
    };
    kinds.iter().any(|e| name.ends_with(e))
}

/// Folder buatan alat koding yang bisa dibuat ulang, dikenali dari berkas penanda di sebelahnya.
/// (nama folder, penanda di folder induk, penanda di dalamnya, cara membuat ulang)
pub(crate) const BUILD_FOLDERS: &[(&str, u8, u8, &str)] = &[
    ("node_modules", marker::PACKAGE_JSON, 0, "npm install (atau yarn, pnpm)"),
    ("target", marker::CARGO_TOML, 0, "cargo build"),
    ("Pods", marker::PODFILE, 0, "pod install"),
    (".venv", 0, marker::PYVENV, "membuat ulang lingkungan Python-nya"),
    ("venv", 0, marker::PYVENV, "membuat ulang lingkungan Python-nya"),
    (".next", marker::PACKAGE_JSON, 0, "menjalankan build lagi"),
    ("build", marker::GRADLE, 0, "gradle build"),
    ("vendor", marker::COMPOSER, 0, "composer install"),
];

/// Folder ini hasil alat koding yang bisa dibuat ulang: (nama, cara membuat ulang).
pub(crate) fn build_folder(tree: &Tree, id: NodeId) -> Option<(&'static str, &'static str)> {
    let n = tree.node(id);
    let parent = tree.node(n.parent).markers;
    BUILD_FOLDERS
        .iter()
        .find(|b| tree.name(id) == b.0 && (b.1 == 0 || parent & b.1 != 0) && (b.2 == 0 || n.markers & b.2 != 0))
        .map(|b| (b.0, b.3))
}

/// Folder yang bagi pengguna terlihat sebagai satu barang.
pub(crate) fn is_package(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| {
        [
            "app",
            "photoslibrary",
            "photolibrary",
            "musiclibrary",
            "tvlibrary",
            "imovielibrary",
            "fcpbundle",
            "sparsebundle",
            "utm",
            "pvm",
            "vmwarevm",
            "xcarchive",
        ]
        .iter()
        .any(|p| e.eq_ignore_ascii_case(p))
    })
}

/// Berkas pribadi: pemasang lama, hasil build proyek, dan berkas besar yang lama tidak disentuh.
fn personal_files(out: &mut Builder, home: NodeId) {
    let tree = out.cx.tree;
    let now = out.cx.now;
    let mut big = Vec::new();
    // (simpul, induk, apakah di dalam Downloads)
    let mut stack: Vec<(NodeId, bool)> = tree
        .children(home)
        .iter()
        .filter(|&&c| {
            let name = tree.name(c).as_encoded_bytes();
            let skip = if cfg!(windows) { ["AppData", "Application Data"] } else { ["Library", "Applications"] };
            !name.starts_with(b".") && !skip.iter().any(|s| name.eq_ignore_ascii_case(s.as_bytes()))
        })
        .map(|&c| (c, tree.name(c).eq_ignore_ascii_case("Downloads")))
        .collect();

    while let Some((id, in_downloads)) = stack.pop() {
        let n = tree.node(id);
        if n.has(flag::CLOUD | flag::MOUNT | flag::REMOVED) || n.size < MIN_REVIEW {
            continue;
        }
        let name = out.name(id);
        if !n.is_dir() {
            let age = now - n.mtime;
            if is_installer(&name) && in_downloads && age > 14 * DAY {
                out.add(
                    Draft {
                        category: Category::Installer,
                        level: Level::Review,
                        title: name,
                        summary: format!("Berkas pemasang, diunduh {}", fmt::ago(n.mtime, now)),
                        why: "Setelah aplikasinya terpasang, berkas pemasangnya tidak dibutuhkan lagi.",
                        effect: "Aplikasi yang sudah terpasang tetap jalan. Kalau perlu memasang ulang, unduh lagi dari situsnya.".into(),
                        owner: None,
                    },
                    [id],
                );
            } else if n.size >= MIN_BIG_FILE && age > 90 * DAY {
                big.push(id);
            }
            continue;
        }

        if let Some((folder, again)) = build_folder(tree, id) {
            let project = out.name(n.parent);
            let quiet = project_age(tree, n.parent, id, now);
            out.add(
                Draft {
                    category: Category::Project,
                    level: Level::Review,
                    title: format!("{folder} di {project}"),
                    summary: match quiet {
                        Some(days) if days >= 30 => format!("Proyeknya terakhir diubah {}", fmt::ago(now - days * DAY, now)),
                        _ => "Proyeknya masih baru dipakai".into(),
                    },
                    why: "Folder ini dibuat oleh alat koding, bukan ditulis olehmu. Untuk proyek yang sudah lama tidak dibuka, biasanya hanya memenuhi disk.",
                    effect: format!("Kalau proyeknya dibuka lagi, jalankan {again} dulu."),
                    owner: None,
                },
                [id],
            );
            continue;
        }
        // Paket seperti perpustakaan foto atau aplikasi tidak dibongkar.
        if is_package(&name) {
            if name.to_ascii_lowercase().ends_with(".photoslibrary") {
                out.guide(
                    Category::Photos,
                    "Perpustakaan Foto",
                    "Foto dan videomu di aplikasi Foto",
                    "Ini koleksi fotomu, jadi Legaku tidak pernah menyentuhnya. macOS bisa menyimpan versi kecilnya saja di Mac kalau fotomu sudah ada di iCloud.",
                    &["Buka aplikasi Foto (Photos), lalu Pengaturan (Settings), tab iCloud.", "Pilih Optimalkan Penyimpanan Mac (Optimize Mac Storage).", "Untuk membuang video besar, hapus dari dalam aplikasi Foto."],
                    Some(id),
                );
            }
            continue;
        }
        if name.starts_with('.') {
            continue;
        }
        stack.extend(tree.children(id).iter().map(|&c| (c, in_downloads)));
    }

    big.sort_by_key(|&id| std::cmp::Reverse(tree.node(id).size));
    for id in big.into_iter().take(MAX_BIG_FILES) {
        let n = tree.node(id);
        let name = out.name(id);
        let folder = if n.parent == ROOT { String::new() } else { format!(" di {}", out.name(n.parent)) };
        out.add(
            Draft {
                category: Category::BigFile,
                level: Level::Review,
                summary: format!("{}{folder}, terakhir diubah {}", kind_of(&name), fmt::ago(n.mtime, now)),
                title: name,
                why: "Berkas besar yang sudah lama tidak diubah. Mungkin masih kamu simpan dengan sengaja, jadi buka dulu sebelum memutuskan.",
                effect: "Berkas ini milikmu dan tidak bisa dibuat ulang. Pastikan ada salinannya kalau masih penting.".into(),
                owner: None,
            },
            [id],
        );
    }
}

/// Berapa hari sejak isi proyek (di luar folder hasil build) terakhir diubah.
fn project_age(tree: &Tree, project: NodeId, skip: NodeId, now: i64) -> Option<i64> {
    let newest = tree
        .children(project)
        .iter()
        .filter(|&&c| c != skip && !BUILD_FOLDERS.iter().any(|b| tree.name(c) == b.0))
        .map(|&c| tree.node(c).mtime)
        .chain([tree.node(project).own_mtime])
        .max()?;
    (newest > 0).then(|| (now - newest).max(0) / DAY)
}

const _: () = assert!(BIG_FILE < MIN_REVIEW);
