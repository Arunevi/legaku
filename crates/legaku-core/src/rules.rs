//! Aturan rekomendasi: apa yang disarankan, seberapa aman, dan alasannya dalam bahasa sehari-hari.
//!
//! Aturan hanya mengusulkan. Semua usulan tetap disaring [`Guard`] di sini, lalu diperiksa sekali
//! lagi tepat sebelum dipindahkan.

use crate::fmt;
use crate::guard::{APP_CACHE_NAMES, Guard, Target};
use crate::system::Apps;
use crate::tree::{BIG_FILE, NodeId, ROOT, Tree, flag, marker};
use std::collections::HashMap;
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
    app_caches(&mut out, home);
    dev_caches(&mut out, home);
    logs(&mut out, home);
    xcode(&mut out, home);
    ai_models(&mut out, home);
    guides(&mut out, home);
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
        path.split('/').try_fold(from, |at, part| self.cx.tree.child(at, OsStr::new(part)))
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
            why: draft.why.to_owned(),
            effect: draft.effect,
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
            title: title.into(),
            summary: summary.into(),
            why: why.into(),
            effect: String::new(),
            steps: steps.iter().map(|s| s.to_string()).collect(),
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

/// (nama folder, nama aplikasi, bundle ID)
const KNOWN_APPS: &[(&str, &str, &str)] = &[
    ("Google", "Google Chrome", "com.google.Chrome"),
    ("com.google.Chrome", "Google Chrome", "com.google.Chrome"),
    ("Firefox", "Firefox", "org.mozilla.firefox"),
    ("BraveSoftware", "Brave", "com.brave.Browser"),
    ("Microsoft Edge", "Microsoft Edge", "com.microsoft.edgemac"),
    ("Code", "Visual Studio Code", "com.microsoft.VSCode"),
    ("com.microsoft.VSCode", "Visual Studio Code", "com.microsoft.VSCode"),
    ("com.microsoft.VSCode.ShipIt", "Visual Studio Code", "com.microsoft.VSCode"),
    ("Slack", "Slack", "com.tinyspeck.slackmacgap"),
    ("com.tinyspeck.slackmacgap", "Slack", "com.tinyspeck.slackmacgap"),
    ("discord", "Discord", "com.hnc.Discord"),
    ("com.hnc.Discord", "Discord", "com.hnc.Discord"),
    ("com.spotify.client", "Spotify", "com.spotify.client"),
    ("com.apple.dt.Xcode", "Xcode", "com.apple.dt.Xcode"),
    ("JetBrains", "JetBrains", "com.jetbrains."),
    ("us.zoom.xos", "Zoom", "us.zoom.xos"),
    ("Figma", "Figma", "com.figma.Desktop"),
    ("Notion", "Notion", "notion.id"),
];

/// Folder di `Library/Caches` yang punya aturan sendiri di bawah.
const DEV_IN_CACHES: &[(&str, &str, &str)] = &[
    ("Homebrew", "Unduhan Homebrew", "brew"),
    ("pip", "Cache pip (Python)", "pip"),
    ("go-build", "Cache Go", "go"),
    ("Yarn", "Cache Yarn", "yarn"),
    ("pnpm", "Cache pnpm", "pnpm"),
    ("CocoaPods", "Cache CocoaPods", "pod"),
    ("org.swift.swiftpm", "Cache Swift Package Manager", "Xcode"),
    ("ms-playwright", "Browser untuk Playwright", "Playwright"),
    ("electron", "Unduhan Electron", "Electron"),
    ("typescript", "Cache TypeScript", "editor kodenya"),
    ("node-gyp", "Cache node-gyp", "npm"),
];

