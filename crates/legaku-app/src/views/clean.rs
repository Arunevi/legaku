use crate::app::{Legaku, now};
use crate::menu::Menu;
use crate::motion;
use crate::theme::Theme;
use crate::ui::{Check, Look, button, card, checkbox, heading, icon, note, page, tile};
use gpui::{prelude::*, *};
use legaku_core::fmt;
use legaku_core::rules::{Category, Level, Suggestion};
use legaku_core::words::{self, fill};

pub fn category_icon(c: Category) -> &'static str {
    match c {
        Category::AppCache => "app-window",
        Category::DevCache => "code-xml",
        Category::Log => "scroll-text",
        Category::Installer => "package",
        Category::BigFile => "file",
        Category::Project => "box",
        Category::Xcode => "hammer",
        Category::AiModel => "brain",
        Category::Backup => "smartphone",
        Category::Docker => "container",
        Category::Photos => "image",
        Category::Trash => "trash-2",
    }
}

fn level_text(level: Level) -> (&'static str, &'static str) {
    match level {
        Level::Safe => ("Aman dihapus", "Dibuat ulang sendiri oleh aplikasinya. Sudah kucentang, tinggal kamu setujui."),
        Level::Review => ("Perlu dilihat", "Mungkin masih kamu pakai, jadi tidak ada yang kucentang. Buka dulu sebelum memutuskan."),
        Level::Guide => ("Lewat aplikasinya", "Menghapusnya langsung bisa merusak datanya. Ikuti langkah di tiap baris."),
    }
}

