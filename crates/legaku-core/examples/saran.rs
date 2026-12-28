//! Mencetak saran untuk folder rumah yang sedang dipakai. Hanya membaca, tidak memindahkan apa pun.

use legaku_core::guard::Guard;
use legaku_core::rules::{Context, suggest};
use legaku_core::scan::{Options, Progress, scan};
use legaku_core::system::{self, Apps};
use legaku_core::{apps, cache, disk::Disk, dups, fmt, overview};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn main() -> std::io::Result<()> {
    let home = PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).expect("folder rumah"));
    let data = Path::new("/System/Volumes/Data");
    let options = if data.is_dir() {
        Options { root: data.into(), shown_root: "/".into(), ..Options::new(data) }
    } else if cfg!(windows) {
        Options::new(home.ancestors().last().expect("disk"))
    } else {
        Options::new(&home)
    };
    let guard = Guard::new(&home)?;
    let progress = Arc::new(Progress::default());

    let start = Instant::now();
    let tree = scan(&options, &progress)?;
    println!(
        "dipindai {} berkas dalam {:?}, {} folder ditolak",
        fmt::count(progress.files.load(Relaxed)),
        start.elapsed(),
        progress.denied.load(Relaxed)
    );

    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let start = Instant::now();
    let found = suggest(&Context { tree: &tree, guard: &guard, apps: &Apps::now(), now, installed_name: &system::installed_name });
    println!("saran dihitung dalam {:?}", start.elapsed());

    let start = Instant::now();
    let all = apps::list(&tree, &guard);
    println!("{} aplikasi dibaca dalam {:?}", all.len(), start.elapsed());
    for a in all.iter().take(25) {
        let icon = a.icon.as_deref().and_then(system::icon_of).map_or(0, |png| png.len());
        println!("  {} | {} | {} | dipakai {:?} | ikon {icon} | {:?}", a.name, a.id, fmt::bytes(a.size), a.last_used, a.allowed);
        for l in &a.leftovers {
            println!("      {} pasti={} {}", fmt::bytes(l.target.size), l.sure, l.target.path.display());
        }
    }

    let start = Instant::now();
    let nodes = dups::candidates(&tree, guard.home(), None);
    let groups = dups::find(&tree, &guard, &nodes, &dups::Progress::default()).unwrap_or_default();
    println!("{} berkas dibandingkan, {} kelompok kembar, dalam {:?}", nodes.len(), groups.len(), start.elapsed());

    let file = std::env::temp_dir().join("legaku-uji-simpan");
    let start = Instant::now();
    cache::save(&file, &tree, cache::Info { time: now, files: 0 })?;
    let saved = start.elapsed();
    let start = Instant::now();
    let loaded = cache::load(&file).expect("terbaca lagi").0.len();
    println!(
        "hasil {} simpul ({}) disimpan {saved:?}, dibuka {:?}",
        fmt::count(loaded as u64),
        fmt::bytes(std::fs::metadata(&file)?.len()),
        start.elapsed()
    );

    let disk = Disk::read(&home)?;
    println!("disk {disk:?}, akses penuh: {}", system::has_full_disk_access());
    for (part, size) in overview::parts(&tree, guard.home(), &disk) {
        println!("  {:<24}{:>10}", part.title(), fmt::bytes(size));
    }
    for s in &found {
        let icon = s.owner.as_deref().and_then(system::app_icon).map_or(0, |png| png.len());
        println!(
            "{:?} | {} | {} | {} tempat | ikon {icon} | terbuka {:?}",
            s.level,
            s.title,
            fmt::bytes(s.size),
            s.targets.len(),
            s.running
        );
        for t in &s.targets {
            assert_eq!(guard.check_now(t), Ok(()), "{}", t.path.display());
        }
    }
    Ok(())
}