fn app_caches(out: &mut Builder, home: NodeId) {
    let tree = out.cx.tree;
    // Satu aplikasi bisa punya cache di beberapa tempat; semuanya jadi satu baris.
    let mut by_app: HashMap<(String, String), Vec<NodeId>> = HashMap::new();
    let mut add = |out: &Builder, folder: &str, node: NodeId| {
        let (title, owner) = match KNOWN_APPS.iter().find(|a| a.0.eq_ignore_ascii_case(folder)) {
            Some((_, title, owner)) => (title.to_string(), owner.to_string()),
            None => {
                let base = folder.strip_suffix(".ShipIt").unwrap_or(folder);
                ((out.cx.installed_name)(base).unwrap_or_else(|| readable(base)), base.to_owned())
            }
        };
        by_app.entry((title, owner)).or_default().push(node);
    };

    if let Some(caches) = out.at(home, "Library/Caches") {
        for &c in tree.children(caches) {
            let name = out.name(c);
            // Cache milik macOS dibiarkan: sebagian dipakai layanan yang selalu berjalan.
            let system =
                name.starts_with("com.apple.") && name != "com.apple.dt.Xcode" || !name.contains('.') && SYSTEM_CACHES.contains(&&*name);
            if tree.node(c).is_dir() && !system && !DEV_IN_CACHES.iter().any(|d| d.0 == name) && name != "com.arunevi.legaku" {
                add(out, &name, c);
            }
        }
    }
    if let Some(containers) = out.at(home, "Library/Containers") {
        for &c in tree.children(containers) {
            let name = out.name(c);
            if name.starts_with("com.apple.") {
                continue;
            }
            if let Some(caches) = out.at(c, "Data/Library/Caches") {
                for &inner in tree.children(caches) {
                    add(out, &name, inner);
                }
            }
        }
    }
    if let Some(support) = out.at(home, "Library/Application Support") {
        for &app in tree.children(support) {
            if out.name(app).starts_with("com.apple.") {
                continue;
            }
            for &c in tree.children(app) {
                if APP_CACHE_NAMES.iter().any(|n| tree.name(c) == *n) {
                    add(out, &out.name(app), c);
                }
            }
        }
    }

    for ((title, owner), nodes) in by_app {
        out.add(
            Draft {
                category: Category::AppCache,
                level: Level::Safe,
                title: format!("Cache {title}"),
                summary: "Berkas sementara, dibuat ulang otomatis".into(),
                why: "Cache adalah salinan sementara supaya aplikasi terasa cepat, misalnya gambar dari internet. Datamu, akun, dan pengaturannya tidak ada di sini.",
                effect: format!("{title} mungkin sedikit lebih lambat saat pertama dibuka, lalu normal lagi. Cache-nya akan terisi lagi seiring dipakai."),
                owner: Some(owner),
            },
            nodes,
        );
    }
}

const SYSTEM_CACHES: &[&str] =
    &["CloudKit", "FamilyCircle", "GeoServices", "PassKit", "familycircled", "askpermissiond", "GameKit", "Metadata"];

/// "com.contoh.AplikasiKu" menjadi "AplikasiKu".
fn readable(folder: &str) -> String {
    let parts: Vec<&str> = folder.split('.').collect();
    let name = if parts.len() >= 3 { parts[parts.len() - 1] } else { folder };
    let mut chars = name.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_else(|| folder.to_owned())
}

