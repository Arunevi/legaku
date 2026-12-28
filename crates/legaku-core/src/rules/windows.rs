//! Tempat-tempat yang dikenal di Windows.

use super::*;
use crate::guard::APP_CACHE_NAMES;
use std::collections::HashMap;

pub fn collect(out: &mut Builder, home: NodeId) {
    app_caches(out, home);
    dev_caches(out, home);
    temporary(out, home);
    logs(out, home);
    graphics(out, home);
    ai_models(out, home);
    guides(out, home);
}

/// (folder data browser, nama, program)
const BROWSERS: &[(&str, &str, &str)] = &[
    ("AppData/Local/Google/Chrome/User Data", "Google Chrome", "chrome"),
    ("AppData/Local/Microsoft/Edge/User Data", "Microsoft Edge", "msedge"),
    ("AppData/Local/BraveSoftware/Brave-Browser/User Data", "Brave", "brave"),
];

/// (nama folder, nama aplikasi, program)
const KNOWN_APPS: &[(&str, &str, &str)] = &[
    ("Code", "Visual Studio Code", "code"),
    ("Slack", "Slack", "slack"),
    ("discord", "Discord", "discord"),
    ("Notion", "Notion", "notion"),
    ("Figma", "Figma", "figma"),
];

fn app_caches(out: &mut Builder, home: NodeId) {
    let tree = out.cx.tree;
    // Satu aplikasi bisa punya cache di beberapa tempat; semuanya jadi satu baris.
    let mut by_app: HashMap<(String, String), Vec<NodeId>> = HashMap::new();

    for (data, title, program) in BROWSERS {
        let Some(data) = out.at(home, data) else { continue };
        for &profile in tree.children(data) {
            for name in ["Cache", "Code Cache", "GPUCache"] {
                if let Some(cache) = out.at(profile, name) {
                    by_app.entry((title.to_string(), program.to_string())).or_default().push(cache);
                }
            }
        }
    }
    if let Some(profiles) = out.at(home, "AppData/Local/Mozilla/Firefox/Profiles") {
        for &profile in tree.children(profiles) {
            if let Some(cache) = out.at(profile, "cache2") {
                by_app.entry(("Firefox".into(), "firefox".into())).or_default().push(cache);
            }
        }
    }
    for folder in ["Storage", "Data"] {
        if let Some(cache) = out.at(home, &format!("AppData/Local/Spotify/{folder}")) {
            by_app.entry(("Spotify".into(), "spotify".into())).or_default().push(cache);
        }
    }
    for data in ["AppData/Roaming", "AppData/Local"] {
        let Some(data) = out.at(home, data) else { continue };
        for &app in tree.children(data) {
            let name = out.name(app);
            // Punya aturan sendiri di bawah, atau milik Windows.
            if ["pip", "uv", "Yarn", "electron", "Microsoft", "Packages", "Temp"].iter().any(|n| name.eq_ignore_ascii_case(n)) {
                continue;
            }
            for &c in tree.children(app) {
                if APP_CACHE_NAMES.iter().any(|n| tree.name(c) == *n) {
                    let (title, program) = match KNOWN_APPS.iter().find(|a| a.0.eq_ignore_ascii_case(&name)) {
                        Some((_, title, program)) => (title.to_string(), program.to_string()),
                        None => (name.clone(), name.clone()),
                    };
                    by_app.entry((title, program)).or_default().push(c);
                }
            }
        }
    }

    for ((title, owner), nodes) in by_app {
        out.add(cache_draft(&title, Some(owner)), nodes);
    }
}

fn dev_caches(out: &mut Builder, home: NodeId) {
    for (path, title, tool) in [
        ("AppData/Local/npm-cache/_cacache", "Cache npm", "npm"),
        ("AppData/Local/pip/Cache", "Cache pip (Python)", "pip"),
        ("AppData/Local/Yarn/Cache", "Cache Yarn", "yarn"),
        ("AppData/Local/pnpm-cache", "Cache pnpm", "pnpm"),
        ("AppData/Local/go-build", "Cache Go", "go"),
        ("AppData/Local/uv/cache", "Cache uv (Python)", "uv"),
        ("AppData/Local/electron/Cache", "Unduhan Electron", "Electron"),
        ("AppData/Local/ms-playwright", "Browser untuk Playwright", "Playwright"),
        ("AppData/Local/NuGet/v3-cache", "Cache NuGet", "NuGet"),
        (".nuget/packages", "Paket NuGet (.NET)", "dotnet"),
        (".gradle/caches", "Cache Gradle", "Gradle"),
        (".cargo/registry/cache", "Unduhan Cargo (Rust)", "Cargo"),
        (".cargo/registry/src", "Sumber paket Cargo (Rust)", "Cargo"),
        (".bun/install/cache", "Cache Bun", "bun"),
    ] {
        let node = out.at(home, path);
        out.add(dev_draft(title, tool), node);
    }
    let maven = out.at(home, ".m2/repository");
    out.add(maven_draft(), maven);
}

