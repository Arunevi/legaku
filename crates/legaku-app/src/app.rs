//! Keadaan aplikasi dan semua tindakannya.

use crate::config::Config;
use crate::found::{self, Derived, Found, Growth};
use crate::menu::Menu;
use crate::settings::Settings;
use crate::theme::Theme;
use crate::*;
use legaku_core::apps::{self, App as Installed};
use legaku_core::dups::{self, Group};
use legaku_core::guard::{Guard, Refusal, Target};
use legaku_core::history::{History, State};
use legaku_core::rules::{Level, Suggestion};
use legaku_core::scan::{Progress, scan};
use legaku_core::system::{self, Apps};
use legaku_core::trash::{Failure, Moved, move_one};
use legaku_core::tree::{NodeId, ROOT, Tree, flag};
use legaku_core::words::{self, fill};
use legaku_core::{cache, fmt};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Screen {
    Summary,
    Clean,
    Explore,
    Copies,
    Apps,
    Growth,
    History,
}

impl Screen {
    pub const ALL: [Screen; 7] =
        [Screen::Summary, Screen::Clean, Screen::Explore, Screen::Copies, Screen::Apps, Screen::Growth, Screen::History];

    pub fn title(self) -> &'static str {
        match self {
            Screen::Summary => "Ringkasan",
            Screen::Clean => "Bersihkan",
            Screen::Explore => "Jelajahi",
            Screen::Copies => "Berkas kembar",
            Screen::Apps => "Copot aplikasi",
            Screen::Growth => "Yang bertambah",
            Screen::History => "Riwayat",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Screen::Summary => "layout-dashboard",
            Screen::Clean => "sparkles",
            Screen::Explore => "folder-open",
            Screen::Copies => "copy",
            Screen::Apps => "layout-grid",
            Screen::Growth => "trending-up",
            Screen::History => "history",
        }
    }
}

pub enum Phase {
    /// Belum pernah memindai.
    Welcome,
    /// Pemindaian pertama, layar penuh.
    Scanning,
    Ready,
}

pub struct Scanning {
    pub progress: Arc<Progress>,
    /// Perkiraan jumlah yang akan terbaca, untuk mengisi lingkaran kemajuan.
    pub expected: u64,
    pub started: Instant,
}

impl Scanning {
    /// Perkiraannya bisa meleset, jadi tidak pernah penuh sebelum benar-benar selesai.
    pub fn share(&self) -> f32 {
        let bytes = self.progress.bytes.load(std::sync::atomic::Ordering::Relaxed);
        (bytes as f32 / self.expected.max(1) as f32).min(0.97)
    }
}

#[derive(Clone)]
pub struct PlanItem {
    pub title: String,
    pub size: u64,
    pub targets: Vec<(Option<NodeId>, Target)>,
    pub how: How,
}

/// Cara memindahkannya. Tiap cara punya pemeriksaannya sendiri di mesin.
#[derive(Clone)]
pub enum How {
    Normal {
        owner: Option<String>,
    },
    /// Hanya kalau salinan ini masih ada dan sama persis.
    Copy {
        keep: Target,
    },
    /// Paket aplikasinya sendiri. Kalau gagal, datanya tidak ikut dipindahkan.
    #[cfg(not(windows))]
    App {
        app: Arc<Installed>,
    },
    Leftover {
        app: Arc<Installed>,
        others: Arc<Vec<Installed>>,
    },
}

pub enum Dialog {
    Confirm {
        title: String,
        text: String,
        items: Vec<PlanItem>,
        warn_icloud: bool,
        action: String,
    },
    Working {
        done: usize,
        total: usize,
        title: String,
    },
    Done(Report),
    /// Memilih data yang ikut dicopot bersama aplikasinya.
    Uninstall {
        app: Arc<Installed>,
        picked: HashSet<PathBuf>,
    },
    /// Menunggu pencopot resmi Windows selesai.
    #[cfg_attr(not(windows), allow(dead_code))]
    Waiting {
        app: Arc<Installed>,
    },
}

#[derive(Default)]
pub struct Report {
    pub size: u64,
    pub count: usize,
    /// (nama, alasan)
    pub failed: Vec<(String, String)>,
    pub history_error: bool,
}

pub enum Copies {
    Idle,
    Working(Arc<dups::Progress>),
    Ready(Vec<Group>),
}

/// Pemberitahuan singkat di bawah layar.
pub struct Toast {
    pub text: SharedString,
    pub icon: &'static str,
    pub count: usize,
}

/// Perpindahan folder yang sedang digambar di peta.
#[derive(Clone, Copy)]
pub struct Zoom {
    /// Folder yang ditinggalkan.
    pub from: NodeId,
    pub start: Instant,
}

pub type Icon = Option<Arc<Image>>;

