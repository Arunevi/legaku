use crate::app::{Copies, Legaku, now};
use crate::menu::Menu;
use crate::motion;
use crate::theme::Theme;
use crate::ui::{Check, Look, button, card, checkbox, heading, icon, note, page, tile};
use gpui::{prelude::*, *};
use legaku_core::dups::Group;
use legaku_core::words::{self, fill};
use legaku_core::{fmt, system};
use std::sync::atomic::Ordering::Relaxed;

/// Kelompok yang lebih kecil tetap dihitung, hanya tidak ditampilkan sekaligus.
const SHOWN: usize = 150;

impl Legaku {
    pub fn render_copies(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let ready = matches!(&self.copies, Copies::Ready(g) if !g.is_empty());
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                page("kembar")
                    .flex_1()
                    .min_h_0()
                    .child(div().flex().items_center().justify_between().child(heading("Berkas kembar", &t)).when(
                        matches!(self.copies, Copies::Ready(_)),
                        |d| {
                            d.child(
                                button("cari-lagi", "Cari lagi", Some("refresh-cw"), Look::Normal, true, &t)
                                    .on_click(cx.listener(|this, _, _, cx| this.find_copies(None, cx))),
                            )
                        },
                    ))
                    .map(|d| match &self.copies {
                        Copies::Idle => d.child(self.copies_start(&t, cx)),
                        Copies::Working(p) => {
                            let (done, total) = (p.done.load(Relaxed), p.total.load(Relaxed));
                            let share = if total > 0 { done as f32 / total as f32 } else { 0. };
                            d.child(copies_working(share, done, total, &t, cx))
                        }
                        Copies::Ready(groups) => self.copies_list(d, groups, &t, cx),
                    }),
            )
            .when(ready, |d| d.child(self.copies_bar(&t, cx)))
    }

    fn copies_start(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        card(t)
            .p(px(40.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(16.))
            .child(tile("copy", 56., t.accent, t.accent_soft))
            .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child("Cari berkas yang tersimpan dua kali"))
            .child(
                note(
                    "Legaku membandingkan isi berkas pribadimu mulai 1 MB, bukan hanya namanya. Isinya hanya dibaca di komputer ini, dan satu salinan selalu disimpan.",
                    t,
                )
                .max_w(px(440.))
                .text_center(),
            )
            .child(
                button("cari-kembar", "Mulai cari", Some("search"), Look::Primary, true, t)
                    .h(px(38.))
                    .on_click(cx.listener(|this, _, _, cx| this.find_copies(None, cx))),
            )
    }

    fn copies_list(&self, d: Stateful<Div>, groups: &[Group], t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = *t;
        let place = self.copies_from.as_ref().map(|p| format!(" di {}", self.friendly(p))).unwrap_or_default();
        if groups.is_empty() {
            return d.child(
                card(&t)
                    .p(px(36.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .child(tile("check", 44., t.accent, t.accent_soft))
                    .child(note(format!("Tidak ada berkas kembar{place}."), &t)),
            );
        }
        let extra: u64 = groups.iter().map(Group::extra).sum();
        let picked = !self.copies_picked.is_empty();
        d.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(20.))
                .child(div().flex_1().min_w_0().child(note(
                    format!(
                        "{} kelompok{place} memakan {} lebih banyak dari yang perlu. Yang bertanda Disimpan tidak akan dipindahkan.",
                        fmt::count(groups.len() as u64),
                        fmt::bytes(extra)
                    ),
                    &t,
                )))
                .child(
                    button("semua-salinan", if picked { "Lepas semua" } else { "Centang semua salinan" }, None, Look::Quiet, true, &t)
                        .flex_none()
                        .on_click(cx.listener(|this, _, _, cx| this.pick_all_copies(cx))),
                ),
        )
        .children(groups.iter().take(SHOWN).enumerate().map(|(i, g)| motion::stagger(self.copy_group(i, g, &t, cx), ("kelompok", i), i)))
        .when(groups.len() > SHOWN, |d| {
            d.child(note(format!("{} kelompok yang lebih kecil belum ditampilkan.", fmt::count((groups.len() - SHOWN) as u64)), &t))
        })
    }

    fn copy_group(&self, index: usize, g: &Group, t: &Theme, cx: &mut Context<Self>) -> Div {
        let t = *t;
        let name = g.copies[g.keep].target.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        card(&t)
            .child(
                div()
                    .px(px(16.))
                    .pt(px(12.))
                    .pb(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(tile("copy", 32., t.accent, t.accent_soft))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(name))
                            .child(div().text_size(px(12.)).text_color(t.text2).child(format!(
                                "{} salinan, masing-masing {}",
                                g.copies.len(),
                                fmt::bytes(g.size)
                            ))),
                    )
                    .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(format!("lega {}", fmt::bytes(g.extra())))),
            )
            .child(div().pb(px(6.)).px(px(6.)).flex().flex_col().children(g.copies.iter().enumerate().map(|(i, c)| {
                let keep = i == g.keep;
                let on = self.copies_picked.contains(&c.target.path);
                let path = self.friendly(&c.target.path);
                let id = index * 1000 + i;
                let locked = c.allowed.is_err();
                div()
                    .id(("salinan", id))
                    .role(Role::CheckBox)
                    .aria_label(path.clone())
                    .focusable()
                    .tab_index(0)
                    .h(px(36.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(9.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.hover))
                    .focus_visible(move |s| s.bg(t.hover))
                    .child(if keep {
                        icon("shield-check", 18., t.accent).into_any_element()
                    } else if locked {
                        icon("lock", 18., t.text3).into_any_element()
                    } else {
                        checkbox(if on { Check::On } else { Check::Off }, &t).into_any_element()
                    })
                    .child(div().flex_1().min_w_0().truncate().text_color(if on { t.text2 } else { t.text }).child(path))
                    .child(div().flex_none().text_size(px(12.)).text_color(t.text3).child(fmt::ago(c.target.mtime, now())))
                    .when(keep, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(t.accent_soft)
                                .text_color(t.accent)
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Disimpan"),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !keep {
                            this.pick_copy(index, i, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| this.copy_menu(index, i, e.position, cx)),
                    )
            })))
    }

    fn copy_menu(&mut self, group: usize, copy: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Copies::Ready(groups) = &self.copies else { return };
        let Some((g, c)) = groups.get(group).and_then(|g| Some((g, g.copies.get(copy)?))) else { return };
        let (path, node, keep, on) = (c.target.path.clone(), c.node, copy == g.keep, self.copies_picked.contains(&c.target.path));
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut menu = Menu::new(name, at);
        if !keep {
            menu = menu.item("Simpan yang ini, centang yang lain", "shield-check", move |this, _, cx| this.keep_copy(group, copy, cx));
            if c.allowed.is_ok() {
                menu = menu.item(if on { "Lepas centang" } else { "Centang untuk dipindahkan" }, "check", move |this, _, cx| {
                    this.pick_copy(group, copy, cx)
                });
            }
        }
        let open = path.clone();
        menu = menu.line().item("Buka", "external-link", move |this, _, cx| this.attempt(system::open(&open), cx));
        #[cfg(target_os = "macos")]
        {
            let file = path.clone();
            menu = menu.item("Intip isinya", "eye", move |this, _, cx| this.attempt(system::preview(&file), cx));
        }
        menu = menu
            .item(format!("Lihat di {}", words::FILES), "folder-open", move |this, _, cx| this.reveal(node, cx))
            .item("Lihat di Jelajahi", "compass", move |this, _, cx| this.show_in_explore(node, cx))
            .item("Salin alamat", "clipboard-copy", move |this, _, cx| this.copy_text(path.display().to_string(), "Alamatnya", cx));
        if let Err(why) = &c.allowed {
            menu = menu.line().note(why.to_string());
        }
        self.open_menu(menu, cx);
    }

    fn copies_bar(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let Copies::Ready(groups) = &self.copies else { return div() };
        let picked = groups.iter().flat_map(|g| &g.copies).filter(|c| self.copies_picked.contains(&c.target.path));
        let (count, size) = picked.fold((0, 0), |(n, s), c| (n + 1, s + c.target.size));
        crate::ui::action_bar(
            if count == 0 { "Belum ada yang dipilih".into() } else { format!("{count} salinan dipilih, sekitar {}", fmt::bytes(size)) },
            "Satu salinan di tiap kelompok selalu tersisa.".into(),
            button("pindahkan-salinan", fill("Pindahkan ke {sampah}"), Some("trash-2"), Look::Primary, count > 0, t)
                .on_click(cx.listener(|this, _, _, cx| this.ask_copies(cx))),
            t,
        )
    }
}

fn copies_working(share: f32, done: u64, total: u64, t: &Theme, cx: &mut Context<Legaku>) -> impl IntoElement + use<> {
    card(t)
        .p(px(40.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(18.))
        .child(motion::spinner(34., t.accent))
        .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child(if total == 0 {
            "Mencari berkas yang ukurannya sama"
        } else {
            "Membandingkan isinya"
        }))
        .child(div().w(px(360.)).h(px(6.)).rounded_full().bg(t.track).child(motion::bar(
            div().h_full().rounded_full().bg(t.accent),
            "maju-kembar",
            share,
        )))
        .child(note(if total == 0 { " ".to_owned() } else { format!("{} dari {}", fmt::bytes(done), fmt::bytes(total)) }, t))
        .child(button("batal-kembar", "Batal", None, Look::Normal, true, t).on_click(cx.listener(|this, _, _, cx| this.cancel_copies(cx))))
}
