use crate::app::Legaku;
use crate::theme::Theme;
use crate::ui::{Look, big_size, button, heading, icon, note, tile};
use gpui::{prelude::*, *};
use legaku_core::fmt;
use legaku_core::words::{self, fill};
use std::f32::consts::{PI, TAU};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;

fn centered() -> Div {
    div().size_full().flex().flex_col().items_center().justify_center().p(px(40.))
}

impl Legaku {
    pub fn render_welcome(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let step = |n: &'static str, text: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .size(px(24.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(t.accent_soft)
                        .text_color(t.accent)
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .child(n),
                )
                .child(div().flex_1().min_w_0().text_size(px(14.)).line_height(px(20.)).child(text))
        };
        centered().child(
            div()
                .w(px(460.))
                .flex()
                .flex_col()
                .gap(px(20.))
                .child(tile("wind", 56., t.accent, t.accent_soft))
                .child(
                    div().flex().flex_col().gap(px(8.)).child(heading(format!("{} terasa penuh?", words::COMPUTER), &t)).child(
                        note(fill("Legaku mencari apa yang memenuhi {komputer}-mu, lalu menunjukkan mana yang aman dihapus dan kenapa. Semua yang kamu pilih masuk ke {sampah} dulu, jadi masih bisa dikembalikan."), &t)
                            .text_size(px(14.))
                            .line_height(px(21.)),
                    ),
                )
                .children(self.error.clone().map(|e| div().text_color(t.danger).child(e)))
                .map(|d| {
                    if self.has_access {
                        d.child(div().flex().child(button("mulai", fill("Pindai {komputer}-ku"), None, Look::Primary, true, &t).on_click(cx.listener(|this, _, _, cx| this.start_scan(cx)))))
                    } else {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(12.))
                                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child("Supaya semua folder terlihat, beri izin sekali saja"))
                                .child(step("1", "Tekan Buka Pengaturan di bawah."))
                                .child(step("2", "Cari Legaku di daftar Akses Disk Penuh (Full Disk Access), lalu nyalakan."))
                                .child(step("3", "Kalau macOS meminta, tutup dan buka lagi Legaku.")),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(10.))
                                .child(button("izin", "Buka Pengaturan", None, Look::Primary, true, &t).on_click(cx.listener(|this, _, _, cx| this.open_privacy_settings(cx))))
                                .child(button("tanpa-izin", "Pindai tanpa izin penuh", None, Look::Quiet, true, &t).on_click(cx.listener(|this, _, _, cx| this.start_scan(cx)))),
                        )
                        .child(note("Tidak ada yang dikirim ke internet. Legaku melihat nama, ukuran, dan tanggal berkasmu. Isinya hanya dibaca kalau kamu mencari berkas kembar.", &t).text_color(t.text3))
                    }
                }),
        )
    }

    pub fn render_scanning(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let Some(s) = &self.scanning else { return div().size_full() };
        if !cx.reduce_motion() {
            window.request_animation_frame();
        }
        let bytes = s.progress.bytes.load(Relaxed);
        let files = s.progress.files.load(Relaxed);
        let done = s.share();
        let turn = if cx.reduce_motion() { 0. } else { s.started.elapsed().as_secs_f32() * 0.55 };
        centered()
            .gap(px(26.))
            .child(
                div()
                    .size(px(220.))
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ring(done, turn, t.accent, t.track).absolute().inset_0())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(2.))
                            .child(big_size(bytes, 38., t.text))
                            .child(div().text_size(px(12.)).text_color(t.text3).child(format!("{} berkas", fmt::count(files)))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child(format!("Melihat isi {}-mu", words::COMPUTER)))
                    .child(
                        div()
                            .w(px(460.))
                            .h(px(18.))
                            .text_center()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(t.text3)
                            .child(self.friendly(&s.progress.current())),
                    ),
            )
            .child(
                button("batal-pindai", "Batal", None, Look::Normal, true, &t).on_click(cx.listener(|this, _, _, cx| this.cancel_scan(cx))),
            )
    }

    /// Alamat yang dipersingkat: folder rumah ditulis "~", dan volume data tidak disebut.
    pub fn friendly(&self, path: &Path) -> String {
        let shown = path
            .strip_prefix(&self.config.scan.root)
            .map(|rest| self.config.scan.shown_root.join(rest))
            .unwrap_or_else(|_| path.to_owned());
        match shown.strip_prefix(self.guard.home()) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
            Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
            Err(_) => shown.display().to_string(),
        }
    }

    /// Pita kalau sebagian folder belum bisa dilihat.
    pub fn access_banner(&self, t: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.has_access {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(16.))
                .py(px(12.))
                .rounded(px(12.))
                .bg(t.warn_soft)
                .child(icon("lock", 18., t.warn))
                .child(
                    div().flex_1().min_w_0().line_height(px(19.)).child(
                        "Sebagian folder belum terlihat, jadi angkanya belum lengkap. Beri Akses Disk Penuh supaya semuanya terhitung.",
                    ),
                )
                .child(
                    button("izin-pita", "Beri izin", None, Look::Normal, true, t)
                        .on_click(cx.listener(|this, _, _, cx| this.open_privacy_settings(cx))),
                ),
        )
    }
}

/// Lingkaran kemajuan dengan satu titik terang yang berputar, tanda aplikasi masih bekerja.
fn ring(done: f32, turn: f32, color: Hsla, track: Hsla) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let center = bounds.center();
            let radius = bounds.size.width.min(bounds.size.height) / 2. - px(7.);
            let mut arc = |from: f32, to: f32, width: f32, color: Hsla| {
                let steps = (((to - from) * 90.).ceil() as usize).max(2);
                let mut path = PathBuilder::stroke(px(width));
                for i in 0..=steps {
                    let angle = (from + (to - from) * i as f32 / steps as f32) * TAU - PI / 2.;
                    let at = point(center.x + radius * angle.cos(), center.y + radius * angle.sin());
                    if i == 0 { path.move_to(at) } else { path.line_to(at) }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            arc(0., 1., 10., track);
            if done > 0.002 {
                arc(0., done, 10., color);
            }
            let head = turn.fract();
            arc(head, head + 0.05, 10., color.opacity(0.35));
        },
    )
}
