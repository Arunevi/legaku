use crate::app::{Legaku, Screen};
use crate::found::Found;
use crate::motion;
use crate::theme::Theme;
use crate::ui::{Look, big_size, button, card, heading, icon, page, tile};
use gpui::{prelude::*, *};
use legaku_core::fmt;
use legaku_core::rules::Level;
use legaku_core::words::{self, fill};

impl Legaku {
    pub fn render_summary(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let Some(found) = &self.found else { return page("ringkasan") };
        page("ringkasan")
            .child(heading("Ringkasan", &t))
            .children(self.access_banner(&t, cx))
            .child(storage(found, &t, cx))
            .child(self.safe_card(found, &t, cx))
            .child(div().flex().gap(px(14.)).child(self.level_card(Level::Review, &t, cx)).child(self.level_card(Level::Guide, &t, cx)))
            .children(self.grown_card(&t, cx))
            .child(self.biggest(found, &t, cx))
    }

    fn safe_card(&self, found: &Found, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let safe = self.total(Level::Safe);
        let empty = safe == 0;
        let trash = found.in_trash();
        // Setelah bersih-bersih, langkah yang tersisa adalah mengosongkan Tong Sampah.
        let nudge = empty && trash >= 100_000_000;
        div()
            .rounded(px(14.))
            .bg(t.accent_soft)
            .p(px(22.))
            .flex()
            .items_center()
            .gap(px(18.))
            .child(tile("shield-check", 48., t.on_accent, t.accent))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .map(|d| {
                        if empty {
                            d.child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(if nudge {
                                format!("{} berisi {}", words::BIN, fmt::bytes(trash))
                            } else {
                                "Sudah lega".into()
                            }))
                        } else {
                            d.child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(8.))
                                    .child(counting("hitung-aman", safe, 28., t.text))
                                    .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child("aman dihapus")),
                            )
                        }
                    })
                    .child(div().line_height(px(19.)).text_color(t.text2).child(if nudge {
                        fill("Ruangnya baru lega setelah {sampah} dikosongkan. Lihat dulu isinya, lalu kosongkan lewat {berkas}.")
                    } else if empty {
                        "Tidak ada berkas sementara yang cukup besar untuk dibersihkan.".into()
                    } else {
                        "Berkas sementara yang dibuat ulang sendiri oleh aplikasinya. Data dan pengaturanmu tidak ikut.".into()
                    })),
            )
            .when(nudge, |d| {
                d.child(
                    button("buka-sampah", fill("Buka {sampah}"), None, Look::Primary, true, t)
                        .h(px(38.))
                        .on_click(cx.listener(|this, _, _, cx| this.open_trash(cx))),
                )
            })
            .when(!empty, |d| {
                d.child(
                    button("lihat-aman", "Lihat dan bersihkan", None, Look::Primary, true, t)
                        .h(px(38.))
                        .on_click(cx.listener(|this, _, _, cx| this.show_level(Level::Safe, cx))),
                )
            })
    }

    /// Ajakan ke layar Bertambah kalau ada folder yang tumbuh banyak.
    fn grown_card(&self, t: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let t = *t;
        let g = self.growth.as_ref()?;
        let since = g.since?;
        let first = g.changes.first().filter(|c| c.delta > 0)?;
        let name = first.path.file_name()?.to_string_lossy().into_owned();
        Some(
            card(&t)
                .id("kartu-bertambah")
                .role(Role::Button)
                .aria_label("Lihat yang bertambah")
                .focusable()
                .tab_index(0)
                .px(px(18.))
                .py(px(14.))
                .flex()
                .items_center()
                .gap(px(14.))
                .cursor_pointer()
                .hover(move |s| s.border_color(t.warn))
                .focus_visible(move |s| s.border_color(t.warn))
                .child(tile("trending-up", 38., t.warn, t.warn_soft))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("{name} bertambah {}", fmt::bytes(first.delta as u64))),
                        )
                        .child(
                            div()
                                .text_color(t.text2)
                                .child(format!("Paling banyak bertambah sejak {}.", fmt::ago(since, crate::app::now()))),
                        ),
                )
                .child(icon("chevron-right", 15., t.text3))
                .on_click(cx.listener(|this, _, _, cx| this.go(Screen::Growth, cx))),
        )
    }

    fn level_card(&self, level: Level, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let (color, soft) = t.level(level);
        let count = self.suggestions(level).count();
        let (name, title, text) = match level {
            Level::Review => ("eye", "Perlu kamu lihat", "Berkas besar atau lama. Mungkin masih dipakai, jadi kamu yang memutuskan."),
            _ => ("external-link", "Lewat aplikasinya", "Besar, tetapi harus diurus dari aplikasinya. Ada langkahnya."),
        };
        card(&t)
            .id(title)
            .role(Role::Button)
            .aria_label(title)
            .focusable()
            .tab_index(0)
            .flex_1()
            .min_w_0()
            .p(px(18.))
            .flex()
            .gap(px(14.))
            .cursor_pointer()
            .hover(move |s| s.border_color(color))
            .focus_visible(move |s| s.border_color(color))
            .child(tile(name, 38., color, soft))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_baseline()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(15.))
                            .child(title)
                            .child(fmt::bytes(self.total(level))),
                    )
                    .child(div().text_color(t.text2).line_height(px(18.)).child(text))
                    .child(div().text_size(px(12.)).text_color(color).font_weight(FontWeight::MEDIUM).child(format!("{count} hal"))),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.show_level(level, cx)))
    }

    fn biggest(&self, found: &Found, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let top = found.derived.biggest.first().map_or(1, |&id| found.tree.node(id).size).max(1);
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("Folder paling besar"))
            .child(card(&t).p(px(6.)).flex().flex_col().children(found.derived.biggest.iter().map(|&id| {
                let n = found.tree.node(id);
                let path = found.tree.path(id);
                let place = path.parent().map(|p| self.friendly(p)).unwrap_or_default();
                div()
                    .id(("terbesar", id as usize))
                    .role(Role::Button)
                    .aria_label(self.friendly(&path))
                    .focusable()
                    .tab_index(0)
                    .h(px(46.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(9.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.hover))
                    .focus_visible(move |s| s.bg(t.hover))
                    .child(icon("folder", 18., t.text3))
                    .child(
                        div()
                            .w(px(260.))
                            .min_w_0()
                            .child(
                                div().truncate().font_weight(FontWeight::MEDIUM).child(found.tree.name(id).to_string_lossy().into_owned()),
                            )
                            .child(div().truncate().text_size(px(11.)).text_color(t.text3).child(place)),
                    )
                    .child(div().flex_1().h(px(6.)).rounded_full().bg(t.track).child(motion::bar(
                        div().h_full().rounded_full().bg(t.accent),
                        ("batang-terbesar", id as usize),
                        n.size as f32 / top as f32,
                    )))
                    .child(div().w(px(76.)).text_right().font_weight(FontWeight::SEMIBOLD).child(fmt::bytes(n.size)))
                    .child(icon("chevron-right", 15., t.text3))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_folder(id, cx)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| this.node_menu(id, e.position, cx)),
                    )
            })))
    }
}