fn dev_caches(out: &mut Builder, home: NodeId) {
    let tree = out.cx.tree;
    let add = |out: &mut Builder, title: &str, tool: &str, node: Option<NodeId>| {
        out.add(
            Draft {
                category: Category::DevCache,
                level: Level::Safe,
                title: title.into(),
                summary: "Unduhan pembantu untuk koding, bisa diunduh lagi".into(),
                why: "Ini paket dan hasil unduhan yang disimpan supaya tidak perlu diunduh dua kali. Kode proyekmu tidak ada di sini.",
                effect: format!("Pemakaian {tool} berikutnya butuh internet dan sedikit lebih lama karena mengunduh ulang."),
                owner: None,
            },
            node,
        );
    };
    for (folder, title, tool) in DEV_IN_CACHES {
        let node = out.at(home, &format!("Library/Caches/{folder}"));
        add(out, title, tool, node);
    }
    for (path, title, tool) in [
        (".npm/_cacache", "Cache npm", "npm"),
        (".gradle/caches", "Cache Gradle", "Gradle"),
        (".cargo/registry/cache", "Unduhan Cargo (Rust)", "Cargo"),
        (".cargo/registry/src", "Sumber paket Cargo (Rust)", "Cargo"),
        (".yarn/berry", "Cache Yarn Berry", "yarn"),
        (".bun/install/cache", "Cache Bun", "bun"),
        (".cocoapods/repos", "Daftar paket CocoaPods", "pod"),
    ] {
        let node = out.at(home, path);
        add(out, title, tool, node);
    }

    if let Some(cache) = out.at(home, ".cache") {
        for &c in tree.children(cache) {
            let name = out.name(c);
            if ["pip", "uv", "yarn", "node", "go-build", "pre-commit", "electron", "puppeteer", "ms-playwright", "deno", "typescript"]
                .contains(&&*name)
            {
                add(out, &format!("Cache {name}"), &name, Some(c));
            } else if !["huggingface", "whisper", "lm-studio", "torch"].contains(&&*name) {
                out.add(
                    Draft {
                        category: Category::DevCache,
                        level: Level::Review,
                        title: format!("Cache {name}"),
                        summary: "Berkas sementara dari alat yang belum dikenal Legaku".into(),
                        why: "Letaknya di folder cache, jadi seharusnya bisa dibuat ulang. Legaku belum mengenal alat ini, jadi keputusannya di kamu.",
                        effect: "Alatnya mungkin perlu mengunduh atau menghitung ulang.".into(),
                        owner: None,
                    },
                    [c],
                );
            }
        }
    }
    let maven = out.at(home, ".m2/repository");
    out.add(
        Draft {
            category: Category::DevCache,
            level: Level::Review,
            title: "Paket Maven (Java)".into(),
            summary: "Bisa diunduh lagi, kecuali paket buatan sendiri".into(),
            why: "Kebanyakan isinya unduhan. Tetapi kalau kamu pernah memasang paket buatan sendiri di sini, paket itu tidak bisa diunduh lagi.",
            effect: "Proyek Java perlu internet untuk mengunduh ulang paketnya.".into(),
            owner: None,
        },
        maven,
    );
}

fn logs(out: &mut Builder, home: NodeId) {
    let Some(logs) = out.at(home, "Library/Logs") else { return };
    let nodes = out.cx.tree.children(logs).to_vec();
    out.add(
        Draft {
            category: Category::Log,
            level: Level::Safe,
            title: "Catatan aplikasi (log)".into(),
            summary: "Catatan teknis yang jarang dibuka".into(),
            why: "Aplikasi menulis catatan kerja di sini, biasanya hanya berguna saat mencari penyebab error.",
            effect: "Tidak ada yang berubah saat aplikasi dipakai. Kalau kamu sedang melaporkan error ke pembuat aplikasi, simpan dulu."
                .into(),
            owner: None,
        },
        nodes,
    );
}

