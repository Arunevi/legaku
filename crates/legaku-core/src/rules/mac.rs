//! Tempat-tempat yang dikenal di Mac.

use super::*;
use crate::guard::APP_CACHE_NAMES;
use std::collections::HashMap;

pub fn collect(out: &mut Builder, home: NodeId) {
    app_caches(out, home);
    dev_caches(out, home);
    logs(out, home);
    xcode(out, home);
    ai_models(out, home);
    guides(out, home);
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
        out.add(cache_draft(&title, Some(owner)), nodes);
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
        out.add(dev_draft(title, tool), node);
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
    out.add(maven_draft(), maven);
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
    ollama_guide(out, home);
}
