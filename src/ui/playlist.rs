//! ローカルのプレイリスト

use gpui::{
    AnimationExt, AnyElement, Context, Div, Focusable, Hsla, MouseButton, Role, SharedString,
    SpringAnimation, Window, div, prelude::*, px,
};

use super::{
    Root, Route,
    components::*,
    pages::{CARD_SIZE, ListKind},
};
use crate::{
    api,
    library::Playlist,
    listenbrainz,
    model::Track,
    theme::{self, Type, TypeScale},
};

#[derive(Clone)]
pub(super) enum Dialog {
    Create,
    /// 曲の追加先を選ぶ
    Add(Box<Track>),
    Rename(u64),
    Delete(u64, SharedString),
    ClearHistory,
    ListenBrainzToken,
    ListenBrainzUrl,
    /// YouTubeのURLから読み込む
    Import,
}

struct DraggedTrack {
    playlist: u64,
    index: usize,
    title: SharedString,
}

/// ドラッグ中にカーソルへ追従する表示
struct DragPreview {
    title: SharedString,
    bg: Hsla,
    fg: Hsla,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(320.))
            .truncate()
            .px_4()
            .py_3()
            .rounded(px(16.))
            .bg(self.bg)
            .text_color(self.fg)
            .shadow_lg()
            .child(self.title.clone())
    }
}

