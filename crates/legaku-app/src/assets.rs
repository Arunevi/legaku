//! Ikon ditanam di dalam aplikasi. Semuanya dari Lucide (lisensi ISC, lihat assets/icons/LICENSE).

use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[$((concat!("icons/", $name, ".svg"), include_bytes!(concat!("../assets/icons/", $name, ".svg")))),*];
    };
}

icons!(
    "app-window",
    "archive",
    "arrow-up",
    "box",
    "brain",
    "brush-cleaning",
    "check",
    "check-check",
    "chevron-down",
    "chevron-right",
    "circle-alert",
    "clipboard-copy",
    "cloud",
    "code-xml",
    "compass",
    "container",
    "copy",
    "download",
    "external-link",
    "eye",
    "eye-off",
    "file",
    "film",
    "folder",
    "folder-open",
    "hammer",
    "hard-drive",
    "history",
    "image",
    "info",
    "layers",
    "layout-dashboard",
    "layout-grid",
    "loader-circle",
    "lock",
    "log-in",
    "minimize-2",
    "minus",
    "package",
    "refresh-cw",
    "scroll-text",
    "search",
    "shield-check",
    "smartphone",
    "sparkles",
    "square",
    "terminal",
    "trash-2",
    "trending-down",
    "trending-up",
    "undo-2",
    "wind",
    "x",
);

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS.iter().find(|(name, _)| *name == path).map(|(_, data)| Cow::Borrowed(*data)))
    }
    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(ICONS.iter().filter(|(name, _)| name.starts_with(path)).map(|(name, _)| (*name).into()).collect())
    }
}
