//! WindowsとmacOSで使う自前のタイトルバー

use gpui::{
    Context, Div, MouseButton, Stateful, Window, WindowControlArea, div, font, prelude::*, px, rgb,
    white,
};

use super::Root;

/// LinuxはOS標準の装飾を使う
pub const CUSTOM_TITLEBAR: bool = cfg!(any(target_os = "windows", target_os = "macos"));
pub(super) const HEIGHT: f32 = 80.;
const BUTTON_WIDTH: f32 = 46.;
pub(super) const CONTROLS_WIDTH: f32 = if cfg!(target_os = "windows") {
    BUTTON_WIDTH * 3.
} else {
    0.
};

/// ウィンドウを掴んで動かせる領域
pub(super) fn drag_area(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .h_full()
        .window_control_area(WindowControlArea::Drag)
        // Windowsは領域の指定だけでOSが処理する
        .when(cfg!(target_os = "macos"), |el| {
            el.on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
        })
}

impl Root {
    /// Windowsの最小化、最大化、閉じるボタン。操作はOSが処理する
    pub(super) fn render_window_controls(
        &self,
        window: &Window,
        _: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = &self.theme;
        let hover = t.on_surface.opacity(0.08);
        // Segoe Fluent Iconsの字形
        let maximize = if window.is_maximized() {
            "\u{e923}"
        } else {
            "\u{e922}"
        };
        let button = move |id: &'static str, glyph: &'static str, area: WindowControlArea| {
            div()
                .id(id)
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .w(px(BUTTON_WIDTH))
                .h_full()
                .window_control_area(area)
                .hover(move |s| {
                    if area == WindowControlArea::Close {
                        s.bg(rgb(0xc42b1c)).text_color(white())
                    } else {
                        s.bg(hover)
                    }
                })
                .child(glyph)
        };
        // Windows 10にはFluent Iconsがない
        let family = if windows_11() {
            "Segoe Fluent Icons"
        } else {
            "Segoe MDL2 Assets"
        };
        div()
            .absolute()
            .top_0()
            .right_0()
            .flex()
            .h(px(32.))
            .font(font(family))
            .text_size(px(10.))
            .child(button("minimize", "\u{e921}", WindowControlArea::Min))
            .child(button("maximize", maximize, WindowControlArea::Max))
            .child(button("close", "\u{e8bb}", WindowControlArea::Close))
    }
}

#[cfg(target_os = "windows")]
fn windows_11() -> bool {
    std::path::Path::new(r"C:\Windows\Fonts\SegoeIcons.ttf").exists()
}

#[cfg(not(target_os = "windows"))]
fn windows_11() -> bool {
    false
}