fn temporary(out: &mut Builder, home: NodeId) {
    let Some(temp) = out.at(home, "AppData/Local/Temp") else { return };
    let tree = out.cx.tree;
    // Yang masih baru bisa saja sedang dipakai pemasang aplikasi.
    let old: Vec<NodeId> = tree.children(temp).iter().copied().filter(|&c| out.cx.now - tree.node(c).mtime > 7 * DAY).collect();
    out.add(
        Draft {
            category: Category::AppCache,
            level: Level::Safe,
            title: "Berkas sementara Windows".into(),
            summary: "Sisa pemasangan dan pembaruan, lebih dari seminggu".into(),
            why: "Aplikasi menaruh berkas sementara di folder Temp dan sering lupa membersihkannya. Yang disarankan hanya yang sudah lebih dari seminggu tidak berubah.",
            effect: "Tidak ada yang berubah saat aplikasi dipakai. Yang ternyata masih dibuka aplikasi akan dilewati.".into(),
            owner: None,
        },
        old,
    );
}

fn logs(out: &mut Builder, home: NodeId) {
    let tree = out.cx.tree;
    let nodes: Vec<NodeId> = ["AppData/Local/CrashDumps", "AppData/Local/Microsoft/Windows/WER/ReportArchive"]
        .iter()
        .filter_map(|p| out.at(home, p))
        .flat_map(|n| tree.children(n).to_vec())
        .collect();
    out.add(
        Draft {
            category: Category::Log,
            level: Level::Safe,
            title: "Catatan aplikasi yang macet".into(),
            summary: "Dibuat otomatis setiap ada aplikasi yang berhenti sendiri".into(),
            why: "Setiap kali aplikasi macet, Windows menyimpan isi memorinya di sini. Biasanya hanya berguna untuk pembuat aplikasinya.",
            effect: "Tidak ada yang berubah saat aplikasi dipakai. Kalau kamu sedang melaporkan error ke pembuat aplikasi, simpan dulu."
                .into(),
            owner: None,
        },
        nodes,
    );
}

fn graphics(out: &mut Builder, home: NodeId) {
    let tree = out.cx.tree;
    let nodes: Vec<NodeId> = ["AppData/Local/D3DSCache", "AppData/Local/NVIDIA/DXCache", "AppData/Local/NVIDIA/GLCache"]
        .iter()
        .filter_map(|p| out.at(home, p))
        .flat_map(|n| tree.children(n).to_vec())
        .collect();
    out.add(
        Draft {
            category: Category::AppCache,
            level: Level::Safe,
            title: "Cache kartu grafis".into(),
            summary: "Dibuat ulang otomatis oleh game dan aplikasi".into(),
            why: "Kartu grafis menyimpan hasil olahan tampilan supaya game dan aplikasi lebih cepat dibuka.",
            effect: "Game pertama kali dibuka mungkin sedikit tersendat, lalu normal lagi.".into(),
            owner: None,
        },
        nodes,
    );
}

