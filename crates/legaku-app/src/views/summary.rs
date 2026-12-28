use crate::app::{Found, Legaku};
use crate::theme::Theme;
use crate::ui::{Look, big_size, button, card, heading, icon, page, tile};
use gpui::{prelude::*, *};
use legaku_core::fmt;
use legaku_core::rules::Level;

impl Legaku {
    pub fn render_summary(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let Some(found) = &self.found else { return page("ringkasan") };
        page("ringkasan")
            .child(heading("Ringkasan", &t))
            .children(self.access_banner(&t, cx))
            .child(storage(found, &t))
            .child(self.safe_card(found, &t, cx))
            .child(div().flex().gap(px(14.)).child(self.level_card(found, Level::Review, &t, cx)).child(self.level_card(
                found,
                Level::Guide,
                &t,
                cx,
            )))
            .child(self.biggest(found, &t, cx))
    }

    fn safe_card(&self, found: &Found, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let safe = found.total(Level::Safe);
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
                                format!("Tong Sampah berisi {}", fmt::bytes(trash))
                            } else {
                                "Sudah lega".into()
                            }))
                        } else {
                            d.child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(8.))
                                    .child(big_size(safe, 28., t.text))
                                    .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child("aman dihapus")),
                            )
                        }
                    })
                    .child(div().line_height(px(19.)).text_color(t.text2).child(if nudge {
                        "Ruangnya baru lega setelah Tong Sampah dikosongkan. Lihat dulu isinya, lalu kosongkan lewat Finder."
                    } else if empty {
                        "Tidak ada berkas sementara yang cukup besar untuk dibersihkan."
                    } else {
                        "Berkas sementara yang dibuat ulang sendiri oleh aplikasinya. Data dan pengaturanmu tidak ikut."
                    })),
            )
            .when(nudge, |d| {
                d.child(
                    button("buka-sampah", "Buka Tong Sampah", None, Look::Primary, true, t)
                        .h(px(38.))
                        .on_click(cx.listener(|this, _, _, _| this.open_trash())),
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

    fn level_card(&self, found: &Found, level: Level, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let (color, soft) = t.level(level);
        let count = found.of(level).count();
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
                            .child(fmt::bytes(found.total(level))),
                    )
                    .child(div().text_color(t.text2).line_height(px(18.)).child(text))
                    .child(div().text_size(px(12.)).text_color(color).font_weight(FontWeight::MEDIUM).child(format!("{count} hal"))),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.show_level(level, cx)))
    }

    fn biggest(&self, found: &Found, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let top = found.biggest.first().map_or(1, |&id| found.tree.node(id).size).max(1);
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("Folder paling besar"))
            .child(card(&t).p(px(6.)).flex().flex_col().children(found.biggest.iter().map(|&id| {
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
                    .child(
                        div()
                            .flex_1()
                            .h(px(6.))
                            .rounded_full()
                            .bg(t.track)
                            .child(div().h_full().rounded_full().bg(t.accent).w(relative(n.size as f32 / top as f32))),
                    )
                    .child(div().w(px(76.)).text_right().font_weight(FontWeight::SEMIBOLD).child(fmt::bytes(n.size)))
                    .child(icon("chevron-right", 15., t.text3))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_folder(id, cx)))
            })))
    }
}

fn storage(found: &Found, t: &Theme) -> impl IntoElement + use<> {
    let t = *t;
    let total = found.disk.total.max(1) as f32;
    let share = |size: u64| size as f32 / total;
    let purgeable = found.disk.purgeable;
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
                .child(
                    div().flex().flex_col().child(div().text_color(t.text2).child("Sisa ruang")).child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(10.))
                            .child(big_size(found.disk.free, 44., t.text))
                            .child(div().text_size(px(15.)).text_color(t.text2).child(format!("dari {}", fmt::bytes(found.disk.total)))),
                    ),
                )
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
                found
                    .parts
                    .iter()
                    .filter(|(_, size)| share(*size) > 0.003)
                    .map(|(part, size)| div().h_full().flex_none().w(relative(share(*size))).bg(t.part(*part))),
            ),
        )
        .child(div().flex().flex_wrap().gap_x(px(22.)).gap_y(px(8.)).children(found.parts.iter().filter(|(_, size)| *size > 0).map(
            |(part, size)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(12.))
                    .child(div().size(px(9.)).rounded(px(3.)).bg(t.part(*part)))
                    .child(div().text_color(t.text2).child(part.title()))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(fmt::bytes(*size)))
            },
        )))
}