fn xcode(out: &mut Builder, home: NodeId) {
    let tree = out.cx.tree;
    let all = |out: &Builder, path: &str| out.at(home, path).map(|n| tree.children(n).to_vec()).unwrap_or_default();

    let nodes = all(out, "Library/Developer/Xcode/DerivedData");
    out.add(
        Draft {
            category: Category::Xcode,
            level: Level::Safe,
            title: "Hasil build Xcode".into(),
            summary: "Dibuat ulang setiap kali proyek di-build".into(),
            why: "Folder DerivedData berisi hasil sementara dari setiap proyek yang pernah kamu buka di Xcode, termasuk yang sudah lama tidak dipakai.",
            effect: "Build pertama tiap proyek akan lebih lama. Kode proyekmu tidak tersentuh.".into(),
            owner: Some("com.apple.dt.Xcode".into()),
        },
        nodes,
    );
    let nodes = all(out, "Library/Developer/CoreSimulator/Caches");
    out.add(
        Draft {
            category: Category::Xcode,
            level: Level::Safe,
            title: "Cache Simulator iPhone".into(),
            summary: "Berkas sementara, dibuat ulang otomatis".into(),
            why: "Simulator menyimpan salinan sementara di sini supaya cepat dinyalakan.",
            effect: "Simulator pertama kali dinyalakan akan lebih lama.".into(),
            owner: Some("com.apple.iphonesimulator".into()),
        },
        nodes,
    );
    for system in ["iOS", "watchOS", "tvOS"] {
        for node in all(out, &format!("Library/Developer/Xcode/{system} DeviceSupport")) {
            let name = out.name(node);
            out.add(
                Draft {
                    category: Category::Xcode,
                    level: Level::Review,
                    title: format!("Dukungan perangkat {system} {name}"),
                    summary: "Dipakai saat menguji aplikasi di perangkat dengan versi ini".into(),
                    why: "Xcode menyalin ini dari iPhone, iPad, atau jam yang pernah disambungkan. Versi lama biasanya sudah tidak dipakai lagi.",
                    effect: "Kalau perangkat dengan versi itu disambungkan lagi, Xcode menyalinnya ulang. Laporan crash dari versi itu lebih sulit dibaca sampai disalin lagi.".into(),
                    owner: Some("com.apple.dt.Xcode".into()),
                },
                [node],
            );
        }
    }
    let nodes = all(out, "Library/Developer/Xcode/Archives");
    for node in nodes {
        out.add(
            Draft {
                category: Category::Xcode,
                level: Level::Review,
                title: format!("Arsip aplikasi Xcode, {}", out.name(node)),
                summary: "Simpan kalau aplikasinya pernah dirilis".into(),
                why: "Ini salinan aplikasi yang pernah kamu arsipkan. Untuk aplikasi yang sudah dirilis, arsip ini dibutuhkan untuk membaca laporan crash dan tidak bisa dibuat ulang persis sama.",
                effect: "Laporan crash dari versi itu tidak bisa lagi dibaca dengan jelas.".into(),
                owner: Some("com.apple.dt.Xcode".into()),
            },
            [node],
        );
    }
}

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
        why: "Model AI yang pernah diunduh untuk dijalankan di Mac ini. Hapus kalau sudah tidak dipakai.",
        effect: "Kalau dibutuhkan lagi, modelnya harus diunduh ulang.".into(),
        owner: None,
    }
}

