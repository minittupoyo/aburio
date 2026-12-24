// Windowsのリリース版ではコンソールを開かない
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod api;
mod assets;
mod cache;
mod input;
mod library;
mod lyrics;
mod media;
mod model;
mod net;
mod player;
mod queue;
mod quick;
mod theme;
mod tools;
mod ui;

use std::sync::Arc;

use gpui::{
    App, AppContext, Bounds, QuitMode, TaskExt, TitlebarOptions, WindowBounds, WindowOptions,
    point, px, size,
};

fn main() -> anyhow::Result<()> {
    let api = api::Api::new()?;
    gpui_platform::application()
        .with_assets(assets::Assets)
        .with_http_client(Arc::new(net::Http::new()))
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            input::bind_keys(cx);
            if let Err(e) = cx.text_system().add_fonts(assets::fonts()) {
                eprintln!("フォントを読み込めません: {e:#}");
            }
            let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(960.), px(640.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("aburio".into()),
                    appears_transparent: ui::CUSTOM_TITLEBAR,
                    // macOSの信号ボタンをタイトルバーの中央に置く
                    traffic_light_position: Some(point(px(20.), px(33.))),
                }),
                app_id: Some("aburio".into()),
                icon: assets::app_icon(),
                ..Default::default()
            };
            cx.open_window(options, |window, cx| {
                let root = cx.new(|cx| ui::Root::new(api, window, cx));
                let focus = root.read(cx).focus.clone();
                window.focus(&focus, cx);
                root
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    Ok(())
}
