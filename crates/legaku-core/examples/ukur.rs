//! Mengukur kecepatan pindai dan membandingkannya dengan `du`. Hanya membaca, tidak mengubah apa pun.

use legaku_core::scan::{Options, Progress, scan};
use legaku_core::{fmt, tree::ROOT};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Instant;

fn main() {
    for root in std::env::args().skip(1) {
        // Putaran pertama menghangatkan cache disk, supaya perbandingannya adil.
        for round in 1..=3 {
            let start = Instant::now();
            match scan(&Options::new(&root), &Arc::new(Progress::default())) {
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
        let start = Instant::now();
        let du = Command::new("du").args(["-skx", &root]).stderr(Stdio::null()).output();
        if let Ok(out) = du {
            let kb: u64 = String::from_utf8_lossy(&out.stdout).split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0);
            println!("{root} du: {}, {:.0} ms", fmt::bytes(kb * 1024), start.elapsed().as_secs_f64() * 1000.0);
        }
    }
}
