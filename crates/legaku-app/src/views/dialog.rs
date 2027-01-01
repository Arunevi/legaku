use crate::app::{Dialog, Legaku, PlanItem, Report, Screen};
use crate::motion;
use crate::theme::Theme;
use crate::ui::{Check, Look, button, checkbox, icon, note, tile};
use crate::views::apps::kind_icon;
use gpui::{prelude::*, *};
use legaku_core::apps::App as Installed;
use legaku_core::fmt;
use legaku_core::words::{self, fill};
use std::collections::HashSet;
use std::path::PathBuf;

impl Legaku {
    pub fn render_dialog(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = *t;
        let body = match self.dialog.as_ref()? {
            Dialog::Confirm { title, text, items, warn_icloud, action } => {
                self.confirm_body((title, text, action), items, *warn_icloud, &t, cx)
            }
            Dialog::Uninstall { app, picked } => self.uninstall_body(app, picked, &t, cx),
            Dialog::Waiting { app } => waiting_body(&app.name, &t, cx),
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

    fn confirm_body(
        &self,
        (title, text, action): (&str, &str, &str),
        items: &[PlanItem],
        warn_icloud: bool,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        stack()
            .child(title_text(title.to_owned()))
            .child(note(text.to_owned(), t).flex_none())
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
                        .flex_none()
                        .gap(px(10.))
                        .p(px(12.))
                        .rounded(px(10.))
                        .bg(t.warn_soft)
                        .child(icon("cloud", 17., t.warn).mt(px(1.)))
                        .child(div().flex_1().min_w_0().line_height(px(19.)).child("Folder Desktop dan Dokumenmu ikut tersimpan di iCloud. Yang dipindahkan dari sana juga hilang dari perangkatmu yang lain.")),
                )
            })
            .child(
                actions()
                    .child(button("batal", "Batal", None, Look::Normal, true, t).on_click(cx.listener(|this, _, _, cx| this.close_dialog(cx))))
                    .child(button("setuju", action.to_owned(), None, Look::Primary, true, t).on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))),
            )
            .into_any_element()
    }

    /// Memilih data yang ikut dicopot. Yang hanya cocok namanya tidak dicentang dari awal.
    fn uninstall_body(&self, app: &Installed, picked: &HashSet<PathBuf>, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let t = *t;
        let data: u64 = app.leftovers.iter().filter(|l| picked.contains(&l.target.path)).map(|l| l.target.size).sum();
        let unsure = app.leftovers.iter().any(|l| !l.sure);
        let picture = match self.installed_icon(app) {
            Some(picture) => img(picture).size(px(44.)).flex_none().into_any_element(),
            None => tile("app-window", 44., t.accent, t.accent_soft).into_any_element(),
        };
        stack()
            .child(
                div().flex().flex_none().items_center().gap(px(14.)).child(picture).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(title_text(format!("Copot {}?", app.name)))
                        .child(note(format!("Aplikasinya {}, datanya {}.", fmt::bytes(app.size), fmt::bytes(data)), &t)),
                ),
            )
            .child(
                note(
                    if cfg!(windows) {
                        "Jendela pencopot resminya akan terbuka. Setelah selesai, data yang dicentang di bawah masuk Recycle Bin."
                    } else {
                        "Aplikasi dan data yang dicentang masuk Tong Sampah, jadi masih bisa dikembalikan dari Riwayat."
                    },
                    &t,
                )
                .flex_none(),
            )
            .when(!app.leftovers.is_empty(), |d| {
                d.child(
                    div()
                        .id("data-aplikasi")
                        .max_h(px(250.))
                        .overflow_y_scroll()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(t.border)
                        .p(px(4.))
                        .children(app.leftovers.iter().enumerate().map(|(i, l)| {
                            let (on, path) = (picked.contains(&l.target.path), l.target.path.clone());
                            div()
                                .id(("data", i))
                                .role(Role::CheckBox)
                                .aria_label(l.kind.title())
                                .focusable()
                                .tab_index(0)
                                .flex()
                                .items_center()
                                .gap(px(11.))
                                .px(px(10.))
                                .py(px(7.))
                                .rounded(px(8.))
                                .cursor_pointer()
                                .hover(move |s| s.bg(t.hover))
                                .focus_visible(move |s| s.bg(t.hover))
                                .child(checkbox(if on { Check::On } else { Check::Off }, &t))
                                .child(kind_icon(l.kind, &t))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(div().child(if l.sure {
                                            l.kind.title().to_owned()
                                        } else {
                                            format!("{}, hanya cocok namanya", l.kind.title())
                                        }))
                                        .child(
                                            div().truncate().text_size(px(11.)).text_color(t.text3).child(self.friendly(&l.target.path)),
                                        ),
                                )
                                .child(div().flex_none().text_color(t.text2).child(fmt::bytes(l.target.size)))
                                .on_click(cx.listener(move |this, _, _, cx| this.toggle_leftover(&path, cx)))
                        })),
                )
            })
            .when(unsure, |d| {
                d.child(
                    note("Yang hanya cocok namanya bisa saja milik aplikasi lain, jadi tidak kucentang.", &t)
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(t.warn),
                )
            })
            .child(
                actions()
                    .child(
                        button("batal-copot", "Batal", None, Look::Normal, true, &t)
                            .on_click(cx.listener(|this, _, _, cx| this.close_dialog(cx))),
                    )
                    .child(
                        button(
                            "copot-sekarang",
                            if cfg!(windows) { "Buka pencopotnya" } else { "Copot aplikasi" },
                            None,
                            Look::Primary,
                            true,
                            &t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.uninstall(cx))),
                    ),
            )
            .into_any_element()
    }

    fn done_body(&self, report: &Report, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let any = report.count > 0;
        stack()
            .child(if any { tile("check", 44., t.accent, t.accent_soft) } else { tile("circle-alert", 44., t.warn, t.warn_soft) })
            .child(title_text(if any {
                format!("{} sudah di {}", fmt::bytes(report.size), words::BIN)
            } else {
                "Tidak ada yang dipindahkan".into()
            }))
            .when(any, |d| {
                d.child(
                    note(fill("Ruangnya baru benar-benar lega setelah {sampah} dikosongkan. Lihat dulu isinya kalau ragu."), t).flex_none(),
                )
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
                d.child(
                    note(fill("Riwayatnya gagal disimpan ke disk. Barangnya tetap ada di {sampah}."), t).flex_none().text_color(t.danger),
                )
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
                            button("sampah", fill("Buka {sampah}"), None, Look::Normal, true, t)
                                .on_click(cx.listener(|this, _, _, cx| this.open_trash(cx))),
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
        .child(title_text(fill("Memindahkan ke {sampah}")))
        .child(div().h(px(6.)).rounded_full().bg(t.track).child(motion::bar(
            div().h_full().rounded_full().bg(t.accent),
            "maju",
            done as f32 / total.max(1) as f32,
        )))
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

fn waiting_body(name: &str, t: &Theme, cx: &mut Context<Legaku>) -> AnyElement {
    stack()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(motion::spinner(22., t.accent))
                .child(title_text(format!("Menunggu {name} dicopot")).flex_1().min_w_0()),
        )
        .child(note("Ikuti langkah di jendela pencopotnya. Setelah selesai, Legaku melanjutkan sendiri ke data yang ditinggalkannya.", t))
        .child(
            actions().child(
                button("berhenti-menunggu", "Berhenti menunggu", None, Look::Normal, true, t)
                    .on_click(cx.listener(|this, _, _, cx| this.close_dialog(cx))),
            ),
        )
        .into_any_element()
}

/// Isi dialog dari atas ke bawah. Kalau jendelanya pendek, yang menyusut hanya daftar yang bisa digulir;
/// teks dan tombolnya memakai `flex_none` supaya tidak saling menimpa.
fn stack() -> Div {
    div().flex().flex_col().gap(px(16.)).min_h_0()
}

fn title_text(text: String) -> Div {
    div().flex_none().text_size(px(18.)).line_height(px(25.)).font_weight(FontWeight::BOLD).child(text)
}

fn actions() -> Div {
    div().flex().flex_none().justify_end().gap(px(10.)).pt(px(4.))
}
