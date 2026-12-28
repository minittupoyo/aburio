//! 下部のプレイヤー

use std::{cell::Cell, rc::Rc};

use gpui::{
    AccessibleAction, AnimationExt, App, Bounds, Context, Div, Empty, FocusHandle, Hsla,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, Role, SharedString,
    SpringAnimation, Stateful, Window, canvas, div, prelude::*, px,
};

use super::{Panel, Root, Route, components::*, menu::Origin, pages::like_label};
use crate::{
    model::{CardKind, format_time},
    queue::Repeat,
    theme::{self, Theme, Type, TypeScale},
};

struct SeekDrag;
struct VolumeDrag;

fn ratio(position: Point<Pixels>, bounds: Bounds<Pixels>) -> f32 {
    let width = f32::from(bounds.size.width).max(1.);
    (f32::from(position.x - bounds.origin.x) / width).clamp(0., 1.)
}

/// 読み上げソフトからの増減操作
fn adjustable(
    el: Stateful<Div>,
    cx: &Context<Root>,
    adjust: fn(&mut Root, f64, &mut Context<Root>),
) -> Stateful<Div> {
    let act = |sign: f64| {
        let root = cx.weak_entity();
        move |_: Option<&_>, _: &mut Window, cx: &mut App| {
            root.update(cx, |this, cx| adjust(this, sign, cx)).ok();
        }
    };
    el.on_a11y_action(AccessibleAction::Increment, act(1.))
        .on_a11y_action(AccessibleAction::Decrement, act(-1.))
}