impl Root {
    pub(super) fn open_dialog(
        &mut self,
        dialog: Dialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = &self.library.settings;
        let text = match dialog {
            Dialog::Rename(id) => self.library.playlist(id).map(|p| p.name.clone()),
            Dialog::ListenBrainzToken => Some(settings.listenbrainz_token.clone()),
            Dialog::ListenBrainzUrl => Some(settings.listenbrainz_url.clone()),
            _ => None,
        };
        let placeholder = match dialog {
            Dialog::ListenBrainzToken => "ユーザートークン",
            Dialog::ListenBrainzUrl => listenbrainz::DEFAULT_URL,
            Dialog::Import => "YouTubeのプレイリストのURL",
            _ => "新しいプレイリストの名前",
        };
        self.name_input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, cx);
            input.set_text(&text.unwrap_or_default(), window, cx)
        });
        self.targets_scroll = Default::default();
        self.enter_overlay(window, cx);
        if !matches!(dialog, Dialog::Delete(..) | Dialog::ClearHistory) {
            window.focus(&self.name_input.focus_handle(cx), cx);
        }
        self.targets_len = self.library.playlists.len();
        self.dialog_shown = Some(dialog.clone());
        self.dialog = Some(dialog);
        cx.notify();
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = None;
        self.leave_overlay(window, cx);
        cx.notify();
    }

    /// 曲の追加中に作成した場合は、その曲を入れる
    pub(super) fn submit_name(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let track = match self.dialog.take() {
            Some(Dialog::Add(track)) => Some(*track),
            Some(Dialog::Create) => None,
            Some(Dialog::Rename(id)) => {
                if let Some(playlist) = self.library.playlist_mut(id) {
                    playlist.name = name;
                    self.library.save();
                }
                self.close_dialog(window, cx);
                return;
            }
            Some(dialog @ (Dialog::ListenBrainzToken | Dialog::ListenBrainzUrl)) => {
                self.save_listenbrainz(dialog, name, window, cx);
                return;
            }
            Some(Dialog::Import) => {
                self.import_playlist(&name, window, cx);
                return;
            }
            other => {
                self.dialog = other;
                return;
            }
        };
        let message = format!("「{name}」を作成しました");
        let playlist = self.library.create_playlist(name);
        playlist.tracks.extend(track);
        self.library.save();
        self.close_dialog(window, cx);
        self.notify_message(message, cx);
    }

    fn import_playlist(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = api::playlist_id(url) else {
            // 直せるようにダイアログは閉じない
            self.dialog = Some(Dialog::Import);
            self.notify_message("プレイリストのURLではありません", cx);
            return;
        };
        self.close_dialog(window, cx);
        self.notify_message("プレイリストを読み込んでいます", cx);
        let fetch = self.api.clone().playlist_tracks(id);
        cx.spawn(async move |this, cx| {
            let result = fetch.await;
            let _ = this.update(cx, |this, cx| {
                let message = match result {
                    Ok((name, tracks)) => this.add_imported(name, tracks),
                    Err(e) => format!("プレイリストを読み込めません: {e:#}"),
                };
                this.notify_message(message, cx);
            });
        })
        .detach();
    }

    /// 戻り値は結果のメッセージ
    fn add_imported(&mut self, name: String, mut tracks: Vec<Track>) -> String {
        if self.library.settings.hide_videos {
            tracks.retain(|t| !t.video);
        }
        if tracks.is_empty() {
            return format!("「{name}」に追加できる曲がありません");
        }
        let playlist = self.library.create_playlist(name.clone());
        for track in tracks {
            playlist.add(track);
        }
        let count = playlist.tracks.len();
        self.library.save();
        format!("「{name}」をインポートしました({count}曲)")
    }

    fn save_listenbrainz(
        &mut self,
        dialog: Dialog,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(dialog, Dialog::ListenBrainzToken) {
            self.library.settings.listenbrainz_token = value;
        } else {
            match listenbrainz::normalize_url(&value) {
                Ok(url) => {
                    self.library.settings.listenbrainz_url = if url == listenbrainz::DEFAULT_URL {
                        String::new()
                    } else {
                        url
                    };
                }
                Err(e) => {
                    // 直せるようにダイアログは閉じない
                    self.dialog = Some(dialog);
                    self.notify_message(format!("URLが正しくありません: {e:#}"), cx);
                    return;
                }
            }
        }
        self.library.save();
        self.close_dialog(window, cx);
        self.check_listenbrainz(cx);
    }

    fn check_listenbrainz(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.listenbrainz_account() else {
            return;
        };
        let validate = account.validate();
        cx.spawn(async move |this, cx| {
            let message = match validate.await {
                Ok(user) => format!("ListenBrainzに接続しました: {user}"),
                Err(e) => format!("ListenBrainzに接続できません: {e:#}"),
            };
            let _ = this.update(cx, |this, cx| this.notify_message(message, cx));
        })
        .detach();
    }

    fn add_to_playlist(
        &mut self,
        id: u64,
        track: Track,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(playlist) = self.library.playlist_mut(id) {
            let name = playlist.name.clone();
            let message = if playlist.add(track) {
                self.library.save();
                format!("「{name}」に追加しました")
            } else {
                format!("「{name}」に追加済みです")
            };
            self.notify_message(message, cx);
        }
        self.close_dialog(window, cx);
    }

    pub(super) fn remove_from_playlist(&mut self, id: u64, index: usize, cx: &mut Context<Self>) {
        if let Some(playlist) = self.library.playlist_mut(id)
            && index < playlist.tracks.len()
        {
            playlist.tracks.remove(index);
            self.library.save();
            cx.notify();
        }
    }

    /// 行をドラッグして並べ替えられるようにする
    pub(super) fn reorderable(
        &self,
        row: Pressable,
        playlist: u64,
        index: usize,
        track: &Track,
        cx: &mut Context<Self>,
    ) -> Pressable {
        let t = &self.theme;
        let (bg, fg, line) = (t.inverse_surface, t.inverse_on_surface, t.primary);
        let dragged = DraggedTrack {
            playlist,
            index,
            title: track.title.clone().into(),
        };
        row.on_drag(dragged, move |dragged, _, _, cx| {
            let title = dragged.title.clone();
            cx.new(|_| DragPreview { title, bg, fg })
        })
        // 挿入される側に線を出す
        .drag_over::<DraggedTrack>(move |style, dragged, _, _| {
            if dragged.playlist != playlist || dragged.index == index {
                style
            } else if dragged.index < index {
                style.border_b_2().border_color(line)
            } else {
                style.border_t_2().border_color(line)
            }
        })
        .on_drop(cx.listener(move |this, dragged: &DraggedTrack, _, cx| {
            if dragged.playlist == playlist
                && let Some(p) = this.library.playlist_mut(playlist)
                && p.move_track(dragged.index, index)
            {
                this.library.save();
                cx.notify();
            }
        }))
    }

    fn delete_playlist(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.library.playlists.retain(|p| p.id != id);
        self.library.save();
        self.pages.retain(|p| p.route != Route::Playlist(id));
        self.close_dialog(window, cx);
    }

    /// ライブラリ内の一覧
    pub(super) fn render_playlists(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(headline("プレイリスト"))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        button(
                            "import-playlist",
                            "playlist_add",
                            "インポート",
                            ButtonSize::Small,
                            ButtonStyle::Tonal,
                            t,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_dialog(Dialog::Import, window, cx);
                        })),
                    )
                    .child(
                        button(
                            "new-playlist",
                            "add",
                            "新規作成",
                            ButtonSize::Small,
                            ButtonStyle::Tonal,
                            t,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_dialog(Dialog::Create, window, cx);
                        })),
                    ),
            );
        let list = if self.library.playlists.is_empty() {
            div()
                .text_color(t.on_surface_variant)
                .child("作成したプレイリストがここに表示されます")
        } else {
            div().flex().flex_wrap().gap_2().children(
                self.library
                    .playlists
                    .iter()
                    .map(|p| self.playlist_card(p, cx)),
            )
        };
        div().flex().flex_col().gap_3().child(header).child(list)
    }

    fn playlist_card(
        &self,
        playlist: &Playlist,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = &self.theme;
        let route = Route::Playlist(playlist.id);
        pressable(
            ("playlist-card", playlist.id as usize),
            playlist.name.clone(),
            28.,
            16.,
            t,
        )
        .inner_ring()
        .flex()
        .flex_col()
        .gap_1()
        .w(px(CARD_SIZE + 16.))
        .p_2()
        .cursor_pointer()
        .hover(|s| s.bg(t.surface_container_high))
        .on_click(cx.listener(move |this, _, _, cx| this.navigate(route.clone(), cx)))
        .child(artwork(&cover(playlist), CARD_SIZE, 20., t))
        .child(
            div().flex().pt_1().child(
                div()
                    .id("card-title")
                    .truncate()
                    .type_style(Type::LabelLarge)
                    .tooltip(tip(playlist.name.clone(), t))
                    .child(playlist.name.clone()),
            ),
        )
        .child(
            div()
                .type_style(Type::BodySmall)
                .text_color(t.on_surface_variant)
                .child(format!("{}曲", playlist.tracks.len())),
        )
    }

    pub(super) fn render_playlist(&self, id: u64, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.theme;
        let Some(playlist) = self.library.playlist(id) else {
            return div().into_any_element();
        };
        let header = div()
            .flex()
            .gap_6()
            .items_end()
            .child(artwork(&cover(playlist), 200., 28., t))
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
                            .child(playlist.name.clone()),
                    )
                    .child(
                        div()
                            .text_color(t.on_surface_variant)
                            .child(format!("{}曲", playlist.tracks.len())),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(!playlist.tracks.is_empty(), |el| {
                                el.child(self.play_buttons(&playlist.tracks, cx))
                            })
                            .child(
                                icon_button(
                                    "rename-playlist",
                                    "edit",
                                    "名前を変更",
                                    56.,
                                    ButtonStyle::Standard,
                                    t,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.open_dialog(Dialog::Rename(id), window, cx);
                                    },
                                )),
                            )
                            .child(
                                icon_button(
                                    "delete-playlist",
                                    "delete",
                                    "プレイリストを削除",
                                    56.,
                                    ButtonStyle::Standard,
                                    t,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        let name =
                                            this.library.playlist(id).map(|p| p.name.clone());
                                        let dialog =
                                            Dialog::Delete(id, name.unwrap_or_default().into());
                                        this.open_dialog(dialog, window, cx);
                                    },
                                )),
                            ),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .gap_8()
            .child(header)
            .map(|el| {
                if playlist.tracks.is_empty() {
                    el.child(
                        div()
                            .text_color(t.on_surface_variant)
                            .child("曲の追加ボタンからこのプレイリストに追加できます"),
                    )
                } else {
                    el.child(self.track_list(
                        "playlist",
                        &playlist.tracks,
                        ListKind::Playlist(id),
                        cx,
                    ))
                }
            })
            .into_any_element()
    }

    pub(super) fn play_buttons(&self, tracks: &[Track], cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let (all, shuffled) = (tracks.to_vec(), tracks.to_vec());
        div()
            .flex()
            .gap_2()
            .child(
                button(
                    "play-all",
                    "play_arrow-fill",
                    "再生",
                    ButtonSize::Medium,
                    ButtonStyle::Filled,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.queue.shuffle = false;
                    this.play_tracks(all.clone(), 0, cx);
                })),
            )
            .child(
                button(
                    "shuffle-all",
                    "shuffle",
                    "シャッフル",
                    ButtonSize::Medium,
                    ButtonStyle::Tonal,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let start = std::time::UNIX_EPOCH
                        .elapsed()
                        .map_or(0, |d| d.subsec_nanos() as usize / 100)
                        % shuffled.len();
                    this.queue.shuffle = true;
                    this.play_tracks(shuffled.clone(), start, cx);
                })),
            )
    }

    pub(super) fn render_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = &self.theme;
        let dialog = self.dialog_shown.as_ref()?;
        let open = self.dialog.is_some();
        let name_field = div()
            .flex()
            .items_center()
            .h(px(56.))
            .px_5()
            .rounded(px(28.))
            .bg(t.surface_container_highest)
            .type_style(Type::BodyLarge)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.name_input.focus_handle(cx), cx);
                    window.prevent_default();
                }),
            )
            .child(div().flex_1().min_w_0().child(self.name_input.clone()));
        let cancel = button(
            "dialog-cancel",
            None,
            "キャンセル",
            ButtonSize::Small,
            ButtonStyle::Text,
            t,
        )
        .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx)));

        // 名前を確定するボタン
        let submit = |icon: &str, label: &'static str, cx: &mut Context<Self>| {
            button(
                "dialog-submit",
                icon,
                label,
                ButtonSize::Small,
                ButtonStyle::Filled,
                t,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                let name = this.name_input.read(cx).text().trim().to_string();
                // 空欄での保存は設定の解除
                let clearable = matches!(
                    this.dialog,
                    Some(Dialog::ListenBrainzToken | Dialog::ListenBrainzUrl)
                );
                if clearable || !name.is_empty() {
                    this.submit_name(name, window, cx);
                }
            }))
        };

        let (title, body, confirm): (SharedString, Div, _) = match dialog {
            Dialog::Create | Dialog::Add(_) => {
                let targets = match dialog {
                    Dialog::Add(track) => Some(self.playlist_targets(track, cx)),
                    _ => None,
                };
                let title = if targets.is_some() {
                    "プレイリストに追加"
                } else {
                    "プレイリストを作成"
                };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .children(targets)
                    .child(name_field);
                (title.into(), body, submit("add", "作成", cx))
            }
            Dialog::Import => {
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_color(t.on_surface_variant)
                            .child("公開または限定公開のプレイリストを読み込めます。"),
                    )
                    .child(name_field);
                (
                    "プレイリストをインポート".into(),
                    body,
                    submit("playlist_add", "インポート", cx),
                )
            }
            Dialog::Rename(_) => {
                let body = div().child(name_field);
                ("名前を変更".into(), body, submit("edit", "変更", cx))
            }
            Dialog::ListenBrainzToken | Dialog::ListenBrainzUrl => {
                let (title, hint) = if matches!(dialog, Dialog::ListenBrainzToken) {
                    (
                        "ユーザートークン",
                        "ListenBrainzの設定ページで確認できます。空欄で保存すると送信を停止します。",
                    )
                } else {
                    (
                        "インスタンス",
                        "APIのURLを入力します。空欄で保存すると公式サーバーを使います。",
                    )
                };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(div().text_color(t.on_surface_variant).child(hint))
                    .child(name_field);
                (title.into(), body, submit("edit", "保存", cx))
            }
            Dialog::Delete(id, name) => {
                let id = *id;
                let delete = button(
                    "dialog-delete",
                    "delete",
                    "削除",
                    ButtonSize::Small,
                    ButtonStyle::Danger,
                    t,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.delete_playlist(id, window, cx);
                }));
                let body = div()
                    .text_color(t.on_surface_variant)
                    .child(format!("「{name}」を削除します。元に戻せません。"));
                ("プレイリストを削除".into(), body, delete)
            }
            Dialog::ClearHistory => {
                let delete = button(
                    "dialog-delete",
                    "delete",
                    "消去",
                    ButtonSize::Small,
                    ButtonStyle::Danger,
                    t,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.library.history.clear();
                    this.library.save();
                    this.close_dialog(window, cx);
                    this.notify_message("再生履歴を消去しました", cx);
                }));
                let body = div()
                    .text_color(t.on_surface_variant)
                    .child("再生履歴をすべて消去します。元に戻せません。");
                ("再生履歴を消去".into(), body, delete)
            }
        };

        let panel = div()
            .id("dialog-panel")
            .when(open, |el| el.track_focus(&self.overlay_focus))
            .role(Role::Dialog)
            .aria_label(title.clone())
            .occlude()
            .flex()
            .flex_col()
            .gap_4()
            .w(px(400.))
            .p_6()
            .rounded(px(28.))
            .bg(t.surface_container_high)
            .shadow_lg()
            .child(headline(title))
            .child(body)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(cancel)
                    .child(confirm),
            )
            .when(!open, |el| el.child(shield()));
        Some(
            div()
                .id("dialog")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .when(open, |el| {
                    el.occlude()
                        .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx)))
                })
                .child(reveal("dialog-reveal", open, div().child(panel)))
                .with_spring(
                    "dialog-scrim",
                    SpringAnimation::new(theme::effects_default())
                        .to(if open { 1. } else { 0. })
                        .from(0.),
                    |el, v: f32| el.bg(gpui::black().opacity(0.32 * v.clamp(0., 1.))),
                )
                .into_any_element(),
        )
    }

    /// 追加先の一覧
    fn playlist_targets(&self, track: &Track, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = &self.theme;
        // 閉じている間に、作成した分の行を増やさない
        let limit = if self.dialog.is_some() {
            usize::MAX
        } else {
            self.targets_len
        };
        div()
            .id("playlist-targets")
            .flex()
            .flex_col()
            .gap(px(2.))
            .max_h(px(280.))
            .overflow_y_scroll()
            .track_focus(&self.targets_focus)
            .on_any_mouse_down(keep_default_focus)
            .track_scroll(&self.targets_scroll.handle)
            .on_scroll(self.targets_scroll.listener())
            .children(self.library.playlists.iter().take(limit).map(|playlist| {
                let (id, track) = (playlist.id, track.clone());
                pressable(
                    ("playlist-target", id as usize),
                    playlist.name.clone(),
                    16.,
                    8.,
                    t,
                )
                .inner_ring()
                .flex()
                .flex_none()
                .items_center()
                .gap_3()
                .p_2()
                .cursor_pointer()
                .hover(|s| s.bg(t.surface_container_highest))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.add_to_playlist(id, track.clone(), window, cx);
                }))
                .tooltip(tip(playlist.name.clone(), t))
                .child(artwork(&cover(playlist), 40., 8., t))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(playlist.name.clone()),
                )
            }))
    }
}

/// 先頭の曲の画像を使う
fn cover(playlist: &Playlist) -> String {
    playlist
        .tracks
        .first()
        .map_or(String::new(), |t| t.thumb.clone())
}
