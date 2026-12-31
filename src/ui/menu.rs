//! 右クリックメニュー

use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, MouseButton, MouseDownEvent, Pixels, Point,
    Role, SharedString, Window, anchored, div, prelude::*, px,
};

use super::{Root, Route, components::*, playlist::Dialog};
use crate::{
    model::{CardKind, Track},
    theme::{Type, TypeScale},
};

/// 曲がどこに表示されているか
#[derive(Clone, Copy)]
pub(super) enum Origin {
    List,
    Playlist(u64, usize),
    History,
    Queue(usize),
}

#[derive(Clone)]
pub(super) struct ContextMenu {
    track: Option<Track>,
    items: Vec<(&'static str, SharedString, Action)>,
    position: Point<Pixels>,
}

#[derive(Clone)]
enum Action {
    PlayNext,
    Enqueue,
    AddToPlaylist,
    ToggleLike,
    CopyUrl(String),
    Open(Route),
    RemoveFromPlaylist(u64, usize),
    RemoveFromQueue(usize),
    RemoveFromHistory,
}

fn copy_url_item(url: String) -> (&'static str, SharedString, Action) {
    ("link", "URLをコピー".into(), Action::CopyUrl(url))
}

impl Root {
    /// 右クリックでメニューを開くハンドラ
    pub(super) fn context_menu(
        &self,
        track: &Track,
        origin: Origin,
        cx: &mut Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static {
        let track = track.clone();
        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            keep_default_focus(event, window, cx);
            this.open_track_menu(track.clone(), origin, event.position, window, cx);
        })
    }

