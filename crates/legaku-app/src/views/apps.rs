use crate::app::{Icon, Legaku, now};
use crate::menu::Menu;
use crate::motion;
use crate::theme::Theme;
use crate::ui::{Look, button, card, heading, icon, note, page, tile};
use gpui::{prelude::*, *};
use legaku_core::apps::App as Installed;
use legaku_core::guard::Refusal;
use legaku_core::words;
use legaku_core::{fmt, system};

impl Legaku {
    pub fn installed_icon(&self, app: &Installed) -> Icon {
        self.icons.get(&*app.icon.as_ref()?.to_string_lossy())?.clone()
    }

    pub fn render_apps(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        page("aplikasi")
            .child(
                div().flex().items_center().justify_between().child(heading("Copot aplikasi", &t)).when(cfg!(windows), |d| {
                    d.child(
                        button("toko", "Aplikasi Microsoft Store", Some("external-link"), Look::Quiet, true, &t)
                            .on_click(cx.listener(|this, _, _, cx| this.attempt(system::open("ms-settings:appsfeatures"), cx))),
                    )
                }),
            )
            .child(note(
                if cfg!(windows) {
                    "Legaku membuka pencopot resmi aplikasinya, lalu menawarkan data yang ditinggalkannya. Data itu masuk Recycle Bin, jadi masih bisa dikembalikan."
                } else {
                    "Menyeret aplikasi ke Tong Sampah biasanya meninggalkan data dan cache-nya. Di sini semuanya ikut terangkat, dan masih bisa dikembalikan."
                },
                &t,
            ))
            .map(|d| match &self.apps {
                None => d.child(
                    card(&t).p(px(40.)).flex().flex_col().items_center().gap(px(14.)).child(motion::spinner(28., t.accent)).child(note("Membaca daftar aplikasi", &t)),
                ),
                Some(apps) if apps.is_empty() => {
                    d.child(card(&t).p(px(36.)).flex().flex_col().items_center().gap(px(12.)).child(tile("layout-grid", 44., t.text3, t.track)).child(note("Tidak ada aplikasi yang bisa dicopot dari sini.", &t)))
                }
                Some(apps) => {
                    let top = apps.first().map_or(1, Installed::total).max(1);
                    d.child(
                        card(&t).p(px(6.)).flex().flex_col().children(apps.iter().enumerate().map(|(i, a)| self.app_row(i, a, top, &t, cx))),
                    )
                }
            })
    }

    fn app_row(&self, i: usize, app: &Installed, top: u64, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = *t;
        let data = app.total() - app.size;
        let when = match (app.last_used, app.installed) {
            (Some(at), _) => format!("Terakhir dibuka {}", fmt::ago(at, now())),
            (None, Some(at)) => format!("Dipasang {}", fmt::ago(at, now())),
            _ => app.publisher.clone().unwrap_or_else(|| "Belum pernah tercatat dibuka".into()),
        };
        let allowed = app.allowed.is_ok();
        let when = match &app.allowed {
            Err(Refusal::Component) => "Dipakai bersama aplikasi lain".into(),
            _ => when,
        };
        let row = div()
            .id(("aplikasi", i))
            .h(px(56.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(14.))
            .rounded(px(9.))
            .hover(move |s| s.bg(t.hover))
            .child(match self.installed_icon(app) {
                Some(picture) => img(picture).size(px(36.)).flex_none().into_any_element(),
                None => tile("app-window", 36., t.accent, t.accent_soft).into_any_element(),
            })
            .child(
                div()
                    .w(px(250.))
                    .min_w_0()
                    .child(div().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(app.name.clone()))
                    .child(div().truncate().text_size(px(12.)).text_color(t.text3).child(when)),
            )
            .child(div().flex_1().h(px(6.)).rounded_full().bg(t.track).child(motion::bar(
                div().h_full().rounded_full().bg(t.accent),
                ("besar-aplikasi", i),
                app.total() as f32 / top as f32,
            )))
            .child(
                div()
                    .w(px(120.))
                    .flex_none()
                    .text_right()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(fmt::bytes(app.total())))
                    .when(data > 0, |d| {
                        d.child(div().text_size(px(11.)).text_color(t.text3).child(format!("datanya {}", fmt::bytes(data))))
                    }),
            )
            .child(button(("copot", i), "Copot", None, Look::Normal, allowed, &t).h(px(28.)).when(allowed, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(app) = this.apps.clone().and_then(|a| a.get(i).cloned()) {
                        this.ask_uninstall(&app, cx);
                    }
                }))
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, _, cx| this.app_menu(i, e.position, cx)));
        motion::stagger(div().child(row), ("baris-aplikasi", i), i)
    }

    fn app_menu(&mut self, i: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(app) = self.apps.as_ref().and_then(|a| a.get(i)).cloned() else { return };
        let mut menu = Menu::new(app.name.clone(), at);
        let path = app.path.clone();
        if let Some(path) = path.clone() {
            if cfg!(target_os = "macos") {
                let path = path.clone();
                menu = menu.item("Buka aplikasinya", "external-link", move |this, _, cx| this.attempt(system::open(&path), cx));
            }
            menu = menu.item(format!("Lihat di {}", words::FILES), "folder-open", move |_, _, cx| cx.reveal_path(&path));
        }
        if let Some(node) = app.node {
            menu = menu.item("Lihat isinya di Jelajahi", "compass", move |this, _, cx| this.open_folder(node, cx));
        }
        if let Some(data) = app.leftovers.iter().filter(|l| l.node.is_some()).max_by_key(|l| l.target.size) {
            let node = data.node;
            menu = menu.item("Lihat datanya di Jelajahi", "archive", move |this, _, cx| {
                if let Some(node) = node {
                    this.show_in_explore(node, cx);
                }
            });
        }
        let name = app.name.clone();
        menu = menu.line().item("Salin nama", "clipboard-copy", move |this, _, cx| this.copy_text(name.clone(), "Namanya", cx));
        if let Some(path) = path {
            menu =
                menu.item("Salin alamat", "clipboard-copy", move |this, _, cx| this.copy_text(path.display().to_string(), "Alamatnya", cx));
        }
        menu = menu.line();
        menu = match &app.allowed {
            Ok(()) => menu.danger("Copot aplikasi", "trash-2", move |this, _, cx| this.ask_uninstall(&app, cx)),
            Err(why) => menu.note(why.to_string()),
        };
        self.open_menu(menu, cx);
    }
}

/// Ikon kecil untuk satu jenis data aplikasi.
pub fn kind_icon(kind: legaku_core::apps::Kind, t: &Theme) -> Svg {
    use legaku_core::apps::Kind;
    let name = match kind {
        Kind::Data => "archive",
        Kind::Settings => "box",
        Kind::Cache => "refresh-cw",
        Kind::Logs => "scroll-text",
    };
    icon(name, 15., t.text3)
}
