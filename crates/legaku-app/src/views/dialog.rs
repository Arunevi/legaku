use crate::app::{Dialog, Legaku, PlanItem, Report, Screen};
use crate::theme::Theme;
use crate::ui::{Look, button, icon, note, tile};
use gpui::{prelude::*, *};
use legaku_core::fmt;

impl Legaku {
    pub fn render_dialog(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = *t;
        let body = match self.dialog.as_ref()? {
            Dialog::Confirm { items, warn_icloud } => self.confirm_body(items, *warn_icloud, &t, cx),
            Dialog::Working { done, total, title } => working_body(*done, *total, title, &t),
            Dialog::Done(report) => self.done_body(report, &t, cx),
        };
        Some(
            div()
                .id("tirai")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(t.scrim)
                .child(
                    div()
                        .id("dialog")
                        .role(Role::Dialog)
                        .w(px(460.))
                        .max_h(relative(0.86))
                        .p(px(24.))
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .rounded(px(16.))
                        .bg(t.raised)
                        .border_1()
                        .border_color(t.border)
                        .shadow_xl()
                        .child(body)
                        .with_animation(
                            "muncul",
                            Animation::new(std::time::Duration::from_millis(160)).with_easing(ease_out_quint()),
                            |d, x| d.opacity(x).mt(px(10. * (1. - x))),
                        ),
                )
                .into_any_element(),
        )
    }

    fn confirm_body(&self, items: &[PlanItem], warn_icloud: bool, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let size: u64 = items.iter().map(|i| i.size).sum();
        let title = match items {
            [one] => format!("Pindahkan \"{}\" ke Tong Sampah?", one.title),
            many => format!("Pindahkan {} hal ke Tong Sampah?", many.len()),
        };
        stack()
            .child(title_text(title))
            .child(note(format!("Totalnya sekitar {}. Kalau berubah pikiran, kamu bisa mengembalikannya dari Riwayat selama Tong Sampah belum dikosongkan.", fmt::bytes(size)), t))
            .when(items.len() > 1, |d| {
                d.child(
                    div().id("daftar").max_h(px(230.)).overflow_y_scroll().rounded(px(10.)).border_1().border_color(t.border).py(px(4.)).children(items.iter().map(|i| {
                        div().flex().justify_between().gap(px(12.)).px(px(14.)).py(px(6.)).child(div().min_w_0().truncate().child(i.title.clone())).child(div().flex_none().text_color(t.text2).child(fmt::bytes(i.size)))
                    })),
                )
            })
            .when(warn_icloud, |d| {
                d.child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .p(px(12.))
                        .rounded(px(10.))
                        .bg(t.warn_soft)
                        .child(icon("cloud", 17., t.warn))
                        .child(div().flex_1().line_height(px(19.)).child("Folder Desktop dan Dokumenmu ikut tersimpan di iCloud. Yang dipindahkan dari sana juga hilang dari perangkatmu yang lain.")),
                )
            })
            .child(
                actions()
                    .child(button("batal", "Batal", None, Look::Normal, true, t).on_click(cx.listener(|this, _, _, cx| this.close_dialog(cx))))
                    .child(button("setuju", "Pindahkan ke Tong Sampah", None, Look::Primary, true, t).on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))),
            )
            .into_any_element()
    }

    fn done_body(&self, report: &Report, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let any = report.count > 0;
        stack()
            .child(if any { tile("check", 44., t.accent, t.accent_soft) } else { tile("circle-alert", 44., t.warn, t.warn_soft) })
            .child(title_text(if any {
                format!("{} sudah di Tong Sampah", fmt::bytes(report.size))
            } else {
                "Tidak ada yang dipindahkan".into()
            }))
            .when(any, |d| {
                d.child(note("Ruangnya baru benar-benar lega setelah Tong Sampah dikosongkan. Lihat dulu isinya kalau ragu.", t))
            })
            .when(!report.failed.is_empty(), |d| {
                d.child(
                    div()
                        .id("gagal")
                        .max_h(px(200.))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .p(px(14.))
                        .rounded(px(10.))
                        .bg(t.warn_soft)
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} dilewati", report.failed.len())))
                        .children(report.failed.iter().map(|(name, why)| {
                            div()
                                .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name.clone()))
                                .child(div().text_size(px(12.)).line_height(px(17.)).text_color(t.text2).child(why.clone()))
                        })),
                )
            })
            .when(report.history_error, |d| {
                d.child(note("Riwayatnya gagal disimpan ke disk. Barangnya tetap ada di Tong Sampah.", t).text_color(t.danger))
            })
            .child(
                actions()
                    .when(any, |d| {
                        d.child(button("lihat-riwayat", "Lihat Riwayat", None, Look::Quiet, true, t).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.close_dialog(cx);
                                this.go(Screen::History, cx);
                            },
                        )))
                        .child(
                            button("sampah", "Buka Tong Sampah", None, Look::Normal, true, t)
                                .on_click(cx.listener(|this, _, _, _| this.open_trash())),
                        )
                    })
                    .child(
                        button("selesai", "Selesai", None, Look::Primary, true, t)
                            .on_click(cx.listener(|this, _, _, cx| this.close_dialog(cx))),
                    ),
            )
            .into_any_element()
    }
}

fn working_body(done: usize, total: usize, title: &str, t: &Theme) -> AnyElement {
    stack()
        .child(title_text("Memindahkan ke Tong Sampah".into()))
        .child(
            div()
                .h(px(6.))
                .rounded_full()
                .bg(t.track)
                .child(div().h_full().rounded_full().bg(t.accent).w(relative(done as f32 / total.max(1) as f32))),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .gap(px(12.))
                .text_color(t.text2)
                .child(div().min_w_0().truncate().child(title.to_owned()))
                .child(div().flex_none().child(format!("{} dari {total}", done + 1))),
        )
        .into_any_element()
}

fn stack() -> Div {
    div().flex().flex_col().gap(px(16.)).min_h_0()
}

fn title_text(text: String) -> Div {
    div().text_size(px(18.)).line_height(px(25.)).font_weight(FontWeight::BOLD).child(text)
}

fn actions() -> Div {
    div().flex().justify_end().gap(px(10.)).pt(px(4.))
}