/// 親と同じ大きさの領域を記録する
pub(super) fn measure(store: Rc<Cell<Option<Bounds<Pixels>>>>) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            if store.replace(Some(bounds)) != Some(bounds) {
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn focus_ring(focus: &FocusHandle, t: &Theme, window: &Window) -> Option<Hsla> {
    (focus.is_focused(window) && window.last_input_was_keyboard()).then_some(t.secondary)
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
    pub(super) fn render_player_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = &self.theme;
        let track = self.queue.current();
        let liked = track.is_some_and(|t| self.library.is_liked(&t.id));

        let info = div()
            .flex()
            .items_center()
            .gap_3()
            .w(px(300.))
            .min_w_0()
            .when_some(track, |el, track| {
                let like = track.clone();
                let album = track
                    .album
                    .as_ref()
                    .and_then(|a| a.id.clone())
                    .map(|id| Route::Collection(CardKind::Album, id));
                // 曲名からアルバムに移動する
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
                    pressable("bar-artwork", "再生中画面を開く", 16., 16., t)
                        .flex_none()
                        .cursor_pointer()
                        .tooltip(tip("再生中画面を開く", t))
                        .on_click(cx.listener(|this, _, _, cx| this.open_now_playing(cx)))
                        .child(artwork(&track.thumb, 64., 16., t))
                        .child(measure(self.bar_artwork.clone())),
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
                                    .type_style(Type::TitleMedium)
                                    .when(album.is_some(), |el| el.hover(|s| s.underline()))
                                    .tooltip(tip(track.title.clone(), t))
                                    .child(track.title.clone()),
                            ),
                        )
                        .child(
                            self.artist_links("player-artists", &track.artists, "", cx)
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

        let progress = div()
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .type_style(Type::BodySmall)
            .text_color(t.on_surface_variant)
            .font_features(tabular_nums())
            .child(format_time(self.shown_position()))
            .child(self.seek_bar(window, cx).flex_1())
            .child(format_time(self.duration as u32));

        let extras = div()
            .flex()
            .items_center()
            .justify_end()
            .gap_1()
            .w(px(300.))
            .child(self.mute_button(cx))
            .child(self.volume_slider(window, cx).w(px(120.)))
            .child(
                toggle_button(
                    "toggle-queue",
                    "queue_music",
                    "キュー",
                    40.,
                    self.panel == Some(Panel::Queue),
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_panel(Panel::Queue, cx))),
            )
            .child(
                toggle_button(
                    "toggle-lyrics",
                    "lyrics",
                    "歌詞",
                    40.,
                    self.panel == Some(Panel::Lyrics),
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
            .rounded(px(32.))
            .bg(t.surface_container_high)
            .child(enter(
                SharedString::from(track.map_or(String::new(), |t| t.id.clone())),
                Enter::Rise,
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
                    .child(self.transport_controls(1., cx))
                    .child(progress),
            )
            .child(extras)
    }

    /// 再生、曲送り、シャッフル、リピート。`scale`はボタンの大きさの倍率
    pub(super) fn transport_controls(&self, scale: f32, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let playing = self.is_playing();
        // 再生中は角丸四角、停止中は横長の丸へ変形する
        let play_label = if playing { "一時停止" } else { "再生" };
        let play_button = operable(div().id("play"), Role::Button, play_label)
            .focus_visible(|s| s.border(px(3.)).border_color(t.on_primary))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(56. * scale))
            .bg(t.primary)
            .cursor_pointer()
            .hover(|s| s.bg(t.primary.opacity(0.9)))
            .tooltip(tip(play_label, t))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_play(cx)))
            .child(if self.is_busy() {
                loading_indicator("buffering", 32. * scale, t.on_primary).into_any_element()
            } else {
                let name = if playing {
                    "pause-fill"
                } else {
                    "play_arrow-fill"
                };
                icon(name, 32. * scale, t.on_primary).into_any_element()
            })
            .with_spring(
                "play-shape",
                SpringAnimation::new(theme::spatial_fast()).to(if playing { 1. } else { 0. }),
                move |el, v: f32| {
                    el.w(px((72. + 16. * v) * scale))
                        .rounded(px((28. - 12. * v) * scale))
                },
            );

        div()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .child(
                toggle_button(
                    "shuffle",
                    "shuffle",
                    if self.queue.shuffle {
                        "シャッフル: オン"
                    } else {
                        "シャッフル: オフ"
                    },
                    40. * scale,
                    self.queue.shuffle,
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
                    48. * scale,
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
                    48. * scale,
                    ButtonStyle::Tonal,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.next(cx))),
            )
            .child(
                toggle_button(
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
                    40. * scale,
                    self.queue.repeat != Repeat::Off,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.queue.cycle_repeat();
                    cx.notify();
                })),
            )
    }

    /// ドラッグ中はその位置の秒数
    pub(super) fn shown_position(&self) -> u32 {
        self.seeking
            .map_or(self.position, |v| f64::from(v) * self.duration) as u32
    }

    pub(super) fn seek_bar(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = &self.theme;
        let value = self.seeking.unwrap_or(if self.duration > 0. {
            (self.position / self.duration) as f32
        } else {
            0.
        });
        let colors = (t.primary, t.secondary_container);
        let phase = self.phase;
        let playing = if self.is_playing() { 1. } else { 0. };
        let state = Handle {
            dragging: self.seeking.is_some(),
            ring: focus_ring(&self.seek_focus, t, window),
        };
        let duration = self.duration;
        let bounds = self.progress_bounds.clone();
        let finish_seek = cx.listener(|this: &mut Self, _: &MouseUpEvent, _, cx| {
            if let Some(v) = this.seeking.take() {
                this.seek_to(f64::from(v) * this.duration, cx);
                cx.notify();
            }
        });
        let finish_seek = Rc::new(finish_seek);
        let finish_out = finish_seek.clone();
        let seek = operable(div().id("seek"), Role::Slider, "再生位置");
        adjustable(seek, cx, |this, sign, cx| {
            this.seek_to((this.position + 5. * sign).max(0.), cx)
        })
        .track_focus(&self.seek_focus)
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(duration)
        .aria_numeric_value(f64::from(self.shown_position()))
        .aria_value(format_time(self.shown_position()))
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
        .child(div().size_full().with_spring(
            "wave",
            SpringAnimation::new(theme::spatial_default()).to(playing),
            move |el, v: f32| {
                el.child(track_canvas(bounds, move |b, window, _| {
                    paint_wavy_progress(b, value, 3. * v, phase, colors, state, window)
                }))
            },
        ))
    }

    pub(super) fn mute_button(&self, cx: &mut Context<Self>) -> Pressable {
        let silent = self.muted || self.library.volume == 0.;
        icon_button(
            "mute",
            if silent { "volume_off" } else { "volume_up" },
            if self.muted {
                "ミュート解除"
            } else {
                "ミュート"
            },
            40.,
            ButtonStyle::Standard,
            &self.theme,
        )
        .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx)))
    }

    pub(super) fn volume_slider(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = &self.theme;
        let volume = if self.muted { 0. } else { self.library.volume };
        let volume_bounds = self.volume_bounds.clone();
        let colors = (t.primary, t.secondary_container, t.on_secondary_container);
        let state = Handle {
            dragging: false,
            ring: focus_ring(&self.volume_focus, t, window),
        };
        let slider = operable(div().id("volume"), Role::Slider, "音量");
        adjustable(slider, cx, |this, sign, cx| {
            this.set_volume(this.library.volume + 0.05 * sign as f32, cx);
            this.library.save();
        })
        .track_focus(&self.volume_focus)
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(100.)
        .aria_numeric_value(f64::from((volume * 100.).round()))
        .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
            if e.keystroke.modifiers.modified() {
                return;
            }
            let volume = this.library.volume;
            let volume = match e.keystroke.key.as_str() {
                "right" | "up" => volume + 0.05,
                "left" | "down" => volume - 0.05,
                "home" => 0.,
                "end" => 1.,
                _ => return,
            };
            this.set_volume(volume, cx);
            this.library.save();
            cx.stop_propagation();
        }))
        .h(px(48.))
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
        .child(track_canvas(volume_bounds, move |b, window, _| {
            paint_slider(b, volume, colors, state, window)
        }))
    }
}
