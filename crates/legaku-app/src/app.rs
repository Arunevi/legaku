//! Keadaan aplikasi dan semua tindakannya.

use crate::config::Config;
use crate::theme::Theme;
use crate::{CloseWindow, Escape, GoClean, GoExplore, GoHistory, GoSummary, NextField, PreviousField, Rescan};
use gpui::{prelude::*, *};
use legaku_core::disk::Disk;
use legaku_core::guard::{Guard, Refusal, Target};
use legaku_core::history::History;
use legaku_core::overview::{self, Part};
use legaku_core::rules::{Category, Context as Rules, Level, Suggestion, suggest};
use legaku_core::scan::{Progress, scan};
use legaku_core::system::{self, Apps};
use legaku_core::trash::move_one;
use legaku_core::tree::{NodeId, ROOT, Tree, flag};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Summary,
    Clean,
    Explore,
    History,
}

impl Screen {
    pub const ALL: [Screen; 4] = [Screen::Summary, Screen::Clean, Screen::Explore, Screen::History];

    pub fn title(self) -> &'static str {
        match self {
            Screen::Summary => "Ringkasan",
            Screen::Clean => "Bersihkan",
            Screen::Explore => "Jelajahi",
            Screen::History => "Riwayat",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Screen::Summary => "layout-dashboard",
            Screen::Clean => "sparkles",
            Screen::Explore => "folder-open",
            Screen::History => "history",
        }
    }
}

pub enum Phase {
    /// Belum pernah memindai.
    Welcome,
    Scanning(Scanning),
    Ready,
}

pub struct Scanning {
    pub progress: Arc<Progress>,
    /// Perkiraan jumlah yang akan terbaca, untuk mengisi lingkaran kemajuan.
    pub expected: u64,
    pub started: Instant,
}

/// Hasil satu pemindaian beserta semua yang dihitung darinya.
pub struct Found {
    pub tree: Tree,
    pub suggestions: Vec<Suggestion>,
    pub disk: Disk,
    pub parts: [(Part, u64); 6],
    pub biggest: Vec<NodeId>,
    pub at: i64,
    /// Yang dipindahkan ke Tong Sampah sejak dipindai.
    pub moved: u64,
    names: RefCell<HashMap<String, Option<String>>>,
    /// Ikon asli aplikasi pemilik cache, kalau aplikasinya terpasang.
    icons: HashMap<String, Option<Arc<Image>>>,
}

impl Found {
    fn new(tree: Tree, config: &Config, guard: &Guard) -> Self {
        let mut found = Self {
            tree,
            suggestions: Vec::new(),
            disk: Disk::default(),
            parts: Part::ALL.map(|p| (p, 0)),
            biggest: Vec::new(),
            at: now(),
            moved: 0,
            names: RefCell::default(),
            icons: HashMap::new(),
        };
        found.disk = config.disk(found.tree.node(ROOT).size);
        found.rebuild(config, guard);
        found
    }

    /// Menghitung ulang semua turunan setelah ada yang dipindahkan atau dikembalikan.
    fn rebuild(&mut self, config: &Config, guard: &Guard) {
        if !config.demo {
            self.disk = config.disk(0);
        }
        self.parts = overview::parts(&self.tree, guard.home(), &self.disk);
        self.biggest = overview::biggest_folders(&self.tree, guard.home(), 5);
        let installed_name = |id: &str| self.names.borrow_mut().entry(id.to_owned()).or_insert_with(|| system::installed_name(id)).clone();
        self.suggestions = suggest(&Rules { tree: &self.tree, guard, apps: &Apps::now(), now: now(), installed_name: &installed_name });
        for owner in self.suggestions.iter().filter_map(|s| s.owner.as_ref()) {
            if !self.icons.contains_key(owner) {
                let icon = system::app_icon(owner).map(|png| Arc::new(Image::from_bytes(ImageFormat::Png, png)));
                self.icons.insert(owner.clone(), icon);
            }
        }
    }

    pub fn app_icon(&self, s: &Suggestion) -> Option<Arc<Image>> {
        self.icons.get(s.owner.as_ref()?)?.clone()
    }

    pub fn of(&self, level: Level) -> impl Iterator<Item = &Suggestion> {
        self.suggestions.iter().filter(move |s| s.level == level)
    }
    /// Perkiraan isi Tong Sampah saat ini.
    pub fn in_trash(&self) -> u64 {
        self.suggestions.iter().filter(|s| s.category == Category::Trash).map(|s| s.size).sum::<u64>() + self.moved
    }
    pub fn total(&self, level: Level) -> u64 {
        self.of(level).map(|s| s.size).sum()
    }
}

