//! Mencetak saran untuk folder rumah yang sedang dipakai. Hanya membaca, tidak memindahkan apa pun.

use legaku_core::guard::Guard;
use legaku_core::rules::{Context, suggest};
use legaku_core::scan::{Options, Progress, scan};
use legaku_core::system::{self, Apps};
use legaku_core::{disk::Disk, fmt, overview};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn main() -> std::io::Result<()> {
    let home = PathBuf::from(std::env::var_os("HOME").expect("HOME"));
    let data = Path::new("/System/Volumes/Data");
    let options =
        if data.is_dir() { Options { root: data.into(), shown_root: "/".into(), ..Options::new(data) } } else { Options::new(&home) };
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
