//! 再生中の曲を大きく表示する画面

use gpui::{AnimationExt, Context, Div, MouseButton, SpringAnimation, Window, div, prelude::*, px};

use super::{
    CUSTOM_TITLEBAR, Root, Route, components::*, menu::Origin, pages::like_label,
    player_bar::measure,
};
use crate::{
    model::{CardKind, format_time},
    theme::{self, Type, TypeScale},
};

/// 画面の高さのうちジャケット以外が使う分。曲の情報、操作、余白
const RESERVED_HEIGHT: f32 = 366.;
/// 操作ボタンが収まる幅
const MIN_WIDTH: f32 = 400.;
/// ジャケットの大きさの刻み。ウィンドウの変形中に画像を取り直し続けないようにする
const ARTWORK_STEP: f32 = 32.;

impl Root {
    pub(super) fn open_now_playing(&mut self, cx: &mut Context<Self>) {
        self.now_playing = true;
        // 開いていたパネルのタブを引き継ぐ
        self.now_tab = self.panel.unwrap_or(self.now_tab);
        self.load_lyrics(cx);
        cx.notify();
    }

    pub(super) fn close_now_playing(&mut self, cx: &mut Context<Self>) {
        self.now_playing = false;
        self.load_lyrics(cx);
        cx.notify();
    }

    fn now_playing_controls(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(self.seek_bar(window, cx).w_full())
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .type_style(Type::BodySmall)
                            .text_color(t.on_surface_variant)
                            .font_features(tabular_nums())
                            .child(format_time(self.shown_position()))
                            .child(format_time(self.duration as u32)),
                    ),
            )
            .child(self.transport_controls(4. / 3., cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.mute_button(cx))
                    .child(self.volume_slider(window, cx).flex_1()),
            )
    }

    pub(super) fn render_now_playing(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = &self.theme;
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        let panel_width = (width * 0.4).clamp(340., 560.);
        let titlebar = if CUSTOM_TITLEBAR { 80. } else { 0. };
        let size = (width - panel_width - 160.)
            .min(height - titlebar - RESERVED_HEIGHT)
            .min(640.);
        let size = ((size / ARTWORK_STEP).floor() * ARTWORK_STEP).max(192.);

        let info = self.queue.current().map(|track| {
            let like = track.clone();
            let liked = self.library.is_liked(&track.id);
            let album = track.album.as_ref().map(|album| {
                let route = album
                    .id
                    .clone()
                    .map(|id| Route::Collection(CardKind::Album, id));
                div().flex().min_w_0().child(
                    div()
                        .id("now-album")
                        .truncate()
                        .tooltip(tip(album.name.clone(), t))
                        .when_some(route, |el, route| {
                            el.cursor_pointer().hover(|s| s.underline()).on_click(
                                cx.listener(move |this, _, _, cx| this.navigate(route.clone(), cx)),
                            )
                        })
                        .child(album.name.clone()),
                )
            });
            let (from, to) = (self.bar_artwork.clone(), self.now_artwork.clone());
            let thumb = track.thumb.clone();
            let theme = *t;
            // 下部のプレイヤーのジャケットが広がる
            let hero = div()
                .relative()
                .size(px(size))
                .child(measure(to.clone()))
                .child(
                    div().absolute().with_spring(
                        "now-artwork",
                        SpringAnimation::new(theme::spatial_default())
                            .to(1.)
                            .from(0.),
                        move |el, v: f32| {
                            let Some((from, to)) = from.get().zip(to.get()) else {
                                return el.opacity(0.);
                            };
                            let start = f32::from(from.size.width);
                            let rest = 1. - v;
                            el.left((from.left() - to.left()) * rest)
                                .top((from.top() - to.top()) * rest)
                                .child(scaled_artwork(
                                    &thumb,
                                    size,
                                    start + (size - start) * v,
                                    16. + 12. * v,
                                    &theme,
                                ))
                        },
                    ),
                );
            let details = div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div().flex().min_w_0().child(
                                        div()
                                            .id("now-title")
                                            .truncate()
                                            .type_style(Type::HeadlineMedium)
                                            .tooltip(tip(track.title.clone(), t))
                                            .child(track.title.clone()),
                                    ),
                                )
                                .child(
                                    self.artist_links("now-artists", &track.artists, "", cx)
                                        .type_style(Type::BodyLarge),
                                )
                                .children(album.map(|el| el.text_color(t.on_surface_variant))),
                        )
                        .child(
                            icon_button(
                                "now-like",
                                if liked { "favorite-fill" } else { "favorite" },
                                like_label(liked),
                                48.,
                                ButtonStyle::Tonal,
                                t,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.library.toggle_like(&like);
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .child(self.now_playing_controls(window, cx));
            div()
                .flex()
                // ジャケットを手前に描くため、後ろに置いて逆順に並べる
                .flex_col_reverse()
                .gap_4()
                .w(px(size.max(MIN_WIDTH)))
                .on_mouse_down(
                    MouseButton::Right,
                    self.context_menu(track, Origin::List, cx),
                )
                .child(enter("now-enter", Enter::Rise, details))
                .child(div().flex().justify_center().child(hero))
        });

        // プレイヤーのリンクとIDが重ならないようにする
        div()
            .id("now-playing")
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .children(info)
                    .child(
                        div().absolute().top_4().left_4().child(
                            icon_button(
                                "now-close",
                                "close",
                                "再生中画面を閉じる",
                                48.,
                                ButtonStyle::Standard,
                                t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.close_now_playing(cx))),
                        ),
                    ),
            )
            .child(
                self.render_panel(self.now_tab, cx)
                    .w(px(panel_width))
                    .when(!CUSTOM_TITLEBAR, |el| el.mt_2())
                    .mr_2(),
            )
    }
}