#[derive(Clone)]
pub struct PlanItem {
    pub title: String,
    pub size: u64,
    pub owner: Option<String>,
    pub targets: Vec<(NodeId, Target)>,
}

pub enum Dialog {
    Confirm { items: Vec<PlanItem>, warn_icloud: bool },
    Working { done: usize, total: usize, title: String },
    Done(Report),
}

#[derive(Default)]
pub struct Report {
    pub size: u64,
    pub count: usize,
    /// (nama, alasan)
    pub failed: Vec<(String, String)>,
    pub history_error: bool,
}

pub struct Legaku {
    pub config: Config,
    pub guard: Arc<Guard>,
    pub screen: Screen,
    pub phase: Phase,
    pub found: Option<Found>,
    pub error: Option<String>,
    pub level: Level,
    pub picked: HashSet<String>,
    pub open_item: Option<String>,
    pub folder: NodeId,
    pub focus_node: Option<(NodeId, Result<(), Refusal>)>,
    pub dialog: Option<Dialog>,
    pub history: History,
    pub notice: Option<String>,
    pub has_access: bool,
    pub list: UniformListScrollHandle,
    focus: FocusHandle,
}

impl Legaku {
    pub fn new(config: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let guard = Arc::new(Guard::new(&config.home).expect("folder rumah harus ada"));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            has_access: config.has_access(),
            history: History::open(config.history.clone()),
            config,
            guard,
            screen: Screen::Summary,
            phase: Phase::Welcome,
            found: None,
            error: None,
            level: Level::Safe,
            picked: HashSet::new(),
            open_item: None,
            folder: ROOT,
            focus_node: None,
            dialog: None,
            notice: None,
            list: UniformListScrollHandle::new(),
            focus,
        };
        if this.config.demo {
            // Membuka layar tertentu, untuk mengambil gambarnya dengan data contoh.
            let wanted = std::env::var("LEGAKU_LAYAR").unwrap_or_default();
            this.screen = Screen::ALL.into_iter().find(|s| s.title().eq_ignore_ascii_case(&wanted)).unwrap_or(Screen::Summary);
        }
        if this.has_access {
            this.start_scan(cx);
        } else {
            this.wait_for_access(cx);
        }
        this
    }

    /// Setelah izin diberikan di Pengaturan Sistem, pemindaian langsung mulai sendiri.
    fn wait_for_access(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let go_on = this.update(cx, |this, cx| {
                    if !this.config.has_access() {
                        return true;
                    }
                    this.has_access = true;
                    if matches!(this.phase, Phase::Welcome) {
                        this.start_scan(cx);
                    }
                    cx.notify();
                    false
                });
                if !go_on.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn start_scan(&mut self, cx: &mut Context<Self>) {
        if matches!(self.phase, Phase::Scanning(_)) || matches!(self.dialog, Some(Dialog::Working { .. })) {
            return;
        }
        let progress = Arc::new(Progress::default());
        let disk = self.config.disk(0);
        let expected = match &self.found {
            Some(found) => found.tree.node(ROOT).size,
            // Sekitar 15 GB milik macOS ada di volume lain yang tidak dipindai.
            None => disk.used().saturating_sub(15_000_000_000).max(1),
        };
        self.dialog = None;
        self.error = None;
        self.phase = Phase::Scanning(Scanning { progress: progress.clone(), expected, started: Instant::now() });

        let (config, guard, counting) = (self.config.clone(), self.guard.clone(), progress.clone());
        let work = cx.background_executor().spawn(async move {
            let tree = scan(&config.scan, &counting)?;
            Ok::<_, std::io::Error>(Found::new(tree, &config, &guard))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| this.finish_scan(result, cx)).ok();
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let running = this.update(cx, |this, cx| {
                    cx.notify();
                    matches!(&this.phase, Phase::Scanning(s) if Arc::ptr_eq(&s.progress, &progress))
                });
                if !running.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn finish_scan(&mut self, result: std::io::Result<Found>, cx: &mut Context<Self>) {
        match result {
            Ok(found) => {
                self.picked = found.suggestions.iter().filter(|s| s.preselected()).map(|s| s.id.clone()).collect();
                self.folder = found.tree.find(self.guard.home()).unwrap_or(ROOT);
                self.found = Some(found);
                self.focus_node = None;
                self.open_item = None;
                self.phase = Phase::Ready;
            }
            Err(e) => {
                self.phase = if self.found.is_some() { Phase::Ready } else { Phase::Welcome };
                if e.kind() != std::io::ErrorKind::Interrupted {
                    self.error = Some(format!("Pemindaian berhenti: {e}"));
                }
            }
        }
        cx.notify();
    }

    pub fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        if let Phase::Scanning(s) = &self.phase {
            s.progress.cancel();
        }
        cx.notify();
    }

    pub fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            self.screen = screen;
            self.notice = None;
            cx.notify();
        }
    }

    pub fn show_level(&mut self, level: Level, cx: &mut Context<Self>) {
        self.level = level;
        self.open_item = None;
        self.go(Screen::Clean, cx);
    }

    pub fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.picked.remove(id) {
            self.picked.insert(id.to_owned());
        }
        cx.notify();
    }

    /// Mencentang semua yang boleh dicentang di golongan ini, atau melepas semuanya.
    pub fn toggle_all(&mut self, level: Level, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        let ids: Vec<String> = found.of(level).filter(|s| s.running.is_none()).map(|s| s.id.clone()).collect();
        if ids.iter().all(|id| self.picked.contains(id)) {
            ids.iter().for_each(|id| {
                self.picked.remove(id);
            });
        } else {
            self.picked.extend(ids);
        }
        cx.notify();
    }

    /// Yang tercentang dan benar-benar bisa dipindahkan, dari semua golongan.
    pub fn chosen(&self) -> Vec<&Suggestion> {
        self.found
            .iter()
            .flat_map(|f| &f.suggestions)
            .filter(|s| self.picked.contains(&s.id) && s.running.is_none() && !s.targets.is_empty())
            .collect()
    }

    pub fn ask_clean(&mut self, cx: &mut Context<Self>) {
        let items: Vec<PlanItem> = self
            .chosen()
            .into_iter()
            .map(|s| PlanItem {
                title: s.title.clone(),
                size: s.size,
                owner: s.owner.clone(),
                targets: s.nodes.iter().copied().zip(s.targets.iter().cloned()).collect(),
            })
            .collect();
        self.ask(items, cx);
    }

    pub fn ask_remove_node(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        // Tampilan bisa ketinggalan, jadi izinnya ditanyakan lagi di sini.
        if self.guard.check_tree(&found.tree, id).is_err() {
            return;
        }
        let target = Target::from_tree(&found.tree, id);
        let item = PlanItem {
            title: found.tree.name(id).to_string_lossy().into_owned(),
            size: target.size,
            owner: None,
            targets: vec![(id, target)],
        };
        self.ask(vec![item], cx);
    }

    fn ask(&mut self, items: Vec<PlanItem>, cx: &mut Context<Self>) {
        if items.is_empty() || self.dialog.is_some() {
            return;
        }
        let home = self.guard.home();
        let synced = [home.join("Desktop"), home.join("Documents")];
        let warn_icloud = items.iter().flat_map(|i| &i.targets).any(|(_, t)| synced.iter().any(|s| t.path.starts_with(s)))
            && system::desktop_in_icloud(home);
        self.dialog = Some(Dialog::Confirm { items, warn_icloud });
        cx.notify();
    }

    /// Menjalankan rencana yang baru saja disetujui di layar konfirmasi.
    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Confirm { items, .. }) = self.dialog.take() else { return };
        let total = items.len();
        self.dialog = Some(Dialog::Working { done: 0, total, title: items[0].title.clone() });
        let (guard, bin) = (self.guard.clone(), self.config.bin.clone());
        cx.spawn(async move |this, cx| {
            let mut report = Report::default();
            for (done, item) in items.into_iter().enumerate() {
                let title = item.title.clone();
                let step = this.update(cx, |this, cx| {
                    this.dialog = Some(Dialog::Working { done, total, title });
                    cx.notify();
                });
                if step.is_err() {
                    return;
                }
                let mut moved_any = false;
                let mut problem = None;
                for (node, target) in item.targets {
                    let (guard, bin, owner) = (guard.clone(), bin.clone(), item.owner.clone());
                    let result = cx
                        .background_executor()
                        .spawn(async move { move_one(&guard, &*bin, &Apps::now(), &target, owner.as_deref()) })
                        .await;
                    match result {
                        Ok(moved) => {
                            moved_any = true;
                            report.size += moved.target.size;
                            let title = item.title.clone();
                            let saved = this.update(cx, |this, _| {
                                if let Some(found) = &mut this.found {
                                    found.tree.mark_removed(node);
                                    found.moved += moved.target.size;
                                }
                                this.history.add(&title, &moved, now()).is_ok()
                            });
                            report.history_error |= !saved.unwrap_or(false);
                        }
                        // Yang sudah hilang duluan tidak perlu dianggap gagal.
                        Err(legaku_core::trash::Failure::Refused(Refusal::Gone)) => {}
                        Err(e) => problem = Some(e.to_string()),
                    }
                }
                report.count += moved_any as usize;
                if let Some(problem) = problem {
                    report.failed.push((item.title, problem));
                }
            }
            this.update(cx, |this, cx| {
                this.refresh_found();
                this.dialog = Some(Dialog::Done(report));
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn refresh_found(&mut self) {
        let Some(found) = &mut self.found else { return };
        found.rebuild(&self.config, &self.guard);
        let known: HashSet<&str> = found.suggestions.iter().map(|s| s.id.as_str()).collect();
        self.picked.retain(|id| known.contains(id.as_str()));
        self.focus_node = None;
        while self.folder != ROOT && found.tree.node(self.folder).has(flag::REMOVED) {
            self.folder = found.tree.node(self.folder).parent;
        }
    }

    pub fn restore(&mut self, index: usize, cx: &mut Context<Self>) {
        let size = self.history.records().get(index).map_or(0, |r| r.size);
        match self.history.restore(index) {
            Ok(path) => {
                if let Some(found) = &mut self.found {
                    found.moved = found.moved.saturating_sub(size);
                }
                if let Some(found) = &mut self.found
                    && let Some(id) = found.tree.find(&path)
                {
                    found.tree.unmark_removed(id);
                }
                self.refresh_found();
                self.notice = Some("Sudah dikembalikan ke tempat asalnya.".into());
            }
            Err(e) => self.notice = Some(e),
        }
        cx.notify();
    }

    pub fn open_folder(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        if found.tree.node(id).is_dir() {
            self.folder = id;
            self.focus_node = None;
            self.list.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.go(Screen::Explore, cx);
        cx.notify();
    }

    pub fn select_node(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        self.focus_node = Some((id, self.guard.check_tree(&found.tree, id)));
        cx.notify();
    }

    pub fn reveal(&self, id: NodeId, cx: &mut Context<Self>) {
        if let Some(found) = &self.found {
            cx.reveal_path(&found.tree.path(id));
        }
    }

    pub fn open_trash(&self) {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = std::process::Command::new(opener).arg(self.config.home.join(".Trash")).spawn();
    }

    pub fn open_privacy_settings(&self, cx: &mut Context<Self>) {
        cx.open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles");
    }

    pub fn close_dialog(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.dialog, Some(Dialog::Working { .. })) {
            self.dialog = None;
            cx.notify();
        }
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Render for Legaku {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        let content = match &self.phase {
            Phase::Welcome => self.render_welcome(&t, cx).into_any_element(),
            Phase::Scanning(s) => self.render_scanning(s, &t, cx).into_any_element(),
            Phase::Ready => match self.screen {
                Screen::Summary => self.render_summary(&t, cx).into_any_element(),
                Screen::Clean => self.render_clean(&t, cx).into_any_element(),
                Screen::Explore => self.render_explore(&t, cx).into_any_element(),
                Screen::History => self.render_history(&t, cx).into_any_element(),
            },
        };
        let ready = matches!(self.phase, Phase::Ready);
        div()
            .id("legaku")
            .key_context("Legaku")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .font_family(crate::FONT)
            .text_color(t.text)
            .text_size(px(13.))
            .when(window.is_fullscreen(), |d| d.bg(t.bg))
            .on_action(cx.listener(|this, _: &Rescan, _, cx| this.start_scan(cx)))
            .on_action(cx.listener(|this, _: &Escape, _, cx| this.close_dialog(cx)))
            .on_action(cx.listener(|this, _: &GoSummary, _, cx| this.go(Screen::Summary, cx)))
            .on_action(cx.listener(|this, _: &GoClean, _, cx| this.go(Screen::Clean, cx)))
            .on_action(cx.listener(|this, _: &GoExplore, _, cx| this.go(Screen::Explore, cx)))
            .on_action(cx.listener(|this, _: &GoHistory, _, cx| this.go(Screen::History, cx)))
            .on_action(cx.listener(|this, _: &CloseWindow, window, _| {
                // Jangan tutup di tengah pemindahan ke Tong Sampah.
                if !matches!(this.dialog, Some(Dialog::Working { .. })) {
                    window.remove_window();
                }
            }))
            .on_action(|_: &NextField, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousField, window, cx| window.focus_prev(cx))
            .when(ready, |d| d.child(self.render_sidebar(&t, cx)))
            .child(div().flex_1().min_w_0().h_full().bg(t.bg).when(ready, |d| d.border_l_1().border_color(t.border)).child(content))
            .children(self.render_dialog(&t, cx))
    }
}
