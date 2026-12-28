//! Mengukur kecepatan pindai dan membandingkannya dengan `du`. Hanya membaca, tidak mengubah apa pun.

use legaku_core::scan::{Options, Progress, scan};
use legaku_core::{fmt, tree::ROOT};
use std::sync::Arc;
use std::time::Instant;

fn main() {
    for root in std::env::args().skip(1) {
        // Putaran pertama menghangatkan cache disk, supaya perbandingannya adil.
        for round in 1..=2 {
            let start = Instant::now();
            match scan(&Options { threads: std::env::var("T").ok().and_then(|t| t.parse().ok()).unwrap_or(3), ..Options::new(&root) }, &Arc::new(Progress::default())) {
                Ok(tree) => {
                    let n = tree.node(ROOT);
                    println!(
                        "{root} ke-{round}: {} berkas, {}, {} simpul, {:.0} ms",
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