fn guides(out: &mut Builder, home: NodeId) {
    let node = out.at(home, ".Trash");
    out.guide(
        Category::Trash,
        "Tong Sampah",
        "Isinya masih memakan ruang sampai dikosongkan",
        "Berkas yang sudah kamu buang tetap ada di disk sampai Tong Sampah dikosongkan. Legaku tidak pernah mengosongkannya sendiri, supaya kamu selalu punya kesempatan terakhir.",
        &["Buka Tong Sampah dan lihat sekali lagi isinya.", "Klik Kosongkan (Empty) di kanan atas jendelanya."],
        node,
    );
    let node = out.at(home, "Library/Containers/com.docker.docker/Data/vms");
    out.guide(
        Category::Docker,
        "Data Docker",
        "Image, container, dan volume dalam satu berkas besar",
        "Docker menyimpan semuanya di satu berkas. Kalau berkas itu dihapus langsung, semua database dan volume di dalamnya ikut hilang, jadi bersihkan lewat Docker.",
        &["Buka Docker Desktop, lalu menu Images dan Volumes.", "Hapus yang sudah tidak dipakai.", "Atau di Terminal jalankan: docker system prune"],
        node,
    );
    let node = out.at(home, "Library/Developer/CoreSimulator/Devices");
    out.guide(
        Category::Xcode,
        "Simulator iPhone dan iPad",
        "Perangkat tiruan untuk menguji aplikasi",
        "Setiap simulator punya datanya sendiri. Xcode mencatat daftarnya, jadi hapus lewat Xcode supaya daftarnya tetap benar.",
        &[
            "Buka Xcode, menu Window, lalu Devices and Simulators.",
            "Klik kanan simulator yang tidak dipakai, lalu Delete.",
            "Untuk semua yang versinya sudah usang, di Terminal jalankan: xcrun simctl delete unavailable",
        ],
        node,
    );
    let node = out.at(home, "Library/Application Support/MobileSync/Backup");
    out.guide(
        Category::Backup,
        "Cadangan iPhone dan iPad",
        "Cadangan lama yang tersimpan di Mac",
        "Ini cadangan lengkap perangkatmu. Pastikan ada cadangan lain, misalnya di iCloud, sebelum menghapus yang lama.",
        &[
            "Sambungkan iPhone, buka Finder, lalu pilih iPhone di sisi kiri.",
            "Klik Kelola Cadangan (Manage Backups).",
            "Pilih cadangan yang lama, lalu hapus.",
        ],
        node,
    );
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

/// Berkas video, arsip, dan sejenisnya, dengan sebutan yang dikenal pengguna.
fn kind_of(name: &str) -> &'static str {
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match &*ext {
        "mp4" | "mov" | "mkv" | "avi" | "m4v" | "webm" => "Video",
        "zip" | "rar" | "7z" | "gz" | "tar" | "xz" | "tgz" | "zst" => "Arsip",
        "dmg" | "iso" | "img" | "pkg" | "xip" | "ipsw" => "Berkas pemasang",
        "sql" | "bak" | "dump" => "Cadangan data",
        "gguf" | "safetensors" | "ckpt" => "Model AI",
        "vmdk" | "qcow2" | "vdi" | "hdd" => "Mesin virtual",
        "wav" | "flac" | "aiff" | "mp3" | "m4a" => "Audio",
        "psd" | "ai" | "tif" | "tiff" | "raw" | "dng" => "Gambar",
        "pdf" => "PDF",
        _ => "Berkas",
    }
}

fn is_installer(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".dmg", ".pkg", ".xip", ".iso", ".ipsw", ".mpkg"].iter().any(|e| name.ends_with(e))
}

/// Folder buatan alat koding yang bisa dibuat ulang, dikenali dari berkas penanda di sebelahnya.
/// (nama folder, penanda di folder induk, penanda di dalamnya, cara membuat ulang)
const BUILD_FOLDERS: &[(&str, u8, u8, &str)] = &[
    ("node_modules", marker::PACKAGE_JSON, 0, "npm install (atau yarn, pnpm)"),
    ("target", marker::CARGO_TOML, 0, "cargo build"),
    ("Pods", marker::PODFILE, 0, "pod install"),
    (".venv", 0, marker::PYVENV, "membuat ulang lingkungan Python-nya"),
    ("venv", 0, marker::PYVENV, "membuat ulang lingkungan Python-nya"),
    (".next", marker::PACKAGE_JSON, 0, "menjalankan build lagi"),
    ("build", marker::GRADLE, 0, "gradle build"),
    ("vendor", marker::COMPOSER, 0, "composer install"),
];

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
            !name.starts_with(b".") && !name.eq_ignore_ascii_case(b"Library") && !name.eq_ignore_ascii_case(b"Applications")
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

        let parent = tree.node(n.parent);
        let build =
            BUILD_FOLDERS.iter().find(|b| name == b.0 && (b.1 == 0 || parent.markers & b.1 != 0) && (b.2 == 0 || n.markers & b.2 != 0));
        if let Some((folder, _, _, again)) = build {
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
        if Path::new(&name).extension().is_some_and(|e| {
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
        }) {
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
