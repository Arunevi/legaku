//! Mengukur kecepatan pindai. Hanya membaca, tidak mengubah apa pun.
//!
//! `ukur [--biasa] <folder>...` Dengan `--biasa`, dipakai pembaca folder bawaan Rust sebagai pembanding.

use legaku_core::scan::{Options, Progress, scan};
use legaku_core::{fmt, tree::ROOT};
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let mut roots: Vec<String> = std::env::args().skip(1).collect();
    let plain = roots.first().is_some_and(|a| a == "--biasa");
    if plain {
        roots.remove(0);
    }
    for root in roots {
        // Putaran pertama menghangatkan cache disk, supaya perbandingannya adil.
        for round in 1..=3 {
            let start = Instant::now();
            match scan(&Options { plain, ..Options::new(&root) }, &Arc::new(Progress::default())) {
                Ok(tree) => {
                    let n = tree.node(ROOT);
                    println!(
                        "{root} ke-{round}{}: {} berkas, {}, {} simpul, {:.0} ms",
                        if plain { " (cara biasa)" } else { "" },
                        fmt::count(n.files as u64),
                        fmt::bytes(n.size),
                        fmt::count(tree.len() as u64),
                        start.elapsed().as_secs_f64() * 1000.0
                    );
                }
                Err(e) => println!("{root}: {e}"),
            }
        }
    }
}