pub struct Legaku {
    pub config: Config,
    pub guard: Arc<Guard>,
    pub settings: Settings,
    pub screen: Screen,
    pub phase: Phase,
    pub scanning: Option<Scanning>,
    pub found: Option<Found>,
    /// Hasil baru yang menunggu dialog ditutup.
    waiting: Option<Found>,
    pub error: Option<String>,
    pub level: Level,
    pub picked: HashSet<String>,
    pub open_item: Option<String>,
    pub folder: NodeId,
    pub zoom: Option<Zoom>,
    pub focus_node: Option<(NodeId, Result<(), Refusal>)>,
    pub copies: Copies,
    pub copies_from: Option<PathBuf>,
    pub copies_picked: HashSet<PathBuf>,
    pub apps: Option<Arc<Vec<Installed>>>,
    pub growth: Option<Growth>,
    pub days: i64,
    pub dialog: Option<Dialog>,
    pub menu: Option<Menu>,
    pub menu_count: usize,
    pub history: History,
    /// Keadaan tiap catatan riwayat, ditanyakan ke disk hanya saat perlu.
    pub states: Vec<State>,
    pub toast: Option<Toast>,
    toast_count: usize,
    pub has_access: bool,
    /// Ikon asli aplikasi: pemilik cache, atau alamat berkas ikonnya.
    pub icons: HashMap<String, Icon>,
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
            history: History::open(config.history()),
            settings: Settings::load(&config.settings()),
            config,
            guard,
            screen: Screen::Summary,
            phase: Phase::Welcome,
            scanning: None,
            found: None,
            waiting: None,
            error: None,
            level: Level::Safe,
            picked: HashSet::new(),
            open_item: None,
            folder: ROOT,
            zoom: None,
            focus_node: None,
            copies: Copies::Idle,
            copies_from: None,
            copies_picked: HashSet::new(),
            apps: None,
            growth: None,
            days: 7,
            dialog: None,
            menu: None,
            menu_count: 0,
            states: Vec::new(),
            toast: None,
            toast_count: 0,
            icons: HashMap::new(),
            list: UniformListScrollHandle::new(),
            focus,
        };
        if this.config.demo {
            // Membuka layar tertentu, untuk mengambil gambarnya dengan data contoh.
            let wanted = std::env::var("LEGAKU_LAYAR").unwrap_or_default();
            this.screen = Screen::ALL.into_iter().find(|s| s.title().eq_ignore_ascii_case(&wanted)).unwrap_or(Screen::Summary);
        }
        this.read_states();
        this.open_last_result(cx);
        if !this.has_access {
            this.wait_for_access(cx);
        }
        this
    }

    /// Menampilkan hasil pemakaian sebelumnya dulu, lalu memindai lagi di belakang.
    fn open_last_result(&mut self, cx: &mut Context<Self>) {
        let (config, guard) = (self.config.clone(), self.guard.clone());
        if !config.last_result().exists() {
            if self.has_access {
                self.start_scan(cx);
            }
            return;
        }
        self.phase = Phase::Scanning;
        let work = cx.background_executor().spawn(async move {
            let (tree, info) = cache::load(&config.last_result())?;
            // Hasil dari folder lain, misalnya setelah berganti disk, tidak ada gunanya.
            (tree.real_root() == config.scan.root).then(|| Found::new(tree, &config, &guard, info.time))
        });
        cx.spawn(async move |this, cx| {
            let found = work.await;
            this.update(cx, |this, cx| {
                this.phase = Phase::Welcome;
                if let Some(mut found) = found {
                    found.saved = true;
                    this.show(found, cx);
                }
                if this.has_access || this.found.is_some() {
                    this.start_scan(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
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
                    this.start_scan(cx);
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
        if self.scanning.is_some() || matches!(self.dialog, Some(Dialog::Working { .. })) {
            return;
        }
        let progress = Arc::new(Progress::default());
        let expected = match &self.found {
            Some(found) => found.tree.node(ROOT).size,
            None if cfg!(windows) => self.config.disk(0).used().max(1),
            // Sekitar 15 GB milik macOS ada di volume lain yang tidak dipindai.
            None => self.config.disk(0).used().saturating_sub(15_000_000_000).max(1),
        };
        self.error = None;
        if self.found.is_none() {
            self.phase = Phase::Scanning;
        }
        self.scanning = Some(Scanning { progress: progress.clone(), expected, started: Instant::now() });

        let (config, guard, counting, partial) = (self.config.clone(), self.guard.clone(), progress.clone(), !self.has_access);
        let work = cx.background_executor().spawn(async move {
            let tree = scan(&config.scan, &counting)?;
            let found = Found::new(tree, &config, &guard, now());
            Ok::<_, std::io::Error>((found, config, partial))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let done = this.update(cx, |this, cx| this.finish_scan(result, cx)).ok().flatten();
            // Menyimpan ke disk menyusul, supaya hasilnya tampil lebih dulu.
            if let Some((tree, config, at, used, partial)) = done {
                this.update(cx, |this, cx| this.keep_result(tree.clone(), at, cx)).ok();
                cx.background_executor().spawn(async move { found::leave_trail(&config, &tree, at, used, partial) }).await;
            }
        })
        .detach();
        // Selama hasil lama tampil, angka kemajuannya cukup diperbarui sesekali.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let running = this.update(cx, |this, cx| {
                    cx.notify();
                    this.scanning.as_ref().is_some_and(|s| Arc::ptr_eq(&s.progress, &progress))
                });
                if !running.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    #[allow(clippy::type_complexity)]
    fn finish_scan(
        &mut self,
        result: std::io::Result<(Found, Config, bool)>,
        cx: &mut Context<Self>,
    ) -> Option<(Arc<Tree>, Config, i64, u64, bool)> {
        self.scanning = None;
        cx.notify();
        match result {
            Ok((found, config, partial)) => {
                let keep = (found.tree.clone(), config, found.at, found.derived.disk.used(), partial);
                // Dialog menunjuk ke hasil yang lama, jadi yang baru menunggu sampai ditutup.
                if self.dialog.is_some() {
                    self.waiting = Some(found);
                } else {
                    self.show(found, cx);
                }
                Some(keep)
            }
            Err(e) => {
                if self.found.is_none() {
                    self.phase = Phase::Welcome;
                }
                if e.kind() != std::io::ErrorKind::Interrupted {
                    self.error = Some(format!("Pemindaian berhenti: {e}"));
                }
                None
            }
        }
    }

    /// Menampilkan hasil baru tanpa mengubah apa yang sedang dilihat pengguna.
    fn show(&mut self, found: Found, cx: &mut Context<Self>) {
        let old = self.found.take();
        let moved_to = |id: NodeId| old.as_ref().and_then(|o| found.tree.find(&o.tree.path(id)));
        match &old {
            Some(o) => {
                // Saran baru yang aman ikut tercentang; pilihan pengguna yang lain tetap.
                let known: HashSet<&str> = o.derived.suggestions.iter().map(|s| s.id.as_str()).collect();
                let fresh = found.derived.suggestions.iter().filter(|s| s.preselected() && !known.contains(s.id.as_str()));
                let fresh: Vec<String> = fresh.map(|s| s.id.clone()).collect();
                let still: HashSet<&str> = found.derived.suggestions.iter().map(|s| s.id.as_str()).collect();
                self.picked.retain(|id| still.contains(id.as_str()));
                self.picked.extend(fresh);
            }
            None => self.picked = found.derived.suggestions.iter().filter(|s| s.preselected()).map(|s| s.id.clone()).collect(),
        }
        let home = found.tree.find(self.guard.home()).unwrap_or(ROOT);
        self.folder = if old.is_some() { moved_to(self.folder).unwrap_or(home) } else { home };
        self.focus_node = self.focus_node.take().and_then(|(id, _)| moved_to(id)).map(|id| (id, self.guard.check_tree(&found.tree, id)));
        if let Copies::Ready(groups) = &mut self.copies {
            for g in groups.iter_mut() {
                let kept = g.copies[g.keep].target.path.clone();
                g.copies.retain_mut(|c| match found.tree.find(&c.target.path) {
                    Some(node) => {
                        c.node = node;
                        true
                    }
                    None => false,
                });
                g.keep = g.copies.iter().position(|c| c.target.path == kept).unwrap_or(0);
            }
            groups.retain(|g| g.copies.len() > 1);
        }
        self.zoom = None;
        self.menu = None;
        self.phase = Phase::Ready;
        self.found = Some(found);
        self.load_icons(cx);
        self.load_apps(cx);
        self.load_growth(cx);
        if matches!(self.copies, Copies::Idle) && self.screen == Screen::Copies && self.config.demo {
            self.find_copies(None, cx);
        }
        if self.config.demo {
            self.open_sample(cx);
        }
        cx.notify();
    }

    pub fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &self.scanning {
            s.progress.cancel();
        }
        cx.notify();
    }

    /// Ikon aplikasi dibaca di belakang dan muncul begitu siap.
    fn load_icons(&mut self, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        let owners = found.derived.suggestions.iter().filter_map(|s| s.owner.clone()).map(|o| (o.clone(), None));
        let files = self.apps.iter().flat_map(|a| a.iter()).filter_map(|a| {
            let icon = a.icon.clone()?;
            Some((icon.to_string_lossy().into_owned(), Some(icon)))
        });
        let mut wanted: Vec<(String, Option<PathBuf>)> = owners.chain(files).filter(|(key, _)| !self.icons.contains_key(key)).collect();
        wanted.dedup();
        for (key, _) in &wanted {
            self.icons.insert(key.clone(), None);
        }
        for some in wanted.chunks(12).map(<[_]>::to_vec) {
            let work = cx.background_executor().spawn(async move {
                some.into_iter()
                    .filter_map(|(key, file)| {
                        let png = match &file {
                            Some(file) => system::icon_of(file),
                            None => system::app_icon(&key),
                        }?;
                        Some((key, Arc::new(Image::from_bytes(ImageFormat::Png, png))))
                    })
                    .collect::<Vec<_>>()
            });
            cx.spawn(async move |this, cx| {
                let ready = work.await;
                this.update(cx, |this, cx| {
                    this.icons.extend(ready.into_iter().map(|(key, icon)| (key, Some(icon))));
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    pub fn load_apps(&mut self, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        let (tree, guard) = (found.tree.clone(), self.guard.clone());
        let work = cx.background_executor().spawn(async move { apps::list(&tree, &guard) });
        cx.spawn(async move |this, cx| {
            let list = work.await;
            this.update(cx, |this, cx| {
                this.apps = Some(Arc::new(list));
                this.load_icons(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn load_growth(&mut self, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        let (tree, guard, config) = (found.tree.clone(), self.guard.clone(), self.config.clone());
        let (at, used, days) = (found.at, found.derived.disk.used(), self.days);
        let work = cx.background_executor().spawn(async move { found::growth(&config, &guard, &tree, at, used, days) });
        cx.spawn(async move |this, cx| {
            let growth = work.await;
            this.update(cx, |this, cx| {
                // Rentangnya bisa sudah diganti selama menghitung.
                if this.days == growth.days {
                    this.growth = Some(growth);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn show_days(&mut self, days: i64, cx: &mut Context<Self>) {
        self.days = days;
        self.load_growth(cx);
        cx.notify();
    }

    pub fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            self.screen = screen;
            self.menu = None;
            if screen == Screen::History {
                self.read_states();
            }
            cx.notify();
        }
    }

    pub fn read_states(&mut self) {
        self.states = self.history.records().iter().map(History::state).collect();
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

    /// Saran di satu golongan yang tidak disembunyikan pengguna.
    pub fn suggestions(&self, level: Level) -> impl Iterator<Item = &Suggestion> {
        self.found.iter().flat_map(move |f| f.of(level)).filter(|s| !self.settings.hidden.contains_key(&s.id))
    }

    pub fn total(&self, level: Level) -> u64 {
        self.suggestions(level).map(|s| s.size).sum()
    }

    /// Mencentang semua yang boleh dicentang di golongan ini, atau melepas semuanya.
    pub fn toggle_all(&mut self, level: Level, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.suggestions(level).filter(|s| s.running.is_none()).map(|s| s.id.clone()).collect();
        if ids.iter().all(|id| self.picked.contains(id)) {
            ids.iter().for_each(|id| {
                self.picked.remove(id);
            });
        } else {
            self.picked.extend(ids);
        }
        cx.notify();
    }

    pub fn hide(&mut self, id: &str, title: &str, cx: &mut Context<Self>) {
        self.settings.hidden.insert(id.to_owned(), title.to_owned());
        self.settings.save();
        self.picked.remove(id);
        self.say(format!("\"{title}\" tidak disarankan lagi"), "eye-off", cx);
    }

    pub fn show_hidden(&mut self, cx: &mut Context<Self>) {
        self.settings.hidden.clear();
        self.settings.save();
        cx.notify();
    }

    /// Yang tercentang dan benar-benar bisa dipindahkan, dari semua golongan.
    pub fn chosen(&self) -> Vec<&Suggestion> {
        [Level::Safe, Level::Review]
            .into_iter()
            .flat_map(|l| self.suggestions(l))
            .filter(|s| self.picked.contains(&s.id) && s.running.is_none() && !s.targets.is_empty())
            .collect()
    }

    pub fn ask_clean(&mut self, only: Option<&str>, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        let chosen = match only {
            Some(id) => found.derived.suggestions.iter().filter(|s| s.id == id && s.running.is_none()).collect(),
            None => self.chosen(),
        };
        let items: Vec<PlanItem> = chosen
            .into_iter()
            .map(|s| PlanItem {
                title: s.title.clone(),
                size: s.size,
                how: How::Normal { owner: s.owner.clone() },
                targets: s.nodes.iter().map(|&n| Some(n)).zip(s.targets.iter().cloned()).collect(),
            })
            .collect();
        self.ask(items, cx);
    }

    pub fn ask_remove_node(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        // Tampilan bisa ketinggalan, jadi izinnya ditanyakan lagi di sini.
        if found.tree.node(id).has(flag::REMOVED) || self.guard.check_tree(&found.tree, id).is_err() {
            return;
        }
        let target = Target::from_tree(&found.tree, id);
        let item = PlanItem {
            title: found.tree.name(id).to_string_lossy().into_owned(),
            size: target.size,
            how: How::Normal { owner: None },
            targets: vec![(Some(id), target)],
        };
        self.ask(vec![item], cx);
    }

    fn ask(&mut self, items: Vec<PlanItem>, cx: &mut Context<Self>) {
        let size: u64 = items.iter().map(|i| i.size).sum();
        let title = match &items[..] {
            [one] => format!("Pindahkan \"{}\" ke {}?", one.title, words::BIN),
            many => format!("Pindahkan {} hal ke {}?", many.len(), words::BIN),
        };
        let text = fill(&format!(
            "Totalnya sekitar {}. Kalau berubah pikiran, kamu bisa mengembalikannya dari Riwayat selama {{sampah}} belum dikosongkan.",
            fmt::bytes(size)
        ));
        self.ask_with(title, text, fill("Pindahkan ke {sampah}"), items, cx);
    }

    fn ask_with(&mut self, title: String, text: String, action: String, items: Vec<PlanItem>, cx: &mut Context<Self>) {
        if items.is_empty() || self.dialog.is_some() || self.must_wait(cx) {
            return;
        }
        let home = self.guard.home();
        let synced = [home.join("Desktop"), home.join("Documents")];
        let warn_icloud = items.iter().flat_map(|i| &i.targets).any(|(_, t)| synced.iter().any(|s| t.path.starts_with(s)))
            && system::desktop_in_icloud(home);
        self.menu = None;
        self.dialog = Some(Dialog::Confirm { title, text, items, warn_icloud, action });
        cx.notify();
    }

    /// Hasil yang disimpan hanya untuk dilihat. Isi folder bisa sudah berubah sejak itu, jadi memindahkan
    /// menunggu pemindaian yang baru.
    fn must_wait(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.found.as_ref().is_some_and(|f| f.saved) {
            return false;
        }
        self.menu = None;
        if self.scanning.is_some() {
            self.say("Tunggu sebentar, angkanya sedang diperbarui.", "refresh-cw", cx);
        } else {
            self.say("Angkanya sudah lama. Legaku memindai dulu, lalu coba lagi.", "refresh-cw", cx);
            self.start_scan(cx);
        }
        true
    }

    // ---------- Berkas kembar ----------

    /// Mencari berkas kembar di folder rumah, atau hanya di satu folder.
    pub fn find_copies(&mut self, from: Option<NodeId>, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        if let Copies::Working(p) = &self.copies {
            p.cancel();
        }
        let progress = Arc::new(dups::Progress::default());
        self.copies = Copies::Working(progress.clone());
        self.copies_picked.clear();
        self.copies_from = from.map(|id| found.tree.path(id));
        let (tree, guard, counting) = (found.tree.clone(), self.guard.clone(), progress.clone());
        let work = cx.background_executor().spawn(async move {
            let nodes = dups::candidates(&tree, guard.home(), from);
            dups::find(&tree, &guard, &nodes, &counting)
        });
        let mine = progress.clone();
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                if matches!(&this.copies, Copies::Working(p) if Arc::ptr_eq(p, &mine)) {
                    this.copies = result.map_or(Copies::Idle, Copies::Ready);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        self.go(Screen::Copies, cx);
    }

    pub fn cancel_copies(&mut self, cx: &mut Context<Self>) {
        if let Copies::Working(p) = &self.copies {
            p.cancel();
        }
        cx.notify();
    }

    /// Mencentang satu salinan. Satu salinan di tiap kelompok selalu tersisa.
    pub fn pick_copy(&mut self, group: usize, copy: usize, cx: &mut Context<Self>) {
        let Copies::Ready(groups) = &mut self.copies else { return };
        let Some(g) = groups.get_mut(group) else { return };
        let path = g.copies[copy].target.path.clone();
        if g.copies[copy].allowed.is_err() {
            return;
        }
        if !self.copies_picked.remove(&path) {
            if copy == g.keep {
                // Yang tadinya disimpan mau dibuang, jadi simpanannya pindah ke salinan lain.
                let other = (0..g.copies.len()).find(|&i| i != copy && !self.copies_picked.contains(&g.copies[i].target.path));
                let next = other.unwrap_or(if copy == 0 { 1 } else { 0 });
                self.copies_picked.remove(&g.copies[next].target.path);
                g.keep = next;
            }
            self.copies_picked.insert(path);
        }
        cx.notify();
    }

    pub fn keep_copy(&mut self, group: usize, copy: usize, cx: &mut Context<Self>) {
        let Copies::Ready(groups) = &mut self.copies else { return };
        let Some(g) = groups.get_mut(group) else { return };
        g.keep = copy;
        for (i, c) in g.copies.iter().enumerate() {
            if i == copy {
                self.copies_picked.remove(&c.target.path);
            } else if c.allowed.is_ok() {
                self.copies_picked.insert(c.target.path.clone());
            }
        }
        cx.notify();
    }

    /// Mencentang semua salinan di semua kelompok kecuali yang disimpan, atau melepas semuanya.
    pub fn pick_all_copies(&mut self, cx: &mut Context<Self>) {
        let Copies::Ready(groups) = &self.copies else { return };
        if self.copies_picked.is_empty() {
            for g in groups {
                let extra = g.copies.iter().enumerate().filter(|(i, c)| *i != g.keep && c.allowed.is_ok());
                self.copies_picked.extend(extra.map(|(_, c)| c.target.path.clone()));
            }
        } else {
            self.copies_picked.clear();
        }
        cx.notify();
    }

    pub fn ask_copies(&mut self, cx: &mut Context<Self>) {
        let Copies::Ready(groups) = &self.copies else { return };
        let mut items = Vec::new();
        for g in groups {
            let keep = &g.copies[g.keep];
            for (i, c) in g.copies.iter().enumerate() {
                if i != g.keep && c.allowed.is_ok() && self.copies_picked.contains(&c.target.path) {
                    items.push(PlanItem {
                        title: self.friendly(&c.target.path),
                        size: c.target.size,
                        how: How::Copy { keep: keep.target.clone() },
                        targets: vec![(Some(c.node), c.target.clone())],
                    });
                }
            }
        }
        let size: u64 = items.iter().map(|i| i.size).sum();
        let text = fill(&format!(
            "Sekitar {}. Satu salinan di tiap kelompok tetap disimpan, dan isinya dibandingkan sekali lagi sampai habis sebelum yang lain dipindahkan.",
            fmt::bytes(size)
        ));
        self.ask_with(format!("Pindahkan {} salinan ke {}?", items.len(), words::BIN), text, fill("Pindahkan ke {sampah}"), items, cx);
    }

    // ---------- Aplikasi ----------

    pub fn ask_uninstall(&mut self, app: &Installed, cx: &mut Context<Self>) {
        if self.dialog.is_some() || app.allowed.is_err() || self.must_wait(cx) {
            return;
        }
        let picked = app.leftovers.iter().filter(|l| l.sure).map(|l| l.target.path.clone()).collect();
        self.menu = None;
        self.dialog = Some(Dialog::Uninstall { app: Arc::new(app.clone()), picked });
        cx.notify();
    }

    pub fn toggle_leftover(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(Dialog::Uninstall { picked, .. }) = &mut self.dialog {
            if !picked.remove(path) {
                picked.insert(path.to_owned());
            }
            cx.notify();
        }
    }

    fn leftover_items(&self, app: &Arc<Installed>, picked: &HashSet<PathBuf>) -> Vec<PlanItem> {
        let others = self.apps.clone().unwrap_or_default();
        app.leftovers
            .iter()
            .filter(|l| picked.contains(&l.target.path))
            .map(|l| PlanItem {
                title: format!("{} {}", l.kind.title(), app.name),
                size: l.target.size,
                how: How::Leftover { app: app.clone(), others: others.clone() },
                targets: vec![(l.node, l.target.clone())],
            })
            .collect()
    }

    /// Di Mac: aplikasinya dulu, lalu data yang dicentang.
    #[cfg(not(windows))]
    pub fn uninstall(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Uninstall { app, picked }) = self.dialog.take() else { return };
        let Some(path) = app.path.clone() else { return };
        let target = Target { path, inode: 0, is_dir: true, size: app.size, mtime: 0 };
        let mut items = vec![PlanItem {
            title: app.name.clone(),
            size: app.size,
            how: How::App { app: app.clone() },
            targets: vec![(app.node, target)],
        }];
        items.extend(self.leftover_items(&app, &picked));
        self.run(items, cx);
    }

    /// Di Windows: pencopot resminya dibuka, lalu ditunggu sampai catatannya hilang.
    #[cfg(windows)]
    pub fn uninstall(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Uninstall { app, picked }) = self.dialog.take() else { return };
        if self.config.demo {
            self.say("Mode contoh tidak mencopot aplikasi sungguhan", "info", cx);
            return;
        }
        self.dialog = Some(Dialog::Waiting { app: app.clone() });
        cx.notify();
        let start = {
            let app = app.clone();
            cx.background_executor().spawn(async move { apps::run_uninstaller(&app) })
        };
        cx.spawn(async move |this, cx| {
            if let Err(e) = start.await {
                let failed = vec![(app.name.clone(), e.to_string())];
                this.update(cx, |this, cx| {
                    this.dialog = Some(Dialog::Done(Report { failed, ..Default::default() }));
                    cx.notify();
                })
                .ok();
                return;
            }
            loop {
                cx.background_executor().timer(Duration::from_millis(700)).await;
                let gone = !apps::still_installed(&app);
                let (app, picked) = (app.clone(), picked.clone());
                let go_on = this.update(cx, |this, cx| {
                    // Pengguna bisa berhenti menunggu kapan saja.
                    if !matches!(&this.dialog, Some(Dialog::Waiting { app: a }) if Arc::ptr_eq(a, &app)) {
                        return false;
                    }
                    if gone {
                        this.dialog = None;
                        let items = this.leftover_items(&app, &picked);
                        if items.is_empty() {
                            this.say(format!("{} sudah dicopot", app.name), "check", cx);
                            this.start_scan(cx);
                        } else {
                            this.run(items, cx);
                        }
                    }
                    !gone
                });
                if !go_on.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    // ---------- Memindahkan dan mengembalikan ----------

    /// Menjalankan rencana yang baru saja disetujui di layar konfirmasi.
    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.dialog, Some(Dialog::Confirm { .. })) {
            return;
        }
        let Some(Dialog::Confirm { items, .. }) = self.dialog.take() else { return };
        self.run(items, cx);
    }

    fn run(&mut self, items: Vec<PlanItem>, cx: &mut Context<Self>) {
        let total = items.len();
        self.dialog = Some(Dialog::Working { done: 0, total, title: items[0].title.clone() });
        let (guard, bin) = (self.guard.clone(), self.config.bin.clone());
        cx.spawn(async move |this, cx| {
            let mut report = Report::default();
            let mut stop = false;
            for (done, item) in items.into_iter().enumerate() {
                if stop {
                    break;
                }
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
                    let (guard, bin, how) = (guard.clone(), bin.clone(), item.how.clone());
                    let result = cx.background_executor().spawn(async move { how.go(&guard, &*bin, &target) }).await;
                    match result {
                        Ok(moved) => {
                            moved_any = true;
                            report.size += moved.target.size;
                            let title = item.title.clone();
                            let saved = this.update(cx, |this, _| {
                                if let Some(found) = &mut this.found {
                                    if let Some(node) = node {
                                        found.tree_mut().mark_removed(node);
                                    }
                                    found.moved += moved.target.size;
                                }
                                this.forget(&moved);
                                this.history.add(&title, &moved, now()).is_ok()
                            });
                            report.history_error |= !saved.unwrap_or(false);
                        }
                        // Yang sudah hilang duluan tidak perlu dianggap gagal.
                        Err(Failure::Refused(Refusal::Gone)) => {}
                        Err(e) => {
                            problem = Some(e.to_string());
                            stop = item.how.required();
                        }
                    }
                }
                report.count += moved_any as usize;
                if let Some(problem) = problem {
                    report.failed.push((item.title, problem));
                }
            }
            this.update(cx, |this, cx| {
                this.refresh(cx);
                this.read_states();
                this.dialog = Some(Dialog::Done(report));
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Melepas barang yang sudah dipindahkan dari daftar berkas kembar.
    fn forget(&mut self, moved: &Moved) {
        self.copies_picked.remove(&moved.target.path);
        if let Copies::Ready(groups) = &mut self.copies {
            for g in groups.iter_mut() {
                let kept = g.copies[g.keep].target.path.clone();
                g.copies.retain(|c| !c.target.path.starts_with(&moved.target.path));
                g.keep = g.copies.iter().position(|c| c.target.path == kept).unwrap_or(0);
            }
            groups.retain(|g| g.copies.len() > 1);
        }
    }

    /// Menghitung ulang semua turunan setelah ada yang dipindahkan atau dikembalikan.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        while self.folder != ROOT && found.tree.node(self.folder).has(flag::REMOVED) {
            self.folder = found.tree.node(self.folder).parent;
        }
        self.focus_node = None;
        self.zoom = None;
        let (tree, config, guard, at) = (found.tree.clone(), self.config.clone(), self.guard.clone(), found.at);
        let work = cx.background_executor().spawn({
            let tree = tree.clone();
            async move { Derived::new(&tree, &config, &guard) }
        });
        self.keep_result(tree.clone(), at, cx);
        cx.spawn(async move |this, cx| {
            let derived = work.await;
            this.update(cx, |this, cx| {
                // Kalau pohonnya sudah berubah lagi, hitungan yang lebih baru sedang berjalan.
                if let Some(found) = &mut this.found
                    && Arc::ptr_eq(&found.tree, &tree)
                {
                    found.derived = derived;
                    let known: HashSet<&str> = found.derived.suggestions.iter().map(|s| s.id.as_str()).collect();
                    this.picked.retain(|id| known.contains(id.as_str()));
                }
                this.load_apps(cx);
                this.load_growth(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Menyimpan hasilnya untuk pemakaian berikutnya, di belakang.
    fn keep_result(&self, tree: Arc<Tree>, at: i64, cx: &mut Context<Self>) {
        if self.config.demo {
            return;
        }
        let file = self.config.last_result();
        cx.background_executor()
            .spawn(async move {
                let info = cache::Info { time: at, files: tree.node(ROOT).files as u64 };
                if let Err(e) = cache::save(&file, &tree, info) {
                    eprintln!("Hasil pindai tidak bisa disimpan: {e}");
                }
            })
            .detach();
    }

    pub fn restore(&mut self, index: usize, cx: &mut Context<Self>) {
        let size = self.history.records().get(index).map_or(0, |r| r.size);
        match self.history.restore(index, &*self.config.bin) {
            Ok(path) => {
                if let Some(found) = &mut self.found {
                    found.moved = found.moved.saturating_sub(size);
                    if let Some(id) = found.tree.find(&path) {
                        found.tree_mut().unmark_removed(id);
                    }
                }
                self.refresh(cx);
                self.say("Sudah dikembalikan ke tempat asalnya", "undo-2", cx);
            }
            Err(e) => self.say(e, "circle-alert", cx),
        }
        self.read_states();
        cx.notify();
    }

    // ---------- Menjelajah ----------

    pub fn open_folder(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        if found.tree.node(id).is_dir() {
            if self.screen == Screen::Explore && self.folder != id {
                self.zoom = Some(Zoom { from: self.folder, start: Instant::now() });
            }
            self.folder = id;
            self.focus_node = None;
            self.list.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.go(Screen::Explore, cx);
        cx.notify();
    }

    pub fn go_up(&mut self, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        if self.screen == Screen::Explore && self.folder != ROOT && self.dialog.is_none() {
            let left = self.folder;
            self.open_folder(found.tree.node(self.folder).parent, cx);
            self.select_node(left, cx);
        }
    }

    /// Membuka folder induknya di Jelajahi dengan barang ini terpilih.
    pub fn show_in_explore(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        let parent = found.tree.node(id).parent;
        self.open_folder(parent, cx);
        self.select_node(id, cx);
    }

    pub fn select_node(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let Some(found) = &self.found else { return };
        self.focus_node = Some((id, self.guard.check_tree(&found.tree, id)));
        cx.notify();
    }

    pub fn path_of(&self, id: NodeId) -> Option<PathBuf> {
        self.found.as_ref().map(|f| f.tree.path(id))
    }

    pub fn reveal(&self, id: NodeId, cx: &mut Context<Self>) {
        if let Some(path) = self.path_of(id) {
            cx.reveal_path(&path);
        }
    }

    pub fn copy_text(&mut self, text: String, what: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.say(format!("{what} disalin"), "clipboard-copy", cx);
    }

    /// Menjalankan sesuatu di sistem dan memberi tahu kalau gagal.
    pub fn attempt(&mut self, result: std::io::Result<()>, cx: &mut Context<Self>) {
        if let Err(e) = result {
            self.say(format!("Tidak bisa dibuka: {e}"), "circle-alert", cx);
        }
    }

    /// Pemberitahuan singkat yang hilang sendiri.
    pub fn say(&mut self, text: impl Into<SharedString>, icon: &'static str, cx: &mut Context<Self>) {
        self.toast_count += 1;
        let count = self.toast_count;
        let text = text.into();
        let wait = Duration::from_millis(2400 + text.len() as u64 * 25);
        self.toast = Some(Toast { text, icon, count });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                if this.toast.as_ref().is_some_and(|t| t.count == count) {
                    this.toast = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn open_trash(&mut self, cx: &mut Context<Self>) {
        let result = if cfg!(windows) { system::open("shell:RecycleBinFolder") } else { system::open(self.config.home.join(".Trash")) };
        self.attempt(result, cx);
    }

    pub fn open_privacy_settings(&self, cx: &mut Context<Self>) {
        cx.open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles");
    }

    pub fn close_dialog(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.dialog, Some(Dialog::Working { .. })) {
            self.dialog = None;
            if let Some(found) = self.waiting.take() {
                self.show(found, cx);
            }
            cx.notify();
        }
    }

    fn escape(&mut self, cx: &mut Context<Self>) {
        if self.menu.is_some() { self.close_menu(cx) } else { self.close_dialog(cx) }
    }

    pub fn busy(&self) -> bool {
        matches!(self.dialog, Some(Dialog::Working { .. }))
    }
}

impl How {
    fn go(&self, guard: &Guard, bin: &dyn legaku_core::trash::Bin, target: &Target) -> Result<Moved, Failure> {
        match self {
            How::Normal { owner } => move_one(guard, bin, &Apps::now(), target, owner.as_deref()),
            How::Copy { keep } => dups::move_copy(guard, bin, target, keep),
            #[cfg(not(windows))]
            How::App { app } => apps::move_app(guard, bin, &Apps::now(), app),
            How::Leftover { app, others } => apps::move_leftover(guard, bin, &Apps::now(), app, others, target),
        }
    }

    /// Kalau yang ini gagal, sisanya tidak dilanjutkan.
    fn required(&self) -> bool {
        match self {
            #[cfg(not(windows))]
            How::App { .. } => true,
            _ => false,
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
            Phase::Scanning => self.render_scanning(&t, window, cx).into_any_element(),
            Phase::Ready => {
                let page = match self.screen {
                    Screen::Summary => self.render_summary(&t, cx).into_any_element(),
                    Screen::Clean => self.render_clean(&t, cx).into_any_element(),
                    Screen::Explore => self.render_explore(&t, cx).into_any_element(),
                    Screen::Copies => self.render_copies(&t, cx).into_any_element(),
                    Screen::Apps => self.render_apps(&t, cx).into_any_element(),
                    Screen::Growth => self.render_growth(&t, cx).into_any_element(),
                    Screen::History => self.render_history(&t, cx).into_any_element(),
                };
                motion::rise(div().size_full().child(page), ("layar", self.screen as usize), 220, 8.).into_any_element()
            }
        };
        let ready = matches!(self.phase, Phase::Ready);
        div()
            .id("legaku")
            .key_context(if self.menu.is_some() { "Legaku Menu" } else { "Legaku" })
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .font_family(crate::FONT)
            .text_color(t.text)
            .text_size(px(13.))
            .when(window.is_fullscreen(), |d| d.bg(t.bg))
            .on_action(cx.listener(|this, _: &Rescan, _, cx| this.start_scan(cx)))
            .on_action(cx.listener(|this, _: &Escape, _, cx| this.escape(cx)))
            .on_action(cx.listener(|this, _: &GoSummary, _, cx| this.go(Screen::Summary, cx)))
            .on_action(cx.listener(|this, _: &GoClean, _, cx| this.go(Screen::Clean, cx)))
            .on_action(cx.listener(|this, _: &GoExplore, _, cx| this.go(Screen::Explore, cx)))
            .on_action(cx.listener(|this, _: &GoCopies, _, cx| this.go(Screen::Copies, cx)))
            .on_action(cx.listener(|this, _: &GoApps, _, cx| this.go(Screen::Apps, cx)))
            .on_action(cx.listener(|this, _: &GoGrowth, _, cx| this.go(Screen::Growth, cx)))
            .on_action(cx.listener(|this, _: &GoHistory, _, cx| this.go(Screen::History, cx)))
            .on_action(cx.listener(|this, _: &GoUp, _, cx| this.go_up(cx)))
            .on_action(cx.listener(|this, _: &MenuDown, _, cx| this.menu_step(true, cx)))
            .on_action(cx.listener(|this, _: &MenuUp, _, cx| this.menu_step(false, cx)))
            .on_action(cx.listener(|this, _: &MenuEnter, window, cx| this.menu_enter(window, cx)))
            .on_action(cx.listener(|this, _: &CloseWindow, window, _| {
                // Jangan tutup di tengah pemindahan ke Tong Sampah.
                if !this.busy() {
                    window.remove_window();
                }
            }))
            .on_action(|_: &NextField, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousField, window, cx| window.focus_prev(cx))
            .when(ready, |d| d.child(self.render_sidebar(&t, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .bg(t.bg)
                    .when(ready, |d| d.border_l_1().border_color(t.border))
                    .children(self.render_titlebar(&t, window, cx))
                    .child(div().flex_1().min_h_0().child(content)),
            )
            .children(self.render_dialog(&t, cx))
            .children(self.render_menu(&t, cx))
            .children(self.render_toast(&t))
    }
}