impl Legaku {
    pub fn render_clean(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let items: Vec<&Suggestion> = self.suggestions(self.level).collect();
        let free: Vec<&&Suggestion> = items.iter().filter(|s| s.running.is_none()).collect();
        let picked = free.iter().filter(|s| self.picked.contains(&s.id)).count();
        let all = match picked {
            0 => Check::Off,
            n if n == free.len() => Check::On,
            _ => Check::Some,
        };
        let level = self.level;

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                page("bersihkan")
                    .flex_1()
                    .min_h_0()
                    .child(heading("Bersihkan", &t))
                    .child(self.level_tabs(&t, cx))
                    .when(!items.is_empty(), |d| d.child(note(level_text(level).1, &t)))
                    .when(level == Level::Safe && free.len() > 1, |d| {
                        d.child(
                            div().flex().child(
                                div()
                                    .id("semua")
                                    .role(Role::CheckBox)
                                    .aria_label("Pilih semua")
                                    .focusable()
                                    .tab_index(0)
                                    .flex()
                                    .items_center()
                                    .gap(px(14.))
                                    // Sejajar dengan kotak centang di baris bawahnya.
                                    .pl(px(17.))
                                    .cursor_pointer()
                                    .text_color(t.text2)
                                    .hover(move |s| s.text_color(t.text))
                                    .focus_visible(move |s| s.text_color(t.accent))
                                    .child(checkbox(all, &t))
                                    .child("Pilih semua")
                                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_all(level, cx))),
                            ),
                        )
                    })
                    .map(|d| {
                        if items.is_empty() {
                            d.child(self.nothing_here(&t))
                        } else {
                            d.child(div().flex().flex_col().gap(px(8.)).children(items.iter().enumerate().map(|(i, s)| {
                                motion::stagger(self.suggestion(s, &t, cx), SharedString::from(format!("muncul-{}", s.id)), i)
                            })))
                        }
                    })
                    .children(self.hidden_row(&t, cx)),
            )
            .when(level != Level::Guide, |d| d.child(self.clean_bar(&t, cx)))
    }

    fn nothing_here(&self, t: &Theme) -> impl IntoElement + use<> {
        let text = match self.level {
            Level::Safe => fill("Tidak ada berkas sementara yang cukup besar. {komputer}-mu sudah rapi."),
            Level::Review => "Tidak ada berkas besar atau lama yang perlu dilihat.".into(),
            Level::Guide => "Tidak ada yang perlu diurus lewat aplikasinya.".into(),
        };
        card(t)
            .p(px(36.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .child(tile("check", 44., t.accent, t.accent_soft))
            .child(note(text, t))
    }

    fn level_tabs(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        div().flex().child(div().flex().gap(px(3.)).p(px(3.)).rounded(px(10.)).bg(t.track).children(
            [Level::Safe, Level::Review, Level::Guide].map(|level| {
                let on = self.level == level;
                let size = self.total(level);
                let title = level_text(level).0;
                div()
                    .id(title)
                    .role(Role::Tab)
                    .aria_label(title)
                    .aria_selected(on)
                    .focusable()
                    .tab_index(0)
                    .h(px(30.))
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .map(|d| {
                        if on {
                            d.bg(t.thumb).font_weight(FontWeight::SEMIBOLD).shadow_xs()
                        } else {
                            d.text_color(t.text2).hover(move |s| s.text_color(t.text))
                        }
                    })
                    .focus_visible(move |s| s.border_color(t.accent))
                    .child(title)
                    .child(div().text_size(px(12.)).text_color(if on { t.level(level).0 } else { t.text3 }).child(fmt::bytes(size)))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_level(level, cx)))
            }),
        ))
    }

    fn suggestion(&self, s: &Suggestion, t: &Theme, cx: &mut Context<Self>) -> Div {
        let t = *t;
        let (color, soft) = t.level(s.level);
        let open = self.open_item.as_ref() == Some(&s.id);
        let on = self.picked.contains(&s.id) && s.running.is_none();
        let (id, pick) = (s.id.clone(), s.id.clone());
        let selectable = s.level != Level::Guide;
        let subtitle = match &s.running {
            Some(app) => format!("{app} sedang terbuka. Tutup dulu, lalu pindai ulang."),
            None => s.summary.clone(),
        };
        let row = div()
            .id(SharedString::from(format!("baris-{}", s.id)))
            .role(Role::Button)
            .aria_label(format!("{}, {}", s.title, fmt::bytes(s.size)))
            .aria_expanded(open)
            .focusable()
            .tab_index(0)
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(16.))
            .py(px(12.))
            .rounded(px(12.))
            .cursor_pointer()
            .hover(move |d| d.bg(t.hover))
            .focus_visible(move |d| d.bg(t.hover))
            .when(selectable, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("centang-{}", s.id)))
                        .role(Role::CheckBox)
                        .aria_label(format!("Pilih {}", s.title))
                        .focusable()
                        .tab_index(0)
                        .p(px(6.))
                        .m(px(-6.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(transparent_black())
                        .focus_visible(move |s| s.border_color(t.accent))
                        .map(|d| {
                            if s.running.is_some() {
                                d.opacity(0.35).on_click(|_, _, cx| cx.stop_propagation())
                            } else {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle(&pick, cx);
                                }))
                            }
                        })
                        .child(checkbox(if on { Check::On } else { Check::Off }, &t)),
                )
            })
            .child(match s.owner.as_ref().and_then(|o| self.icons.get(o)).cloned().flatten() {
                Some(app) => img(app).size(px(36.)).flex_none().into_any_element(),
                None => tile(category_icon(s.category), 36., color, soft).into_any_element(),
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(div().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(s.title.clone()))
                    // Peringatannya ditulis utuh walaupun jadi dua baris.
                    .child(if s.running.is_some() {
                        div().text_color(t.warn).child(subtitle)
                    } else {
                        div().truncate().text_color(t.text2).child(subtitle)
                    }),
            )
            .child(div().flex_none().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(fmt::bytes(s.size)))
            .child(icon(if open { "chevron-down" } else { "chevron-right" }, 15., t.text3))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_item = (this.open_item.as_ref() != Some(&id)).then(|| id.clone());
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let id = s.id.clone();
                    move |this, e: &MouseDownEvent, _, cx| this.suggestion_menu(&id, e.position, cx)
                }),
            );

        card(&t)
            .child(row)
            .when(open, |d| d.child(motion::rise(self.details(s, &t, cx), SharedString::from(format!("rinci-{}", s.id)), 200, -6.)))
    }

    fn details(&self, s: &Suggestion, t: &Theme, cx: &mut Context<Self>) -> Div {
        let t = *t;
        let part = |title: &'static str, body: String| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(t.text3).child(title))
                .child(div().line_height(px(20.)).child(body))
        };
        div()
            .pl(px(if s.level == Level::Guide { 66. } else { 98. }))
            .pr(px(20.))
            .pb(px(18.))
            .pt(px(8.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(part("Apa ini", s.why.clone()))
            .when(!s.effect.is_empty(), |d| d.child(part("Kalau dihapus", s.effect.clone())))
            .when(s.shares_space, |d| {
                d.child(part(
                    "Ukurannya",
                    "Sebagian isinya dipakai bersama berkas lain, jadi angka di sini sudah dikurangi dan bisa berubah sedikit.".into(),
                ))
            })
            .when(!s.steps.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(t.text3).child("Caranya"))
                        .children(s.steps.iter().enumerate().map(|(i, step)| {
                            div()
                                .flex()
                                .gap(px(10.))
                                .child(
                                    div()
                                        .size(px(20.))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .bg(t.info_soft)
                                        .text_color(t.info)
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::BOLD)
                                        .child((i + 1).to_string()),
                                )
                                .child(div().flex_1().min_w_0().line_height(px(20.)).child(step.clone()))
                        })),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(t.text3).child(if s.nodes.len() > 1 {
                        "Letaknya (terbesar)"
                    } else {
                        "Letaknya"
                    }))
                    .children(self.largest_places(s).into_iter().map(|(id, path, size)| {
                        div()
                            .id(("letak", id as usize))
                            .role(Role::Button)
                            .aria_label(format!("Tampilkan {path} di {}", words::FILES))
                            .focusable()
                            .tab_index(0)
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .py(px(3.))
                            .cursor_pointer()
                            .text_color(t.text2)
                            .hover(move |d| d.text_color(t.accent))
                            .focus_visible(move |d| d.text_color(t.accent))
                            .child(div().min_w_0().truncate().child(path))
                            .child(div().flex_none().text_color(t.text3).child(fmt::bytes(size)))
                            .child(icon("external-link", 12., t.text3))
                            .on_click(cx.listener(move |this, _, _, cx| this.reveal(id, cx)))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.node_menu(id, e.position, cx)
                                }),
                            )
                    }))
                    .when(s.mtime > 0, |d| {
                        d.child(
                            div()
                                .pt(px(4.))
                                .text_size(px(12.))
                                .text_color(t.text3)
                                .child(format!("Terakhir berubah {}", fmt::ago(s.mtime, now()))),
                        )
                    }),
            )
            .when(s.category == Category::Trash, |d| {
                d.child(
                    div().flex().child(
                        button("buka-sampah", fill("Buka {sampah}"), Some("trash-2"), Look::Normal, true, &t)
                            .on_click(cx.listener(|this, _, _, cx| this.open_trash(cx))),
                    ),
                )
            })
    }

    fn largest_places(&self, s: &Suggestion) -> Vec<(u32, String, u64)> {
        let Some(found) = &self.found else { return Vec::new() };
        let mut places: Vec<_> = s.nodes.iter().map(|&id| (id, self.friendly(&found.tree.path(id)), found.tree.node(id).size)).collect();
        places.sort_by_key(|p| std::cmp::Reverse(p.2));
        places.truncate(5);
        places
    }

    fn clean_bar(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let chosen = self.chosen();
        let size: u64 = chosen.iter().map(|s| s.size).sum();
        let elsewhere = chosen.iter().filter(|s| s.level != self.level).count();
        crate::ui::action_bar(
            if chosen.is_empty() {
                "Belum ada yang dipilih".into()
            } else {
                format!("{} dipilih, sekitar {}", chosen.len(), fmt::bytes(size))
            },
            if elsewhere > 0 {
                format!("Termasuk {elsewhere} dari bagian lain. Masih bisa dikembalikan.")
            } else {
                fill("Masih bisa dikembalikan dari {sampah}.")
            },
            button("pindahkan", fill("Pindahkan ke {sampah}"), Some("trash-2"), Look::Primary, !chosen.is_empty(), &t)
                .on_click(cx.listener(|this, _, _, cx| this.ask_clean(None, cx))),
            &t,
        )
    }

    fn suggestion_menu(&mut self, id: &str, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(s) = self.found.as_ref().and_then(|f| f.derived.suggestions.iter().find(|s| s.id == id)).cloned() else { return };
        let mut menu = Menu::new(s.title.clone(), at);
        let movable = s.level != Level::Guide && s.running.is_none();
        if movable {
            let (id, on) = (s.id.clone(), self.picked.contains(&s.id));
            menu = menu.item(if on { "Lepas centang" } else { "Centang" }, "check", move |this, _, cx| this.toggle(&id, cx));
        }
        let (open, item) = (self.open_item.as_ref() == Some(&s.id), s.id.clone());
        menu = menu.item(if open { "Tutup rinciannya" } else { "Lihat rinciannya" }, "info", move |this, _, cx| {
            this.open_item = (!open).then(|| item.clone());
            cx.notify();
        });
        if let Some(&(node, _, _)) = self.largest_places(&s).first() {
            menu = menu
                .line()
                .item("Lihat di Jelajahi", "compass", move |this, _, cx| this.show_in_explore(node, cx))
                .item(format!("Lihat di {}", words::FILES), "folder-open", move |this, _, cx| this.reveal(node, cx))
                .item("Salin alamat", "clipboard-copy", move |this, _, cx| {
                    if let Some(path) = this.path_of(node) {
                        this.copy_text(path.display().to_string(), "Alamatnya", cx);
                    }
                });
        }
        let (id, title) = (s.id.clone(), s.title.clone());
        menu = menu.line().item("Jangan sarankan lagi", "eye-off", move |this, _, cx| this.hide(&id, &title, cx));
        if movable {
            let id = s.id.clone();
            menu = menu.danger("Pindahkan yang ini saja", "trash-2", move |this, _, cx| this.ask_clean(Some(&id), cx));
        } else if let Some(app) = &s.running {
            menu = menu.note(format!("{app} sedang terbuka. Tutup dulu, lalu pindai ulang."));
        }
        self.open_menu(menu, cx);
    }

    /// Jalan untuk memunculkan lagi saran yang pernah disembunyikan.
    fn hidden_row(&self, t: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let known = self.found.as_ref()?.derived.suggestions.iter().filter(|s| self.settings.hidden.contains_key(&s.id)).count();
        (known > 0).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_color(t.text3)
                .child(icon("eye-off", 14., t.text3))
                .child(format!("{known} saran disembunyikan."))
                .child(
                    button("munculkan", "Tampilkan lagi", None, Look::Quiet, true, t)
                        .on_click(cx.listener(|this, _, _, cx| this.show_hidden(cx))),
                )
        })
    }
}
