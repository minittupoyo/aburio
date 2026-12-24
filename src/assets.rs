use std::{borrow::Cow, sync::Arc};

use gpui::{AssetSource, SharedString};

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        fn icon(path: &str) -> Option<&'static [u8]> {
            match path {
                $(
                    concat!("icons/", $name, ".svg") =>
                        Some(include_bytes!(concat!("../assets/icons/", $name, ".svg"))),
                )*
                _ => None,
            }
        }
    };
}

icons!(
    "home",
    "home-fill",
    "explore",
    "explore-fill",
    "library_music",
    "library_music-fill",
    "search",
    "arrow_back",
    "close",
    "play_arrow-fill",
    "pause-fill",
    "skip_next-fill",
    "skip_previous-fill",
    "shuffle",
    "repeat",
    "repeat_one",
    "volume_up",
    "volume_off",
    "favorite",
    "favorite-fill",
    "queue_music",
    "lyrics",
    "playlist_add",
    "playlist_play",
    "add",
    "delete",
    "edit",
    "music_note",
    "error",
    "chevron_left",
    "chevron_right",
    "album",
    "person",
    "settings",
    "settings-fill",
);

pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/GoogleSansFlex-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/GoogleSansFlex-Bold.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/NotoSansJP-Regular.otf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/NotoSansJP-Bold.otf")),
    ]
}

/// X11のウィンドウアイコン
pub fn app_icon() -> Option<Arc<image::RgbaImage>> {
    let icon = image::load_from_memory(include_bytes!("../assets/app/aburio.png")).ok()?;
    Some(Arc::new(icon.into_rgba8()))
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(icon(path).map(Cow::Borrowed))
    }

    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
