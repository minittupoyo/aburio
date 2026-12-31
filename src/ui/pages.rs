//! ナビゲーションレール、各ページ、サイドパネル

use std::{ops::Range, time::Instant};

use gpui::{
    AnimationExt, AnyElement, Context, Div, Focusable, HighlightStyle, InteractiveText,
    MouseButton, Pixels, Role, SharedString, SpringAnimation, StyledText, UnderlineStyle, canvas,
    div, prelude::*, px, rgb,
};

use super::{
    Content, Panel, Root, Route, UNAVAILABLE,
    components::*,
    menu::Origin,
    playlist::Dialog,
    titlebar::{self, CUSTOM_TITLEBAR, drag_area},
};
use crate::{
    lyrics::{self, Lyrics},
    model::{Artist, Card, CardKind, Link, Shelf, Track, format_time},
    theme::{self, Type, TypeScale},
};

pub(super) const CARD_SIZE: f32 = 160.;
const CARD_GAP: f32 = 8.;
const ROW_HEIGHT: f32 = 64.;
const ROW_GAP: f32 = 2.;

/// 上端が画面の`top`にある一覧で描画する行。前後に余分を持つ
fn visible_rows(top: Pixels, height: Pixels, count: usize) -> Range<usize> {
    const OVERSCAN: usize = 4;
    let at = |y: Pixels| (f32::from(y).max(0.) / (ROW_HEIGHT + ROW_GAP)) as usize;
    let start = at(-top).saturating_sub(OVERSCAN).min(count);
    start..(at(height - top) + 1 + OVERSCAN).min(count)
}
/// 余白を含むカード1枚分の横幅
const CARD_STEP: f32 = CARD_SIZE + 16. + CARD_GAP;

/// 名前を1つの文字列にまとめ、それぞれの範囲と返す
fn join_artists(artists: &[Link], suffix: &str) -> (String, Vec<Range<usize>>) {
    let mut text = String::new();
    let mut ranges = Vec::new();
    for artist in artists {
        if !text.is_empty() {
            text.push('、');
        }
        let start = text.len();
        text.push_str(&artist.name);
        ranges.push(start..text.len());
    }
    if !suffix.is_empty() {
        if !text.is_empty() {
            text.push_str(" • ");
        }
        text.push_str(suffix);
    }
    (text, ranges)
}

/// `scrolled`だけ横に送った幅`width`の棚で描画するカード。前後に1枚ずつ余分を持つ
fn visible_cards(scrolled: Pixels, width: Pixels, count: usize) -> Range<usize> {
    let at = |x: Pixels| (f32::from(x).max(0.) / CARD_STEP) as usize;
    let start = at(scrolled).saturating_sub(1).min(count);
    start..(at(scrolled + width) + 2).min(count)
}

/// 3行に収まらなそうか。全角は半角2文字分で数える
fn is_long(text: &str) -> bool {
    let width: usize = text.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum();
    width > 120 || text.trim().lines().count() > 3
}

pub(super) fn like_label(liked: bool) -> &'static str {
    if liked {
        "お気に入りから削除"
    } else {
        "お気に入りに追加"
    }
}

/// 読み上げ用の曲の名前
fn row_label(track: &Track) -> String {
    format!("{} {}", track.title, track.artist_names())
}

/// 曲の一覧の種類
#[derive(Clone, Copy)]
pub(super) enum ListKind {
    Plain,
    Playlist(u64),
    History,
}