fn guides(out: &mut Builder, home: NodeId) {
    let tree = out.cx.tree;
    let node = out.at(ROOT, "$Recycle.Bin");
    out.guide(
        Category::Trash,
        "Recycle Bin",
        "Isinya masih memakan ruang sampai dikosongkan",
        "Berkas yang sudah kamu buang tetap ada di disk sampai Recycle Bin dikosongkan. Legaku tidak pernah mengosongkannya sendiri, supaya kamu selalu punya kesempatan terakhir.",
        &["Buka Recycle Bin dan lihat sekali lagi isinya.", "Klik Kosongkan Recycle Bin (Empty Recycle Bin) di bagian atas."],
        node,
    );
    let node = out.at(ROOT, "Windows.old");
    out.guide(
        Category::Backup,
        "Windows versi sebelumnya",
        "Sisa pembaruan besar, hanya untuk kembali ke versi lama",
        "Setelah pembaruan besar, Windows menyimpan versi lamanya supaya kamu bisa kembali. Windows menghapusnya sendiri setelah beberapa hari, tetapi bisa juga dihapus sekarang.",
        &[
            "Buka Setelan (Settings), lalu Sistem (System), Penyimpanan (Storage), Berkas sementara (Temporary files).",
            "Centang Penginstalan Windows sebelumnya (Previous Windows installation(s)).",
            "Klik Hapus berkas (Remove files). Setelah itu kamu tidak bisa kembali ke versi lama.",
        ],
        node,
    );
    let node = out.at(ROOT, "Windows/SoftwareDistribution/Download");
    out.guide(
        Category::Installer,
        "Unduhan pembaruan Windows",
        "Bisa dibersihkan lewat Setelan",
        "Ini berkas pembaruan yang sudah atau sedang dipasang. Biarkan Windows yang membersihkannya supaya pembaruan yang sedang berjalan tidak rusak.",
        &[
            "Buka Setelan (Settings), lalu Sistem (System), Penyimpanan (Storage), Berkas sementara (Temporary files).",
            "Centang Pembersihan Windows Update (Windows Update Cleanup), lalu Hapus berkas (Remove files).",
        ],
        node,
    );
    let node = out.at(ROOT, "hiberfil.sys");
    out.guide(
        Category::BigFile,
        "Berkas hibernasi",
        "Dipakai untuk hibernasi dan nyala cepat",
        "Windows menyimpan isi memori di sini saat hibernasi atau saat dimatikan dengan nyala cepat (Fast Startup). Kalau keduanya tidak kamu perlukan, berkas ini bisa dimatikan.",
        &[
            "Klik kanan tombol Mulai (Start), lalu pilih Terminal (Admin).",
            "Jalankan: powercfg /h off",
            "Untuk menyalakannya lagi, jalankan: powercfg /h on",
        ],
        node,
    );
    let node = out.at(home, "AppData/Local/Docker/wsl");
    out.guide(
        Category::Docker,
        "Data Docker",
        "Image, container, dan volume dalam satu berkas besar",
        "Docker menyimpan semuanya di satu berkas. Kalau berkas itu dihapus langsung, semua database dan volume di dalamnya ikut hilang, jadi bersihkan lewat Docker.",
        &["Buka Docker Desktop, lalu menu Images dan Volumes.", "Hapus yang sudah tidak dipakai.", "Atau di Terminal jalankan: docker system prune"],
        node,
    );
    if let Some(packages) = out.at(home, "AppData/Local/Packages") {
        for &package in tree.children(packages) {
            let node = out.at(package, "LocalState/ext4.vhdx");
            out.guide(
                Category::Docker,
                "Linux di dalam Windows (WSL)",
                "Satu berkas berisi seluruh sistem Linux-nya",
                "Semua isi Linux-mu, termasuk berkas dan proyek di dalamnya, ada di satu berkas ini. Jangan dihapus langsung.",
                &[
                    "Di Terminal jalankan: wsl --list --verbose",
                    "Kalau Linux itu masih dipakai, bersihkan dari dalam Linux-nya.",
                    "Kalau sudah tidak dipakai, salin dulu berkas yang penting, lalu jalankan: wsl --unregister namanya. Semua isinya hilang dan tidak bisa kembali.",
                ],
                node,
            );
        }
    }
    let node = out.at(home, "AppData/Roaming/Apple Computer/MobileSync/Backup").or_else(|| out.at(home, "Apple/MobileSync/Backup"));
    out.guide(
        Category::Backup,
        "Cadangan iPhone dan iPad",
        "Cadangan lama yang tersimpan di PC",
        "Ini cadangan lengkap perangkatmu. Pastikan ada cadangan lain, misalnya di iCloud, sebelum menghapus yang lama.",
        &[
            "Buka aplikasi Perangkat Apple (Apple Devices) atau iTunes, lalu pilih iPhone-mu.",
            "Klik Kelola Cadangan (Manage Backups).",
            "Pilih cadangan yang lama, lalu hapus.",
        ],
        node,
    );
    ollama_guide(out, home);
}
