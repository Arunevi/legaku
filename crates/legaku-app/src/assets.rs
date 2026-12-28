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
    "brain",
    "box",
    "brush-cleaning",
    "check",
    "chevron-down",
    "chevron-right",
    "circle-alert",
    "cloud",
    "code-xml",
    "compass",
    "container",
    "download",
    "external-link",
    "eye",
    "file",
    "film",
    "folder",
    "folder-open",
    "hammer",
    "hard-drive",
    "history",
    "image",
    "info",
    "layout-dashboard",
    "lock",
    "minus",
    "package",
    "refresh-cw",
    "scroll-text",
    "shield-check",
    "smartphone",
    "sparkles",
    "trash-2",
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