impl Root {
    pub(super) fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = &self.theme;
        let current = self.pages.first().map(|p| &p.route);
        let items = [
            (Route::Home, "home", "ホーム"),
            (Route::Explore, "explore", "探索"),
            (Route::Library, "library_music", "ライブラリ"),
            (Route::Settings, "settings", "設定"),
        ];
        div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .gap_1()
            .w(px(96.))
            .pb_1()
            .when(!CUSTOM_TITLEBAR, |el| el.pt_6())
            .children(items.into_iter().map(|(route, name, label)| {
                let selected = current == Some(&route);
                let (name, color) = if selected {
                    (format!("{name}-fill"), t.on_secondary_container)
                } else {
                    (name.to_string(), t.on_surface_variant)
                };
                let pill = t.secondary_container;
                let label_color = if selected {
                    t.secondary
                } else {
                    t.on_surface_variant
                };
                let hover = t.on_surface.opacity(0.08);
                pressable(label, label, 16., 16., t)
                    .inner_ring()
                    .role(Role::Tab)
                    .aria_selected(selected)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .py_1()
                    .w_full()
                    .cursor_pointer()
                    .when(route == Route::Settings, |el| el.mt_auto())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.show_root(route.clone(), cx);
                    }))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(56.))
                            .h(px(32.))
                            .rounded(px(16.))
                            .group_hover(PRESSABLE_GROUP, move |s| s.bg(hover))
                            .child(
                                div()
                                    .absolute()
                                    .h_full()
                                    .rounded(px(16.))
                                    .bg(pill)
                                    .with_spring(
                                        SharedString::from(format!("pill-{label}")),
                                        SpringAnimation::new(theme::spatial_fast())
                                            .to(if selected { 1. } else { 0. }),
                                        |el, v: f32| el.w(px(56. * v.max(0.))),
                                    ),
                            )
                            .child(icon(&name, 24., color)),
                    )
                    .child(
                        div()
                            .type_style(if selected {
                                Type::LabelMediumEmphasized
                            } else {
                                Type::LabelMedium
                            })
                            .text_color(label_color)
                            .child(label),
                    )
            }))
    }

    pub(super) fn render_content(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = &self.theme;
        let page = self.page();
        let body = match &page.content {
            Content::Loading => div()
                .flex()
                .justify_center()
                .pt(px(120.))
                .child(loading_indicator("page-loading", 56., t.primary))
                .into_any_element(),
            Content::Error(error) => self.render_error(error, cx),
            Content::Home(home) => div()
                .flex()
                .flex_col()
                .gap_8()
                .when(!home.quick.is_empty(), |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(headline("クイックピック"))
                            .child(self.track_list("quick", &home.quick, ListKind::Plain, cx)),
                    )
                })
                .children(self.shelves(&home.shelves, cx))
                .into_any_element(),
            Content::Explore(explore) => div()
                .flex()
                .flex_col()
                .gap_8()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(headline("ムードとジャンル"))
                        .child(div().flex().flex_wrap().gap_2().children(
                            explore.genres.iter().map(|genre| {
                                let route = Route::Genre(genre.id.clone(), genre.name.clone());
                                pressable(
                                    SharedString::from(genre.id.clone()),
                                    genre.name.clone(),
                                    20.,
                                    8.,
                                    t,
                                )
                                .flex()
                                .items_center()
                                .gap_2()
                                .h(px(40.))
                                .px_4()
                                .bg(t.surface_container_high)
                                .cursor_pointer()
                                .hover(|s| s.bg(t.surface_container_highest))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.navigate(route.clone(), cx)
                                }))
                                .child(div().size(px(12.)).rounded(px(4.)).bg(rgb(genre.color)))
                                .child(genre.name.clone())
                            }),
                        )),
                )
                .children(self.shelves(&explore.shelves, cx))
                .into_any_element(),
            Content::Genre(shelves) => {
                let title = match &page.route {
                    Route::Genre(_, name) => name.clone(),
                    _ => String::new(),
                };
                div()
                    .flex()
                    .flex_col()
                    .gap_8()
                    .child(headline(title))
                    .children(self.shelves(shelves, cx))
                    .into_any_element()
            }
            Content::Search(results) => div()
                .flex()
                .flex_col()
                .gap_8()
                .when(
                    results.tracks.is_empty() && results.shelves.is_empty(),
                    |el| el.child("見つかりませんでした"),
                )
                .when(!results.tracks.is_empty(), |el| {
                    let top: Vec<_> = results.tracks.iter().take(8).cloned().collect();
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(headline("曲"))
                            .child(self.track_list("songs", &top, ListKind::Plain, cx)),
                    )
                })
                .children(self.shelves(&results.shelves, cx))
                .into_any_element(),
            Content::Collection(c) => {
                let radius = if c.kind == CardKind::Artist {
                    100.
                } else {
                    28.
                };
                let artist = match &page.route {
                    Route::Collection(CardKind::Artist, id) => Some(Artist {
                        id: id.clone(),
                        name: c.title.clone(),
                        thumb: c.thumb.clone(),
                    }),
                    _ => None,
                };
                let url = match &page.route {
                    Route::Collection(kind, id) => Some(kind.url(id)),
                    Route::ArtistSongs(id, _) => Some(CardKind::Playlist.url(id)),
                    _ => None,
                };
                let header = div()
                    .flex()
                    .gap_6()
                    // アーティストは概要を展開しても画像が動かないように上で揃える
                    .map(|el| {
                        if c.kind == CardKind::Artist {
                            el.items_start()
                        } else {
                            el.items_end()
                        }
                    })
                    .child(artwork(&c.thumb, 200., radius, t))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_3()
                            .child(
                                div()
                                    .type_style(Type::DisplaySmall)
                                    .line_clamp(2)
                                    .child(c.title.clone()),
                            )
                            .child(
                                self.artist_links("header-artists", &c.artists, &c.subtitle, cx)
                                    .text_color(t.on_surface_variant),
                            )
                            .when(!c.description.is_empty(), |el| {
                                el.child(self.description(&c.description, cx))
                            })
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .when(!c.playable().is_empty(), |el| {
                                        el.child(self.play_buttons(c.playable(), cx))
                                    })
                                    .when_some(artist, |el, artist| {
                                        el.child(self.favorite_button(artist, cx))
                                    })
                                    .when_some(url, |el, url| {
                                        el.child(
                                            icon_button(
                                                "copy-url",
                                                "link",
                                                "URLをコピー",
                                                56.,
                                                ButtonStyle::Tonal,
                                                t,
                                            )
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    this.copy_url(url.clone(), cx)
                                                }),
                                            ),
                                        )
                                    }),
                            ),
                    );
                div()
                    .flex()
                    .flex_col()
                    .gap_8()
                    .child(header)
                    .when(
                        self.library.settings.hide_videos
                            && c.kind == CardKind::Playlist
                            && c.tracks.is_empty(),
                        |el| el.child("動画を非表示にしているため、表示できる曲がありません"),
                    )
                    .child(self.track_list("collection", &c.tracks, ListKind::Plain, cx))
                    .when_some(c.all_songs.clone(), |el, id| {
                        let route = Route::ArtistSongs(id, c.title.clone());
                        el.child(
                            div().flex().justify_center().child(
                                button(
                                    "all-songs",
                                    "queue_music",
                                    "すべての曲を表示",
                                    ButtonSize::Small,
                                    ButtonStyle::Tonal,
                                    t,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| this.navigate(route.clone(), cx),
                                )),
                            ),
                        )
                    })
                    .children(self.shelves(&c.shelves, cx))
                    .into_any_element()
            }
            Content::Library => self.render_library(cx),
            Content::Settings => self.render_settings(cx),
            Content::Playlist(id) => self.render_playlist(*id, cx),
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .when(!CUSTOM_TITLEBAR, |el| el.mt_2())
            .mr_2()
            .rounded(px(28.))
            .bg(t.surface)
            .when(!CUSTOM_TITLEBAR, |el| el.child(self.render_top_bar(cx)))
            .child(
                div()
                    .id(("page", page.id as usize))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_focus(&self.page_focus)
                    .on_any_mouse_down(keep_default_focus)
                    .track_scroll(&page.scroll.handle)
                    .on_scroll(page.scroll.listener())
                    // 横方向の操作で縦に動かないようにする
                    .restrict_scroll_to_axis()
                    .px_8()
                    .map(|el| {
                        if CUSTOM_TITLEBAR {
                            el.pt_6()
                        } else {
                            el.pt_2()
                        }
                    })
                    .pb_8()
                    .child({
                        let loaded = !matches!(page.content, Content::Loading);
                        let id = page.id as usize * 2 + usize::from(loaded);
                        enter(("page-enter", id), self.motion, div().child(body))
                    }),
            )
    }

    /// 自前のタイトルバーでは全幅に置き、余白をドラッグ領域にする
    pub(super) fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = &self.theme;
        div()
            .flex()
            .flex_none()
            .items_center()
            .map(|el| {
                if CUSTOM_TITLEBAR {
                    // レールの幅と本文の余白に左端を揃える
                    el.h(px(titlebar::HEIGHT))
                        .child(drag_area("drag-start").flex_none().w(px(128.)))
                } else {
                    el.px_6().py_3()
                }
            })
            .child(
                div()
                    .flex_none()
                    .child(
                        icon_button("back", "arrow_back", "戻る", 48., ButtonStyle::Standard, t)
                            .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                    )
                    .with_spring(
                        "back-slot",
                        SpringAnimation::new(theme::spatial_fast()).to(if self.pages.len() > 1 {
                            1.
                        } else {
                            0.
                        }),
                        |el, v: f32| {
                            el.w(px(56. * v.max(0.)))
                                .opacity(v.clamp(0., 1.))
                                // フォーカスの枠が切れないように、伸縮中だけ隠す
                                .when(v < 0.999, |el| el.overflow_hidden())
                                .when(v < 0.001, |el| el.invisible())
                        },
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .max_w(px(640.))
                    .h(px(56.))
                    .px_5()
                    .rounded(px(28.))
                    .bg(t.surface_container_high)
                    .type_style(Type::BodyLarge)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            window.focus(&this.input.focus_handle(cx), cx);
                            window.prevent_default();
                        }),
                    )
                    .child(icon("search", 24., t.on_surface_variant))
                    .child(div().flex_1().min_w_0().child(self.input.clone()))
                    .when(!self.input.read(cx).is_empty(), |el| {
                        el.pr_2().child(
                            icon_button(
                                "clear",
                                "close",
                                "入力を消去",
                                40.,
                                ButtonStyle::Standard,
                                t,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.input.update(cx, |input, cx| input.clear(window, cx));
                                    window.focus(&this.input.focus_handle(cx), cx);
                                },
                            )),
                        )
                    }),
            )
            .when(CUSTOM_TITLEBAR, |el| {
                el.child(drag_area("drag-end").flex_1().min_w(px(48.)))
                    .child(div().flex_none().w(px(titlebar::CONTROLS_WIDTH)))
            })
    }

    /// 長い概要は3行で切り、展開できるようにする
    fn description(&self, text: &str, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let page = self.page();
        let expanded = page.expanded;
        let long = is_long(text);
        let body = div().text_color(t.on_surface_variant);
        let body = if long {
            let full = SharedString::from(text.to_string());
            // 行数の制限は段落ごとに効くので、改行をまとめる
            let joined: Vec<_> = text.split_whitespace().collect();
            let joined = SharedString::from(joined.join(" "));
            let heights = page.description_heights.clone();
            body.overflow_hidden()
                .with_spring(
                    ("description", page.id as usize),
                    SpringAnimation::new(theme::spatial_default()).to(if expanded {
                        1.
                    } else {
                        0.
                    }),
                    move |el, v: f32| {
                        let v = v.clamp(0., 1.);
                        let closed = v < 0.001;
                        let index = usize::from(!closed);
                        let store = heights.clone();
                        let text = div().relative().flex_none();
                        let text = if closed {
                            text.line_clamp(3).text_ellipsis().child(joined.clone())
                        } else {
                            text.child(full.clone())
                        };
                        let measure = canvas(
                            move |bounds, _, _| store[index].set(bounds.size.height),
                            |_, _, _, _| {},
                        );
                        let text = text.child(measure.absolute().top_0().left_0().size_full());
                        // 開閉の途中だけ高さを固定する
                        let from = heights[0].get();
                        let to = heights[1].get().max(from);
                        el.when(!closed && v < 0.999, |el| el.h(from + (to - from) * v))
                            .child(text)
                    },
                )
                .into_any_element()
        } else {
            body.child(text.to_string()).into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(body)
            .when(long, |el| {
                el.child(
                    // 文字の左端を本文に揃える
                    div().flex().ml(px(-16.)).child(
                        button(
                            "description-toggle",
                            None,
                            if expanded {
                                "閉じる"
                            } else {
                                "もっと見る"
                            },
                            ButtonSize::Small,
                            ButtonStyle::Text,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(page) = this.pages.last_mut() {
                                page.expanded = !page.expanded;
                                cx.notify();
                            }
                        })),
                    ),
                )
            })
    }

    fn render_error(&self, error: &str, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.theme;
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .pt(px(96.))
            .child(icon("error", 48., t.error))
            .child(headline("読み込めませんでした"))
            .child(
                div()
                    .max_w(px(560.))
                    .text_color(t.on_surface_variant)
                    .child(error.to_string()),
            )
            .child(
                button(
                    "retry",
                    "repeat",
                    "再試行",
                    ButtonSize::Small,
                    ButtonStyle::Tonal,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.load_page(cx))),
            )
            .into_any_element()
    }

    fn render_library(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.theme;
        let section = |title: &'static str,
                       empty: &'static str,
                       list: &[Track],
                       kind: ListKind,
                       cx: &mut _| {
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(headline(title))
                .map(|el| {
                    if list.is_empty() {
                        el.child(div().text_color(t.on_surface_variant).child(empty))
                    } else {
                        el.child(self.track_list(title, list, kind, cx))
                    }
                })
        };
        div()
            .flex()
            .flex_col()
            .gap_8()
            .child(self.render_playlists(cx))
            .child(self.render_favorite_artists(cx))
            .child(section(
                "お気に入りの曲",
                "ハートを押した曲がここに表示されます",
                &self.library.likes,
                ListKind::Plain,
                cx,
            ))
            .child(section(
                "最近再生した曲",
                "まだ再生した曲はありません",
                &self.library.history,
                ListKind::History,
                cx,
            ))
            .into_any_element()
    }

    fn render_favorite_artists(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let list = if self.library.artists.is_empty() {
            div()
                .text_color(t.on_surface_variant)
                .child("お気に入りに追加したアーティストがここに表示されます")
        } else {
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(self.library.artists.iter().map(|artist| {
                    let card = Card {
                        kind: CardKind::Artist,
                        id: artist.id.clone(),
                        title: artist.name.clone(),
                        artists: Vec::new(),
                        subtitle: "アーティスト".into(),
                        thumb: artist.thumb.clone(),
                    };
                    self.card(&card, cx)
                }))
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(headline("お気に入りのアーティスト"))
            .child(list)
    }

    fn favorite_button(&self, artist: Artist, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (name, label) = if self.library.is_favorite_artist(&artist.id) {
            ("favorite-fill", "お気に入りから削除")
        } else {
            ("favorite", "お気に入りに追加")
        };
        button(
            "favorite-artist",
            name,
            label,
            ButtonSize::Medium,
            ButtonStyle::Tonal,
            &self.theme,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.library.toggle_artist(artist.clone());
            this.library.save();
            cx.notify();
        }))
    }

    pub(super) fn remove_from_history(&mut self, id: &str, cx: &mut Context<Self>) {
        self.library.remove_history(id);
        self.library.save();
        cx.notify();
    }

    /// M3 Expressiveのセグメントリスト。両端だけ大きく丸める
    pub(super) fn track_list(
        &self,
        id: &'static str,
        tracks: &[Track],
        kind: ListKind,
        cx: &mut Context<Self>,
    ) -> Div {
        let shared = std::rc::Rc::new(tracks.to_vec());
        let in_order = matches!(
            self.page().route,
            Route::Collection(..) | Route::ArtistSongs(..) | Route::Playlist(_)
        );
        // 画面内の行だけを描画し、残りは余白にする
        let count = tracks.len();
        let scroll = self.page().scroll.handle.clone();
        let top = self
            .page()
            .list_tops
            .borrow_mut()
            .entry(id)
            .or_default()
            .clone();
        // 位置が分かるまでは先頭から描画する
        let visible = visible_rows(
            top.get().map_or(px(0.), |top| top + scroll.offset().y),
            self.viewport.height,
            count,
        );
        let spacer = |rows: usize| {
            (rows > 0).then(|| {
                div()
                    .flex_none()
                    .h(px(rows as f32 * (ROW_HEIGHT + ROW_GAP) - ROW_GAP))
            })
        };
        let measure = canvas(
            move |bounds, window, _| {
                let measured = Some(bounds.top() - scroll.offset().y);
                if top.replace(measured) != measured {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let rows = tracks[visible.clone()]
            .iter()
            .zip(visible.clone())
            .map(|(track, i)| {
                let all = shared.clone();
                self.track_row((id, i), track, kind, cx)
                    .map(|el| match kind {
                        ListKind::Playlist(playlist) => {
                            self.reorderable(el, playlist, i, track, cx)
                        }
                        _ => el,
                    })
                    .edges(i == 0, i + 1 == tracks.len())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if all[i].unavailable {
                            this.notify_message(UNAVAILABLE, cx);
                        } else if in_order {
                            let (tracks, index) = match &this.page().content {
                                Content::Collection(c) => {
                                    let list = c.playable();
                                    let found = list.iter().position(|t| t.id == all[i].id);
                                    found.map_or((all.to_vec(), i), |at| (list.to_vec(), at))
                                }
                                _ => (all.to_vec(), i),
                            };
                            this.play_tracks(tracks, index, cx);
                        } else {
                            // 1曲だけのキューはその曲のラジオで補充される
                            this.play_tracks(vec![all[i].clone()], 0, cx);
                        }
                    }))
            });
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .child(measure)
            .children(spacer(visible.start))
            .children(rows)
            .children(spacer(count - visible.end))
    }

    fn track_row(
        &self,
        id: (&'static str, usize),
        track: &Track,
        kind: ListKind,
        cx: &mut Context<Self>,
    ) -> Pressable {
        let t = &self.theme;
        let current = self.queue.current().is_some_and(|c| c.id == track.id);
        let liked = self.library.is_liked(&track.id);
        let (bg, fg, sub) = if current {
            (
                t.secondary_container,
                t.on_secondary_container,
                t.on_secondary_container,
            )
        } else {
            (t.surface_container, t.on_surface, t.on_surface_variant)
        };
        let group = SharedString::from(format!("{}-{}", id.0, id.1));
        let album = track.album.clone();
        let (like_track, queue_track) = (track.clone(), track.clone());
        let add_track = track.clone();
        let index = id.1;
        // 狭いときはメニューだけにする
        let panel = if self.panel.is_some() { 348. } else { 0. };
        let roomy = self.viewport.width > px(1200. + panel);
        let origin = match kind {
            ListKind::Plain => Origin::List,
            ListKind::Playlist(p) => Origin::Playlist(p, index),
            ListKind::History => Origin::History,
        };
        let remove_id = matches!(kind, ListKind::History).then(|| track.id.clone());

        let link =
            |key: &'static str, text: String, route: Option<Route>, cx: &mut Context<Self>| {
                div()
                    .id((key, id.1))
                    .truncate()
                    .text_color(sub)
                    .tooltip(tip(text.clone(), t))
                    .when_some(route, |el, route| {
                        el.cursor_pointer()
                            .hover(|s| s.underline())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.navigate(route.clone(), cx);
                            }))
                    })
                    .child(text)
            };

        segment(group.clone(), t)
            .operable(Role::Button, row_label(track), 16.)
            .selected_shape(current)
            .aria_selected(current)
            .group(group.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap_4()
            .h(px(ROW_HEIGHT))
            .px_3()
            .bg(bg)
            .text_color(fg)
            .map(|el| {
                if track.unavailable {
                    el.opacity(0.4)
                } else {
                    el.cursor_pointer()
                }
            })
            .hover(move |s| {
                s.bg(if current {
                    bg
                } else {
                    t.surface_container_high
                })
            })
            .on_mouse_down(MouseButton::Right, self.context_menu(track, origin, cx))
            .child(artwork(&track.thumb, 48., 8., t))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div().flex().child(
                            div()
                                .id(("title", id.1))
                                .truncate()
                                .type_style(Type::BodyLargeEmphasized)
                                .tooltip(tip(track.title.clone(), t))
                                .child(track.title.clone()),
                        ),
                    )
                    .child(
                        self.artist_links(format!("{group}-artists"), &track.artists, "", cx)
                            .text_color(sub),
                    ),
            )
            .when_some(album, |el, album| {
                el.child(div().flex().w(px(180.)).min_w_0().child(link(
                    "album",
                    album.name,
                    album.id.map(|id| Route::Collection(CardKind::Album, id)),
                    cx,
                )))
            })
            .when(roomy, |el| {
                el.child(
                    div()
                        .flex()
                        .invisible()
                        .group_hover(group, |s| s.visible())
                        .when(!track.unavailable, |el| {
                            el.child(
                                icon_button(
                                    ("next", id.1),
                                    "playlist_play",
                                    "次に再生",
                                    40.,
                                    ButtonStyle::Standard,
                                    t,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.enqueue(queue_track.clone(), cx);
                                    },
                                )),
                            )
                        })
                        .child(
                            icon_button(
                                ("add", id.1),
                                "playlist_add",
                                "プレイリストに追加",
                                40.,
                                ButtonStyle::Standard,
                                t,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    let dialog = Dialog::Add(Box::new(add_track.clone()));
                                    this.open_dialog(dialog, window, cx);
                                },
                            )),
                        )
                        .when(!matches!(kind, ListKind::Plain), |el| {
                            el.child(
                                icon_button(
                                    ("remove", id.1),
                                    "close",
                                    if matches!(kind, ListKind::History) {
                                        "再生履歴から削除"
                                    } else {
                                        "プレイリストから削除"
                                    },
                                    40.,
                                    ButtonStyle::Standard,
                                    t,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if let ListKind::Playlist(playlist) = kind {
                                            this.remove_from_playlist(playlist, index, cx);
                                        } else if let Some(id) = &remove_id {
                                            this.remove_from_history(id, cx);
                                        }
                                    },
                                )),
                            )
                        }),
                )
            })
            .child(
                icon_button(
                    ("like", id.1),
                    if liked { "favorite-fill" } else { "favorite" },
                    like_label(liked),
                    40.,
                    ButtonStyle::Standard,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.library.toggle_like(&like_track);
                    cx.notify();
                })),
            )
            .child(
                div()
                    .w(px(48.))
                    .flex_none()
                    .text_color(sub)
                    .font_features(tabular_nums())
                    .child(track.duration.map(format_time).unwrap_or_default()),
            )
            .child(self.menu_button(("more", id.1), track, origin, cx))
    }

    /// アーティストごとに押せる名前の並び。`suffix`は後ろに続ける。
    /// `key`は画面内で一意にする
    pub(super) fn artist_links(
        &self,
        key: impl Into<SharedString>,
        artists: &[Link],
        suffix: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let key: SharedString = key.into();
        let (text, names) = join_artists(artists, suffix);
        let (ranges, routes): (Vec<_>, Vec<_>) = names
            .into_iter()
            .zip(artists)
            .filter_map(|(range, artist)| {
                let id = artist.id.clone()?;
                Some((range, Route::Collection(CardKind::Artist, id)))
            })
            .unzip();
        let underline = self
            .hovered_artist
            .as_ref()
            .filter(|(hovered, _)| *hovered == key)
            .and_then(|(_, i)| ranges.get(*i))
            .map(|range| {
                let style = HighlightStyle {
                    underline: Some(UnderlineStyle {
                        thickness: px(1.),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                (range.clone(), style)
            });
        let tooltip = tip(text.clone(), &self.theme);
        let root = cx.entity();
        let (clicked, hovered) = (root.clone(), root.clone());
        let (hover_ranges, hover_key) = (ranges.clone(), key.clone());
        let links = InteractiveText::new("names", StyledText::new(text).with_highlights(underline))
            .on_click(ranges, move |i, _, cx| {
                // 行やカードの操作に伝えない
                cx.stop_propagation();
                clicked.update(cx, |this, cx| this.navigate(routes[i].clone(), cx));
            })
            .on_hover(move |at, _, _, cx| {
                let found = at.and_then(|at| hover_ranges.iter().position(|r| r.contains(&at)));
                let next = found.map(|i| (hover_key.clone(), i));
                hovered.update(cx, |this, _| this.hovered_artist = next);
            })
            .tooltip(move |_, window, cx| Some(tooltip(window, cx)));
        div().flex().min_w_0().child(
            div()
                .id(key)
                .min_w_0()
                .truncate()
                // 要素の外に出たら下線を消す
                .on_hover(move |inside, _, cx| {
                    if !inside {
                        root.update(cx, |this, cx| {
                            this.hovered_artist = None;
                            cx.notify();
                        });
                    }
                })
                .child(links),
        )
    }

    fn shelves(&self, shelves: &[Shelf], cx: &mut Context<Self>) -> Vec<Div> {
        shelves
            .iter()
            .map(|shelf| self.shelf_row(shelf, cx))
            .collect()
    }

    fn shelf_row(&self, shelf: &Shelf, cx: &mut Context<Self>) -> Div {
        let handle = self
            .page()
            .shelf_scrolls
            .borrow_mut()
            .entry(shelf.title.clone())
            .or_default()
            .handle
            .clone();
        let arrow = |name: &'static str, direction: f32, cx: &mut Context<Self>| {
            let title = shelf.title.clone();
            icon_button(
                SharedString::from(format!("{name}-{title}")),
                name,
                if direction > 0. { "前へ" } else { "次へ" },
                32.,
                ButtonStyle::Standard,
                &self.theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.scroll_shelf(&title, direction, cx)))
        };
        let title = shelf.title.clone();
        // 画面内のカードだけを描画し、残りは余白にする
        let count = shelf.cards.len();
        let visible = visible_cards(-handle.offset().x, self.viewport.width, count);
        let spacer = |cards: usize| {
            (cards > 0).then(|| div().flex_none().w(px(cards as f32 * CARD_STEP - CARD_GAP)))
        };
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1().child(headline(shelf.title.clone())))
                    // 画面に収まりそうな数ならボタンを出さない
                    .when(shelf.cards.len() > 4, |el| {
                        el.child(arrow("chevron_left", 1., cx)).child(arrow(
                            "chevron_right",
                            -1.,
                            cx,
                        ))
                    }),
            )
            .child(
                div()
                    .id(SharedString::from(format!("shelf-{}", shelf.title)))
                    .flex()
                    .gap(px(CARD_GAP))
                    .overflow_x_scroll()
                    // 縦のホイール操作はページのスクロールに渡す
                    .restrict_scroll_to_axis()
                    .track_scroll(&handle)
                    .on_scroll(cx.listener(move |this, _, _, _| {
                        if let Some(shelf) = this.page().shelf_scrolls.borrow_mut().get_mut(&title)
                        {
                            shelf.target = None;
                        }
                    }))
                    .children(spacer(visible.start))
                    .children(
                        shelf.cards[visible.clone()]
                            .iter()
                            .map(|card| self.card(card, cx)),
                    )
                    .children(spacer(count - visible.end)),
            )
    }

    fn scroll_shelf(&mut self, title: &str, direction: f32, cx: &mut Context<Self>) {
        if let Some(shelf) = self.page().shelf_scrolls.borrow_mut().get_mut(title) {
            let from = shelf.target.unwrap_or(shelf.handle.offset().x);
            let step = shelf.handle.bounds().size.width * 0.8;
            let max = shelf.handle.max_offset().x.max(px(0.));
            shelf.target = Some((from + step * direction).min(px(0.)).max(-max));
        }
        cx.notify();
    }

    fn card(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = &self.theme;
        let route = Route::Collection(card.kind, card.id.clone());
        let radius = if card.kind == CardKind::Artist {
            CARD_SIZE / 2.
        } else {
            20.
        };
        pressable(
            SharedString::from(format!("card-{}", card.id)),
            card.title.clone(),
            28.,
            16.,
            t,
        )
        .inner_ring()
        .flex()
        .flex_col()
        .flex_none()
        .gap_1()
        .w(px(CARD_SIZE + 16.))
        .p_2()
        .cursor_pointer()
        .hover(|s| s.bg(t.surface_container_high))
        .on_click(cx.listener(move |this, _, _, cx| this.navigate(route.clone(), cx)))
        .on_mouse_down(
            MouseButton::Right,
            self.card_menu(card.kind.url(&card.id), cx),
        )
        .child(artwork(&card.thumb, CARD_SIZE, radius, t))
        .child(
            div().flex().pt_1().child(
                div()
                    .id("card-title")
                    .truncate()
                    .type_style(Type::LabelLarge)
                    .tooltip(tip(card.title.clone(), t))
                    .child(card.title.clone()),
            ),
        )
        .child(
            self.artist_links(
                format!("card-artists-{}", card.id),
                &card.artists,
                &card.subtitle,
                cx,
            )
            .type_style(Type::BodySmall)
            .text_color(t.on_surface_variant),
        )
    }

    /// 幅をばねで伸縮させる。中身の幅は固定して折り返しを防ぐ
    pub(super) fn render_panel_slot(
        &self,
        panel: Panel,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = if self.panel.is_some() { 1. } else { 0. };
        div()
            .flex()
            .flex_none()
            .min_h_0()
            .overflow_hidden()
            .child(
                self.render_panel(panel, cx)
                    .flex_none()
                    .w(px(340.))
                    .when(!CUSTOM_TITLEBAR, |el| el.mt_2())
                    .mr_2(),
            )
            .with_spring(
                "panel-slot",
                SpringAnimation::new(theme::spatial_default())
                    .to(open)
                    .from(0.),
                // 340pxのパネルと右余白8px
                |el, v: f32| el.w(px(348. * v.max(0.))),
            )
    }

    pub(super) fn render_panel(&self, panel: Panel, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        // M3 Expressiveのconnected button group
        let tab = |id: &'static str, label: &'static str, value: Panel, cx: &mut Context<Self>| {
            let selected = panel == value;
            let first = value == Panel::Queue;
            connected_button(id, label, selected, first, !first, t)
                .role(Role::Tab)
                .aria_selected(selected)
                .flex_1()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.visible_panel() != Some(value) {
                        this.toggle_panel(value, cx);
                    }
                }))
        };
        let body = match panel {
            Panel::Queue => div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .children(
                    self.queue
                        .tracks
                        .iter()
                        .enumerate()
                        .map(|(i, track)| self.queue_row(i, track, cx)),
                )
                .into_any_element(),
            Panel::Lyrics => match &self.lyrics {
                Lyrics::Loading => div()
                    .flex()
                    .justify_center()
                    .pt_8()
                    .child(loading_indicator("lyrics-loading", 48., t.primary))
                    .into_any_element(),
                Lyrics::Plain(text, source) => div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .px_2()
                    .child(div().type_style(Type::BodyLarge).child(text.clone()))
                    .child(
                        div()
                            .type_style(Type::BodySmall)
                            .text_color(t.on_surface_variant)
                            .child(format!("歌詞: {}", source.name())),
                    )
                    .into_any_element(),
                Lyrics::Instrumental => self.lyrics_notice("インストゥルメンタル"),
                Lyrics::Missing => self.lyrics_notice("歌詞はありません"),
                // 同期歌詞は行ごとにスクロール領域へ直接並べる
                Lyrics::Synced(_) => div().into_any_element(),
            },
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .rounded(px(28.))
            .bg(t.surface_container)
            .child(
                div()
                    .flex()
                    .gap(px(2.))
                    .child(tab("tab-queue", "キュー", Panel::Queue, cx))
                    .child(tab("tab-lyrics", "歌詞", Panel::Lyrics, cx)),
            )
            .child({
                let smooth = match panel {
                    Panel::Queue => &self.queue_scroll,
                    Panel::Lyrics => &self.lyrics_scroll,
                };
                let scroll = div()
                    .id(match panel {
                        Panel::Queue => "panel-queue",
                        Panel::Lyrics => "panel-lyrics",
                    })
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_focus(&self.panel_focus)
                    .on_any_mouse_down(keep_default_focus)
                    .track_scroll(&smooth.handle)
                    .on_scroll(smooth.listener());
                match &self.lyrics {
                    Lyrics::Synced(lines) if panel == Panel::Lyrics => scroll
                        .on_scroll(cx.listener(|this, _, _, _| {
                            this.lyrics_hold = Some(Instant::now());
                        }))
                        .children(self.synced_lines(lines, cx))
                        .into_any_element(),
                    _ => scroll
                        .child(enter(
                            match (panel, &self.lyrics) {
                                (Panel::Queue, _) => "queue-enter",
                                (Panel::Lyrics, Lyrics::Loading) => "lyrics-loading-enter",
                                (Panel::Lyrics, _) => "lyrics-enter",
                            },
                            Enter::Rise,
                            div().child(body),
                        ))
                        .into_any_element(),
                }
            })
    }

    fn lyrics_notice(&self, text: &'static str) -> AnyElement {
        div()
            .px_2()
            .text_color(self.theme.on_surface_variant)
            .child(text)
            .into_any_element()
    }

    /// 現在の行を強調する。行を押すとその位置へ移動する
    fn synced_lines(&self, lines: &[lyrics::Line], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = &self.theme;
        let current = lyrics::current_lines(lines, self.position);
        let mut children: Vec<_> = lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let active = current.contains(&i);
                let time = line.time;
                let text = if line.text.is_empty() {
                    "♪".to_string()
                } else {
                    line.text.clone()
                };
                div()
                    .id(("lyric", i))
                    .px_2()
                    .py_2()
                    .rounded(px(12.))
                    .type_style(Type::TitleLarge)
                    .when(active, |el| el.text_color(t.primary))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.surface_container_high))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.lyrics_hold = None;
                        this.seek_to(time, cx);
                    }))
                    .child(text)
                    .with_spring(
                        ("lyric-fade", i),
                        SpringAnimation::new(theme::effects_default()).to(if active {
                            1.
                        } else {
                            0.
                        }),
                        |el, v: f32| el.opacity((0.6 + 0.4 * v).clamp(0., 1.)),
                    )
                    .into_any_element()
            })
            .collect();
        children.push(
            div()
                .px_2()
                .pt_4()
                // 最後の行も追従位置まで上げられる余白
                .pb(px(320.))
                .type_style(Type::BodySmall)
                .text_color(t.on_surface_variant)
                .child("歌詞: LRCLIB")
                .into_any_element(),
        );
        children
    }

    fn queue_row(
        &self,
        i: usize,
        track: &Track,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = &self.theme;
        let current = i == self.queue.index;
        let group = SharedString::from(format!("queue-{i}"));
        let sub = if current {
            t.on_secondary_container
        } else {
            t.on_surface_variant
        };
        segment(group, t)
            .operable(Role::Button, row_label(track), 16.)
            .edges(i == 0, i + 1 == self.queue.tracks.len())
            .selected_shape(current)
            .aria_selected(current)
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .p_2()
            .when(current, |el| {
                el.bg(t.secondary_container)
                    .text_color(t.on_secondary_container)
            })
            .cursor_pointer()
            .when(!current, |el| el.hover(|s| s.bg(t.surface_container_high)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.queue.index = i;
                this.start_current(cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                self.context_menu(track, Origin::Queue(i), cx),
            )
            .child(artwork(&track.thumb, 40., 8., t))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div().flex().child(
                            div()
                                .id("queue-title")
                                .truncate()
                                .type_style(Type::LabelLarge)
                                .tooltip(tip(track.title.clone(), t))
                                .child(track.title.clone()),
                        ),
                    )
                    .child(
                        self.artist_links(format!("queue-artists-{i}"), &track.artists, "", cx)
                            .type_style(Type::BodySmall)
                            .text_color(sub),
                    ),
            )
            .when(!current, |el| {
                el.child(
                    icon_button(
                        ("remove", i),
                        "close",
                        "キューから削除",
                        32.,
                        ButtonStyle::Standard,
                        t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.queue.remove(i);
                        cx.notify();
                    })),
                )
            })
    }

    pub(super) fn render_snackbar(&self, message: String) -> impl IntoElement + use<> {
        let t = &self.theme;
        let visible = if self.message_visible { 1. } else { 0. };
        // 下部のプレイヤーがあれば避ける
        let bottom = if self.now_playing { 16. } else { 104. };
        let text = div()
            .px_4()
            .py(px(14.))
            .rounded(px(4.))
            .bg(t.inverse_surface)
            .text_color(t.inverse_on_surface)
            .shadow_lg()
            .child(message)
            .with_spring(
                "snackbar-fade",
                SpringAnimation::new(theme::effects_default())
                    .to(visible)
                    .from(0.),
                |el, v: f32| el.opacity(v.clamp(0., 1.)),
            );
        div()
            .id("snackbar")
            .role(Role::Status)
            .absolute()
            .left(px(112.))
            .max_w(px(560.))
            .child(text)
            .with_spring(
                "snackbar-move",
                SpringAnimation::new(theme::spatial_default())
                    .to(visible)
                    .from(0.),
                move |el, v: f32| el.bottom(px(bottom + 24. * v)),
            )
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn renders_only_rows_in_view() {
        use super::*;
        assert_eq!(visible_rows(px(0.), px(660.), 100), 0..15);
        assert_eq!(visible_rows(px(-6600.), px(660.), 200), 96..115);
        assert_eq!(visible_rows(px(-6600.), px(660.), 10), 10..10);
    }

    #[test]
    fn joins_artist_names() {
        use super::*;
        let artists = ["あ", "b"].map(|name| Link {
            id: None,
            name: name.into(),
        });
        let (text, ranges) = join_artists(&artists, "2020");
        assert_eq!(text, "あ、b • 2020");
        assert_eq!(
            ranges.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(),
            ["あ", "b"]
        );
    }

    #[test]
    fn renders_only_cards_in_view() {
        use super::*;
        assert_eq!(visible_cards(px(0.), px(1000.), 1000), 0..7);
        assert_eq!(
            visible_cards(px(CARD_STEP * 100.), px(1000.), 1000),
            99..107
        );
        assert_eq!(visible_cards(px(CARD_STEP * 100.), px(1000.), 3), 3..3);
    }

    use super::is_long;

    #[test]
    fn detects_long_descriptions() {
        assert!(!is_long(
            "夏とサウナと猫と鳥が好き。\n好きなことを一生懸命やってます。"
        ));
        assert!(is_long(&"あ".repeat(61)));
        assert!(is_long("a\nb\nc\nd"));
    }
}