/// Angka yang berjalan ke nilai barunya.
fn counting(id: &'static str, bytes: u64, size: f32, color: Hsla) -> impl IntoElement {
    // Dihitung dalam bagian dari nilai akhirnya, supaya angka yang diam selalu tepat.
    div().with_animation((id, bytes as usize), motion::quick(700), move |d, t| {
        d.child(big_size((bytes as f64 * t as f64) as u64, size, color))
    })
}

fn storage(found: &Found, t: &Theme, _: &mut Context<Legaku>) -> impl IntoElement + use<> {
    let t = *t;
    let total = found.derived.disk.total.max(1) as f32;
    let share = |size: u64| size as f32 / total;
    let purgeable = found.derived.disk.purgeable;
    card(&t)
        .p(px(22.))
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .child(div().flex().flex_col().child(div().text_color(t.text2).child("Sisa ruang")).child(
                    div().flex().items_baseline().gap(px(10.)).child(counting("hitung-sisa", found.derived.disk.free, 44., t.text)).child(
                        div().text_size(px(15.)).text_color(t.text2).child(format!("dari {}", fmt::bytes(found.derived.disk.total))),
                    ),
                ))
                .when(purgeable > 1_000_000_000, |d| {
                    d.child(
                        div()
                            .max_w(px(270.))
                            .text_right()
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .text_color(t.text3)
                            .child(format!("macOS bisa melepas {} lagi sendiri kalau dibutuhkan.", fmt::bytes(purgeable))),
                    )
                }),
        )
        .child(
            div().h(px(22.)).w_full().rounded(px(7.)).overflow_hidden().bg(t.track).flex().gap(px(2.)).children(
                // Bagian yang terlalu tipis tidak digambar; ukurannya tetap ada di keterangan.
                found.derived.parts.iter().filter(|(_, size)| share(*size) > 0.003).map(|(part, size)| {
                    motion::bar(div().h_full().flex_none().bg(t.part(*part)), ("bagian", *part as usize), share(*size))
                }),
            ),
        )
        .child(div().flex().flex_wrap().gap_x(px(22.)).gap_y(px(8.)).children(
            found.derived.parts.iter().filter(|(_, size)| *size > 0).map(|(part, size)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(12.))
                    .child(div().size(px(9.)).rounded(px(3.)).bg(t.part(*part)))
                    .child(div().text_color(t.text2).child(part.title()))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(fmt::bytes(*size)))
            }),
        ))
}
