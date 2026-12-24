//! 下部のプレイヤー

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnimationExt, Bounds, Context, Empty, FontWeight, MouseButton, MouseDownEvent, MouseUpEvent,
    Pixels, Point, SharedString, SpringAnimation, canvas, div, prelude::*, px,
};

use super::{Panel, Root, Route, components::*, menu::Origin, pages::like_label};
use crate::{
    model::{CardKind, format_time},
    queue::Repeat,
    theme,
};

struct SeekDrag;
struct VolumeDrag;

fn ratio(position: Point<Pixels>, bounds: Bounds<Pixels>) -> f32 {
    let width = f32::from(bounds.size.width).max(1.);
    (f32::from(position.x - bounds.origin.x) / width).clamp(0., 1.)
}

/// 描画しつつ当たり判定用の領域を記録する
fn track_canvas(
    store: Rc<Cell<Bounds<Pixels>>>,
    paint: impl 'static + FnOnce(Bounds<Pixels>, &mut gpui::Window, &mut gpui::App),
) -> impl IntoElement {
    canvas(
        move |bounds, _, _| store.set(bounds),
        move |bounds, _, window, cx| paint(bounds, window, cx),
    )
    .size_full()
}

impl Root {
    pub(super) fn render_player_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = &self.theme;
        let track = self.queue.current();
        let playing = self.is_playing();
        let liked = track.is_some_and(|t| self.library.is_liked(&t.id));