    /// アルバムなどのカードを右クリックした時のハンドラ
    pub(super) fn card_menu(
        &self,
        url: String,
        cx: &mut Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            keep_default_focus(event, window, cx);
            let items = vec![copy_url_item(url.clone())];
            this.open_menu(None, items, event.position, window, cx);
        })
    }

    pub(super) fn copy_url(&mut self, url: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(url));
        self.notify_message("URLをコピーしました", cx);
    }

    /// 曲の行にある、メニューを開くボタン
    pub(super) fn menu_button(
        &self,
        id: impl Into<gpui::ElementId>,
        track: &Track,
        origin: Origin,
        cx: &mut Context<Self>,
    ) -> Pressable {
        let track = track.clone();
        icon_button(
            id,
            "more_vert",
            "その他の操作",
            40.,
            ButtonStyle::Standard,
            &self.theme,
        )
        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            cx.stop_propagation();
            this.open_track_menu(track.clone(), origin, event.position(), window, cx);
            if matches!(event, ClickEvent::Keyboard(_)) {
                // 表示されてから先頭の項目を選ぶ
                cx.on_next_frame(window, |_, window, cx| {
                    cx.on_next_frame(window, |this, window, cx| {
                        this.move_focus(false, window, cx)
                    });
                    cx.notify();
                });
            }
        }))
    }

    fn open_track_menu(
        &mut self,
        track: Track,
        origin: Origin,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.menu_items(&track, origin);
        self.open_menu(Some(track), items, position, window, cx);
    }

    fn open_menu(
        &mut self,
        track: Option<Track>,
        items: Vec<(&'static str, SharedString, Action)>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.enter_overlay(window, cx);
        self.menu = Some(ContextMenu {
            track,
            items,
            position,
        });
        self.menu_shown = self.menu.clone();
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.leave_overlay(window, cx);
        cx.notify();
    }

    fn menu_items(
        &self,
        track: &Track,
        origin: Origin,
    ) -> Vec<(&'static str, SharedString, Action)> {
        let liked = self.library.is_liked(&track.id);
        let mut items: Vec<(_, SharedString, _)> = vec![
            ("playlist_play", "次に再生".into(), Action::PlayNext),
            ("queue_music", "キューに追加".into(), Action::Enqueue),
            (
                "playlist_add",
                "プレイリストに追加".into(),
                Action::AddToPlaylist,
            ),
            if liked {
                (
                    "favorite-fill",
                    "お気に入りから削除".into(),
                    Action::ToggleLike,
                )
            } else {
                ("favorite", "お気に入りに追加".into(), Action::ToggleLike)
            },
            copy_url_item(track.url()),
        ];

        if let Some(id) = track.album.as_ref().and_then(|a| a.id.clone()) {
            let route = Route::Collection(CardKind::Album, id);
            if self.page().route != route {
                items.push(("album", "アルバムに移動".into(), Action::Open(route)));
            }
        }
        let artists: Vec<_> = track
            .artists
            .iter()
            .filter_map(|a| Some((a.id.clone()?, &a.name)))
            .collect();
        let single = artists.len() == 1;
        for (id, name) in artists {
            let route = Route::Collection(CardKind::Artist, id);
            if self.page().route == route {
                continue;
            }
            let label = if single {
                "アーティストに移動".into()
            } else {
                format!("{name}に移動").into()
            };
            items.push(("person", label, Action::Open(route)));
        }

        match origin {
            Origin::Playlist(id, index) => items.push((
                "delete",
                "プレイリストから削除".into(),
                Action::RemoveFromPlaylist(id, index),
            )),
            Origin::History => items.push((
                "delete",
                "再生履歴から削除".into(),
                Action::RemoveFromHistory,
            )),
            // 再生中の曲はキューから外せない
            Origin::Queue(index) if index != self.queue.index => items.push((
                "close",
                "キューから削除".into(),
                Action::RemoveFromQueue(index),
            )),
            _ => {}
        }
        items
    }

    fn run_menu_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ContextMenu { track, .. }) = self.menu.take() else {
            return;
        };
        self.leave_overlay(window, cx);
        cx.notify();
        if let Action::CopyUrl(url) = action {
            return self.copy_url(url, cx);
        }
        let Some(track) = track else {
            return;
        };
        match action {
            Action::PlayNext => self.enqueue(track, cx),
            Action::Enqueue => self.append_to_queue(track, cx),
            Action::AddToPlaylist => {
                self.open_dialog(Dialog::Add(Box::new(track)), window, cx);
            }
            Action::ToggleLike => self.library.toggle_like(&track),
            Action::CopyUrl(_) => unreachable!(),
            Action::Open(route) => self.navigate(route, cx),
            Action::RemoveFromHistory => self.remove_from_history(&track.id, cx),
            // 開いている間に並びが変わっていたら何もしない
            Action::RemoveFromPlaylist(id, index) => {
                let same = self
                    .library
                    .playlist(id)
                    .and_then(|p| p.tracks.get(index))
                    .is_some_and(|t| t.id == track.id);
                if same {
                    self.remove_from_playlist(id, index, cx);
                }
            }
            Action::RemoveFromQueue(index) => {
                if self
                    .queue
                    .tracks
                    .get(index)
                    .is_some_and(|t| t.id == track.id)
                {
                    self.queue.remove(index);
                }
            }
        }
    }

    pub(super) fn render_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = &self.theme;
        let menu = self.menu_shown.as_ref()?;
        let open = self.menu.is_some();
        let items = menu.items.iter().cloned().enumerate();
        let panel = div()
            .id("context-menu")
            .when(open, |el| el.track_focus(&self.overlay_focus))
            .role(Role::Menu)
            .occlude()
            .flex()
            .flex_col()
            .w(px(260.))
            .p_1()
            .rounded(px(16.))
            .bg(t.surface_container_low)
            .shadow_lg()
            // 背後の閉じる操作に伝えない
            .on_any_mouse_down(|_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .children(items.map(|(i, (name, label, action))| {
                pressable(("menu-item", i), label.clone(), 12., 12., t)
                    .inner_ring()
                    .role(Role::MenuItem)
                    .flex()
                    .items_center()
                    .gap_3()
                    .h(px(44.))
                    .px_3()
                    .type_style(Type::LabelLarge)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.on_surface.opacity(0.08)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run_menu_action(action.clone(), window, cx);
                    }))
                    .child(icon(name, 20., t.on_surface_variant))
                    .child(div().flex_1().min_w_0().truncate().child(label))
            }))
            .when(!open, |el| el.child(shield()));
        let close =
            |this: &mut Self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>| {
                this.close_menu(window, cx);
            };
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .when(open, |el| {
                    el.occlude()
                        .on_mouse_down(MouseButton::Left, cx.listener(close))
                        .on_mouse_down(MouseButton::Right, cx.listener(close))
                })
                .child(
                    anchored()
                        .position(menu.position)
                        .snap_to_window_with_margin(px(8.))
                        .child(reveal("context-menu-reveal", open, div().child(panel))),
                )
                .into_any_element(),
        )
    }
}
