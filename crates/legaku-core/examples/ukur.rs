//! Mengukur kecepatan pindai. Hanya membaca, tidak mengubah apa pun.
//!
//! `ukur [--biasa] [--pekerja N] [--buffer KB] [--putaran N] <folder>`
//! Dengan `--biasa`, dipakai pembaca folder bawaan Rust sebagai pembanding.

use legaku_core::scan::{Options, Progress, scan};
use legaku_core::{fmt, tree::ROOT};
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (mut options, mut rounds, mut label) = (Options::new("."), 3, String::new());
    while let Some(a) = arguments.next() {
        let mut number = |name: &str| {
            let n: usize = arguments.next().and_then(|n| n.parse().ok()).expect("angka");
            label += &format!(" {name}={n}");
            n
        };
        match a.as_str() {
            "--biasa" => {
                options.plain = true;
                label += " biasa";
            }
            "--pekerja" => options.threads = number("pekerja"),
            "--buffer" => options.buffer = number("buffer"),
            "--putaran" => rounds = number("putaran"),
            folder => {
                options.root = folder.into();
                options.shown_root = folder.into();
            }
        }
    }
    let mut times = Vec::new();
    let mut about = String::new();
    // Putaran pertama menghangatkan cache disk, jadi yang dilaporkan adalah yang tengah dan tercepat.
    for _ in 0..rounds {
        let start = Instant::now();
        match scan(&options, &Arc::new(Progress::default())) {
            Ok(tree) => {
                let n = tree.node(ROOT);
                about = format!("{} berkas, {}, {} simpul", fmt::count(n.files as u64), fmt::bytes(n.size), fmt::count(tree.len() as u64));
            }
            Err(e) => about = e.to_string(),
        }
        times.push(start.elapsed().as_millis());
    }
    let first = times[0];
    times.sort_unstable();
    println!("{:<34} pertama {first:>6} ms, tengah {:>6} ms, tercepat {:>6} ms | {about}", label.trim(), times[times.len() / 2], times[0]);
}