        let info = div()
            .flex()
            .items_center()
            .gap_3()
            .w(px(300.))
            .min_w_0()
            .when_some(track, |el, track| {
                let like = track.clone();
                let album_tip = track
                    .album
                    .as_ref()
                    .map(|a| format!("アルバム: {}", a.name));
                let album = track
                    .album
                    .as_ref()
                    .and_then(|a| a.id.clone())
                    .map(|id| Route::Collection(CardKind::Album, id));
                // ジャケットと曲名からアルバムに移動する
                let open_album = |id: &'static str, cx: &mut Context<Self>| {
                    let route = album.clone();
                    div().id(id).when_some(route, |el, route| {
                        el.cursor_pointer().on_click(
                            cx.listener(move |this, _, _, cx| this.navigate(route.clone(), cx)),
                        )
                    })
                };
                el.on_mouse_down(
                    MouseButton::Right,
                    self.context_menu(track, Origin::List, cx),
                )
                .child(
                    open_album("bar-artwork", cx)
                        .when_some(album_tip, |el, text| el.tooltip(tip(text, t)))
                        .child(artwork(&track.thumb, 64., 16., t)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div().flex().min_w_0().child(
                                open_album("bar-title", cx)
                                    .truncate()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .when(album.is_some(), |el| el.hover(|s| s.underline()))
                                    .tooltip(tip(track.title.clone(), t))
                                    .child(track.title.clone()),
                            ),
                        )
                        .child(
                            self.artist_links(&track.artists, "", cx)
                                .text_color(t.on_surface_variant),
                        ),
                )
                .child(
                    icon_button(
                        "bar-like",
                        if liked { "favorite-fill" } else { "favorite" },
                        like_label(liked),
                        40.,
                        ButtonStyle::Standard,
                        t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.library.toggle_like(&like);
                        cx.notify();
                    })),
                )
            });

        let toggle_style = |on: bool| {
            if on {
                ButtonStyle::Tonal
            } else {
                ButtonStyle::Standard
            }
        };

        // 再生中は角丸四角、停止中は横長の丸へ変形する
        let play_button = div()
            .id("play")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(56.))
            .bg(t.primary)
            .cursor_pointer()
            .hover(|s| s.bg(t.primary.opacity(0.9)))
            .tooltip(tip(if playing { "一時停止" } else { "再生" }, t))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_play(cx)))
            .child(if self.is_busy() {
                loading_indicator("buffering", 32., t.on_primary).into_any_element()
            } else {
                let name = if playing {
                    "pause-fill"
                } else {
                    "play_arrow-fill"
                };
                icon(name, 32., t.on_primary).into_any_element()
            })
            .with_spring(
                "play-shape",
                SpringAnimation::new(theme::spatial_fast()).to(if playing { 1. } else { 0. }),
                |el, v: f32| el.w(px(72. + 16. * v)).rounded(px(28. - 12. * v)),
            );

        let controls = div()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .child(
                icon_button(
                    "shuffle",
                    "shuffle",
                    if self.queue.shuffle {
                        "シャッフル: オン"
                    } else {
                        "シャッフル: オフ"
                    },
                    40.,
                    toggle_style(self.queue.shuffle),
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.queue.toggle_shuffle();
                    cx.notify();
                })),
            )
            .child(
                icon_button(
                    "previous",
                    "skip_previous-fill",
                    "前の曲",
                    48.,
                    ButtonStyle::Tonal,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.previous(cx))),
            )
            .child(play_button)
            .child(
                icon_button(
                    "next",
                    "skip_next-fill",
                    "次の曲",
                    48.,
                    ButtonStyle::Tonal,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.next(cx))),
            )
            .child(
                icon_button(
                    "repeat",
                    if self.queue.repeat == Repeat::One {
                        "repeat_one"
                    } else {
                        "repeat"
                    },
                    match self.queue.repeat {
                        Repeat::Off => "リピート: オフ",
                        Repeat::All => "リピート: すべて",
                        Repeat::One => "リピート: 1曲",
                    },
                    40.,
                    toggle_style(self.queue.repeat != Repeat::Off),
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.queue.cycle_repeat();
                    cx.notify();
                })),
            );

        let value = self.seeking.unwrap_or(if self.duration > 0. {
            (self.position / self.duration) as f32
        } else {
            0.
        });
        let shown = self
            .seeking
            .map_or(self.position, |v| f64::from(v) * self.duration);
        let colors = (t.primary, t.secondary_container);
        let phase = self.phase;
        let amplitude = if playing { 3. } else { 0. };
        let bounds = self.progress_bounds.clone();
        let finish_seek = cx.listener(|this: &mut Self, _: &MouseUpEvent, _, cx| {
            if let Some(v) = this.seeking.take() {
                this.seek_to(f64::from(v) * this.duration, cx);
                cx.notify();
            }
        });
        let finish_seek = Rc::new(finish_seek);
        let finish_out = finish_seek.clone();
        let progress = div()
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .text_size(px(12.))
            .text_color(t.on_surface_variant)
            .font_features(tabular_nums())
            .child(format_time(shown as u32))
            .child(
                div()
                    .id("seek")
                    .flex_1()
                    .h(px(24.))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            this.seeking = Some(ratio(e.position, this.progress_bounds.get()));
                            cx.notify();
                        }),
                    )
                    .on_drag(SeekDrag, |_, _, _, cx| cx.new(|_| Empty))
                    .on_drag_move::<SeekDrag>(cx.listener(|this, e, _, cx| {
                        let e: &gpui::DragMoveEvent<SeekDrag> = e;
                        this.seeking = Some(ratio(e.event.position, e.bounds));
                        cx.notify();
                    }))
                    .on_mouse_up(MouseButton::Left, move |e, w, cx| finish_seek(e, w, cx))
                    .on_mouse_up_out(MouseButton::Left, move |e, w, cx| finish_out(e, w, cx))
                    .child(track_canvas(bounds, move |b, window, cx| {
                        paint_wavy_progress(b, value, amplitude, phase, colors, window, cx)
                    })),
            )
            .child(format_time(self.duration as u32));

        let volume = if self.muted { 0. } else { self.library.volume };
        let volume_bounds = self.volume_bounds.clone();
        let extras = div()
            .flex()
            .items_center()
            .justify_end()
            .gap_1()
            .w(px(300.))
            .child(
                icon_button(
                    "mute",
                    if volume == 0. {
                        "volume_off"
                    } else {
                        "volume_up"
                    },
                    if self.muted {
                        "ミュート解除"
                    } else {
                        "ミュート"
                    },
                    40.,
                    ButtonStyle::Standard,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx))),
            )
            .child(
                div()
                    .id("volume")
                    .w(px(120.))
                    .h(px(28.))
                    .cursor_pointer()
                    .tooltip(tip(format!("音量: {:.0}%", volume * 100.), t))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            let v = ratio(e.position, this.volume_bounds.get());
                            this.set_volume(v, cx);
                        }),
                    )
                    .on_drag(VolumeDrag, |_, _, _, cx| cx.new(|_| Empty))
                    .on_drag_move::<VolumeDrag>(cx.listener(|this, e, _, cx| {
                        let e: &gpui::DragMoveEvent<VolumeDrag> = e;
                        this.set_volume(ratio(e.event.position, e.bounds), cx);
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.library.save()),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.library.save()),
                    )
                    .child(track_canvas(volume_bounds, move |b, window, cx| {
                        paint_slider(b, volume, colors, window, cx)
                    })),
            )
            .child(
                icon_button(
                    "toggle-queue",
                    "queue_music",
                    "キュー",
                    40.,
                    toggle_style(self.panel == Some(Panel::Queue)),
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_panel(Panel::Queue, cx))),
            )
            .child(
                icon_button(
                    "toggle-lyrics",
                    "lyrics",
                    "歌詞",
                    40.,
                    toggle_style(self.panel == Some(Panel::Lyrics)),
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_panel(Panel::Lyrics, cx))),
            );

        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_4()
            .h(px(112.))
            .m_2()
            .px_4()
            .rounded(px(36.))
            .bg(t.surface_container_high)
            .child(enter(
                SharedString::from(track.map_or(String::new(), |t| t.id.clone())),
                info,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .child(controls)
                    .child(progress),
            )
            .child(extras)
    }
}
