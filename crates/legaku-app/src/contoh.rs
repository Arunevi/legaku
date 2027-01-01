//! Keadaan buatan untuk mengambil gambar bagian yang jarang muncul, seperti dialog dan peringatan.
//! Hanya jalan di mode contoh, dan tidak memindahkan apa pun.

use crate::app::{Dialog, Legaku, Report, Screen, now};
use gpui::*;
use legaku_core::apps::App as Installed;
use legaku_core::guard::{Refusal, Target};
use legaku_core::rules::{Category, Level};
use legaku_core::trash::Moved;
use std::sync::Arc;
use std::time::Duration;

const LONG_APP: &str = "Penyunting Video Profesional 2026 Edisi Lengkap untuk Studio dan Sekolah";
/// Langkah terpanjang yang ada di aturan saran.
const LONG_STEP: &str = "Kalau sudah tidak dipakai, salin dulu berkas yang penting, lalu jalankan: wsl --unregister namanya. Semua isinya hilang dan tidak bisa kembali.";

impl Legaku {
    /// `LEGAKU_KEADAAN=pindah` dan seterusnya membuka keadaan itu setelah pemindaian selesai.
    pub fn open_sample(&self, cx: &mut Context<Self>) {
        let Ok(name) = std::env::var("LEGAKU_KEADAAN") else { return };
        cx.spawn(async move |this, cx| {
            // Daftar aplikasi dibaca menyusul setelah pemindaian, dan lamanya tidak tentu.
            for _ in 0..30 {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                if this.read_with(cx, |this, _| this.apps.is_some()).unwrap_or(true) {
                    break;
                }
            }
            cx.background_executor().timer(Duration::from_millis(600)).await;
            this.update(cx, |this, cx| {
                this.show_sample(&name, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn show_sample(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(tree) = self.found.as_ref().map(|f| f.tree.clone()) else { return };
        let long = tree.find(&self.config.long_named());
        match name {
            "pindah" | "pindah banyak" => {
                let all = name == "pindah banyak";
                let wanted = [Level::Safe, Level::Review].into_iter().flat_map(|l| self.suggestions(l));
                let wanted = wanted.filter(|s| all || s.category == Category::Project).take(if all { usize::MAX } else { 2 });
                self.picked = wanted.map(|s| s.id.clone()).collect::<Vec<_>>().into_iter().collect();
                self.ask_clean(None, cx);
                self.warn_about_icloud();
            }
            "pindah satu" => {
                if let Some(id) = long {
                    self.ask_remove_node(id, cx);
                    self.warn_about_icloud();
                }
            }
            "copot" => {
                if let Some(mut app) = self.sample_app() {
                    if let Some(first) = app.leftovers.first_mut() {
                        first.sure = false;
                    }
                    self.ask_uninstall(&app, cx);
                }
            }
            "menunggu" => self.dialog = self.sample_app().map(|app| Dialog::Waiting { app: Arc::new(app) }),
            "selesai" => {
                let why = [Refusal::NoCopy, Refusal::Cloud, Refusal::InUse(LONG_APP.into())];
                let failed = why.iter().map(|r| (crate::config::LONG_NAME.to_owned(), r.to_string())).collect();
                self.dialog = Some(Dialog::Done(Report { size: 2_400_000_000, count: 3, failed, history_error: true }));
            }
            "pita" => self.has_access = false,
            "langkah" => {
                let Some(found) = &mut self.found else { return };
                let Some(at) = found.derived.suggestions.iter().position(|s| s.level == Level::Guide) else { return };
                let mut s = found.derived.suggestions.swap_remove(at);
                s.steps.push(LONG_STEP.into());
                self.open_item = Some(s.id.clone());
                found.derived.suggestions.retain(|s| s.level != Level::Guide);
                found.derived.suggestions.push(s);
                self.level = Level::Guide;
                self.go(Screen::Clean, cx);
            }
            "terbuka" => {
                let Some(found) = &mut self.found else { return };
                if let Some(s) = found.derived.suggestions.iter_mut().find(|s| s.level == Level::Safe) {
                    s.running = Some(LONG_APP.into());
                }
                self.go(Screen::Clean, cx);
            }
            "ditolak" => {
                if let Some(id) = long {
                    self.show_in_explore(id, cx);
                    self.focus_node = Some((id, Err(Refusal::Cloud)));
                }
            }
            // Petunjuknya sendiri muncul setelah tetikus didiamkan di atas kotaknya.
            "petunjuk" => {
                if let Some(id) = long {
                    self.show_in_explore(id, cx);
                }
            }
            "menu" => {
                self.go(Screen::Explore, cx);
                if let Some(id) = tree.find(&self.guard.home().join("Documents")) {
                    self.node_menu(id, point(px(420.), px(200.)), cx);
                }
            }
            "kabar" => self.say(format!("\"{}\" tidak disarankan lagi", crate::config::LONG_NAME), "eye-off", cx),
            "riwayat" => {
                let trashed = self.config.demo_bin().join("lama.zip");
                if let (Some(id), Some(old)) = (long, tree.find(&trashed)) {
                    for inode in [tree.node(old).inode, 0] {
                        let target = Target { inode, ..Target::from_tree(&tree, id) };
                        let moved = Moved { target, trashed: trashed.clone() };
                        self.history.add(crate::config::LONG_NAME, &moved, now()).ok();
                    }
                }
                self.go(Screen::History, cx);
            }
            _ => eprintln!("Keadaan {name} tidak dikenal"),
        }
    }

    fn warn_about_icloud(&mut self) {
        if let Some(Dialog::Confirm { warn_icloud, .. }) = &mut self.dialog {
            *warn_icloud = true;
        }
    }

    /// Aplikasi dengan data terbanyak, diberi nama yang panjang.
    fn sample_app(&self) -> Option<Installed> {
        let apps = self.apps.as_ref()?;
        let app = apps.iter().filter(|a| a.allowed.is_ok()).max_by_key(|a| a.leftovers.len())?;
        Some(Installed { name: LONG_APP.into(), ..app.clone() })
    }
}
