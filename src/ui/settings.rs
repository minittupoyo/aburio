//! 設定画面

use gpui::{
    AnimationExt, AnyElement, Context, Role, SharedString, SpringAnimation, Task, div, prelude::*,
    px,
};

use super::{Root, components::*, playlist::Dialog};
use crate::{
    library::Appearance,
    listenbrainz,
    theme::{self, DEFAULT_SEED, Theme, Type, TypeScale},
    tools, update,
};

const APPEARANCES: [(&str, &str, Appearance); 3] = [
    ("theme-system", "システム", Appearance::System),
    ("theme-light", "ライト", Appearance::Light),
    ("theme-dark", "ダーク", Appearance::Dark),
];
const IMAGE_CACHE_CHOICES: [usize; 3] = [48, 96, 192];

#[derive(Clone, Copy)]
enum Toggle {
    CheckUpdates,
    Radio,
    History,
    Color,
    Lrclib,
    Reshuffle,
    HideVideos,
    Scrobble,
    ReduceMotion,
}

impl Root {
    fn toggle_setting(&mut self, toggle: Toggle, cx: &mut Context<Self>) {
        let settings = &mut self.library.settings;
        let value = match toggle {
            Toggle::CheckUpdates => &mut settings.check_updates,
            Toggle::Radio => &mut settings.radio,
            Toggle::History => &mut settings.history,
            Toggle::Color => &mut settings.artwork_color,
            Toggle::Lrclib => &mut settings.lrclib,
            Toggle::Reshuffle => &mut settings.reshuffle_home,
            Toggle::HideVideos => &mut settings.hide_videos,
            Toggle::Scrobble => &mut settings.scrobble,
            Toggle::ReduceMotion => &mut settings.reduce_motion,
        };
        *value = !*value;
        let on = *value;
        self.library.save();
        // 再生中の曲にもすぐ反映する
        match toggle {
            Toggle::Radio if on => self.extend_queue(cx),
            Toggle::Radio => self.radio_task = Task::ready(()),
            Toggle::Color if on => {
                if let Some(track) = self.queue.current().cloned() {
                    self.update_color(&track, cx);
                }
            }
            Toggle::Color => {
                self.color_task = Task::ready(());
                self.set_seed(DEFAULT_SEED, cx);
            }
            Toggle::Lrclib => {
                self.api.clear_lyrics();
                self.lyrics_id.clear();
                self.load_lyrics(cx);
            }
            Toggle::HideVideos => {
                self.api.clear_home();
                self.radio_task = Task::ready(());
                self.extend_queue(cx);
            }
            Toggle::ReduceMotion => cx.set_reduce_motion(on),
            Toggle::History | Toggle::Reshuffle | Toggle::Scrobble | Toggle::CheckUpdates => {}
        }
        cx.notify();
    }

    fn set_image_cache(&mut self, megabytes: usize, cx: &mut Context<Self>) {
        self.library.settings.image_cache_mb = megabytes;
        self.library.save();
        cx.notify();
    }

    fn set_appearance(&mut self, appearance: Appearance, cx: &mut Context<Self>) {
        self.library.settings.appearance = appearance;
        self.library.save();
        self.set_seed(self.seed, cx);
    }

    fn update_tools(&mut self, cx: &mut Context<Self>) {
        self.notify_message("yt-dlpとDenoの更新を確認しています", cx);
        cx.spawn(async move |this, cx| {
            let message = match tools::ensure(true).await {
                Ok(_) => "yt-dlpとDenoは最新です".into(),
                Err(e) => format!("更新できません: {e:#}"),
            };
            let _ = this.update(cx, |this, cx| this.notify_message(message, cx));
        })
        .detach();
    }

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.theme;
        let settings = &self.library.settings;

        let appearances =
            div()
                .flex()
                .gap(px(2.))
                .children(APPEARANCES.map(|(id, label, value)| {
                    let selected = settings.appearance == value;
                    let (first, last) = (value == APPEARANCES[0].2, value == APPEARANCES[2].2);
                    connected_button(id, label, selected, first, last, t)
                        .role(Role::RadioButton)
                        .aria_toggled(toggled(selected))
                        .px_4()
                        .on_click(cx.listener(move |this, _, _, cx| this.set_appearance(value, cx)))
                }));
        let choices = div()
            .flex()
            .gap(px(2.))
            .children(IMAGE_CACHE_CHOICES.map(|mb| {
                let selected = settings.image_cache_mb == mb;
                let (first, last) = (mb == IMAGE_CACHE_CHOICES[0], mb == IMAGE_CACHE_CHOICES[2]);
                connected_button(
                    ("image-cache", mb),
                    format!("{mb}MB"),
                    selected,
                    first,
                    last,
                    t,
                )
                .role(Role::RadioButton)
                .aria_toggled(toggled(selected))
                .px_4()
                .on_click(cx.listener(move |this, _, _, cx| this.set_image_cache(mb, cx)))
            }));
        let action = |id: &'static str, icon: &str, label: &'static str| {
            button(id, icon, label, ButtonSize::Small, ButtonStyle::Tonal, t)
        };

        let token = if settings.listenbrainz_token.is_empty() {
            "スクロブルに必要です"
        } else {
            "設定済みです"
        };
        let instance = if settings.listenbrainz_url.is_empty() {
            listenbrainz::DEFAULT_URL.to_string()
        } else {
            settings.listenbrainz_url.clone()
        };
        let mut sections = vec![
            (
                "再生",
                vec![
                    self.switch_row(
                        Toggle::Radio,
                        settings.radio,
                        "関連曲の自動追加",
                        "キューの残りが少なくなると、関連する曲を追加します",
                        cx,
                    ),
                    self.switch_row(
                        Toggle::History,
                        settings.history,
                        "再生履歴の記録",
                        "30秒以上(短い曲は半分以上)聞いた曲を、最近再生した曲とクイックピックに使います",
                        cx,
                    ),
                ],
            ),
            (
                "表示",
                vec![
                    setting_row("テーマ", "システムに合わせるか、明るさを固定します", t)
                        .child(appearances),
                    self.switch_row(
                        Toggle::Color,
                        settings.artwork_color,
                        "ジャケットに合わせた配色",
                        "再生中の曲のジャケットから配色を作ります",
                        cx,
                    ),
                    self.switch_row(
                        Toggle::HideVideos,
                        settings.hide_videos,
                        "動画を非表示",
                        "検索結果、アーティストやプレイリストのページ、自動追加する曲などから動画を除きます",
                        cx,
                    ),
                    self.switch_row(
                        Toggle::Reshuffle,
                        settings.reshuffle_home,
                        "ホームを毎回更新",
                        "オフの場合、30分間は同じ内容を表示します",
                        cx,
                    ),
                    self.switch_row(
                        Toggle::ReduceMotion,
                        settings.reduce_motion,
                        "動きを減らす",
                        "画面の切り替えやスクロールのアニメーションを省きます",
                        cx,
                    ),
                ],
            ),
            (
                "歌詞",
                vec![self.switch_row(
                    Toggle::Lrclib,
                    settings.lrclib,
                    "LRCLIBの同期歌詞",
                    "曲名やアーティスト名をLRCLIBに送信します。オフの場合はYouTube Musicの歌詞を表示します",
                    cx,
                )],
            ),
            (
                "ListenBrainz",
                vec![
                    self.switch_row(
                        Toggle::Scrobble,
                        settings.scrobble,
                        "スクロブル",
                        "ユーザートークンを設定すると、聞いた曲の情報を送信します",
                        cx,
                    ),
                    setting_row("ユーザートークン", token, t)
                        .child(self.edit_button("listenbrainz-token", || Dialog::ListenBrainzToken, cx)),
                    setting_row("インスタンス", instance, t)
                        .child(self.edit_button("listenbrainz-url", || Dialog::ListenBrainzUrl, cx)),
                ],
            ),
            (
                "データ",
                vec![
                    setting_row("画像キャッシュの上限", "大きくすると、画像の再読み込みが減ります", t).child(choices),
                    setting_row(
                        "取得した情報のキャッシュ",
                        "ページと歌詞を次の表示で取得し直します",
                        t,
                    )
                    .child(action("clear-cache", "delete", "消去").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.api.clear_cache();
                            this.notify_message("キャッシュを消去しました", cx);
                        }),
                    )),
                    setting_row("再生履歴", "最近再生した曲の一覧をすべて消去します", t).child(
                        action("clear-history", "delete", "消去").on_click(cx.listener(
                            |this, _, window, cx| {
                                this.open_dialog(Dialog::ClearHistory, window, cx);
                            },
                        )),
                    ),
                    setting_row("yt-dlpとDeno", "曲を再生できない場合は、更新を確認してください", t).child(
                        action("update-tools", "repeat", "更新を確認")
                            .on_click(cx.listener(|this, _, _, cx| this.update_tools(cx))),
                    ),
                ],
            ),
        ];
        // パッケージマネージャーが更新する場合は出さない
        if update::install_kind() != update::Install::Managed {
            sections.push((
                "アップデート",
                vec![
                    self.switch_row(
                        Toggle::CheckUpdates,
                        settings.check_updates,
                        "起動時に更新を確認",
                        "GitHubに新しいバージョンがあるか確認します",
                        cx,
                    ),
                    self.update_row(cx),
                ],
            ));
        }

        div()
            .flex()
            .flex_col()
            .gap_8()
            .max_w(px(720.))
            .children(sections.into_iter().map(|(title, rows)| {
                let last = rows.len() - 1;
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(headline(title))
                    .child(
                        div().flex().flex_col().gap(px(2.)).children(
                            rows.into_iter()
                                .enumerate()
                                .map(|(i, row)| row.edges(i == 0, i == last)),
                        ),
                    )
            }))
            .child(
                div()
                    .type_style(Type::BodySmall)
                    .text_color(t.on_surface_variant)
                    .child(concat!("aburio ", env!("CARGO_PKG_VERSION"))),
            )
            .into_any_element()
    }

    fn edit_button(
        &self,
        id: &'static str,
        dialog: fn() -> Dialog,
        cx: &mut Context<Self>,
    ) -> Pressable {
        button(
            id,
            "edit",
            "変更",
            ButtonSize::Small,
            ButtonStyle::Tonal,
            &self.theme,
        )
        .on_click(cx.listener(move |this, _, window, cx| this.open_dialog(dialog(), window, cx)))
    }

    /// 行全体を押して切り替える
    fn switch_row(
        &self,
        toggle: Toggle,
        on: bool,
        title: &'static str,
        description: &'static str,
        cx: &mut Context<Self>,
    ) -> Pressable {
        let t = &self.theme;
        let (track, border, thumb) = if on {
            (t.primary, t.primary, t.on_primary)
        } else {
            (
                t.surface_container_highest,
                t.on_surface_variant,
                t.on_surface_variant,
            )
        };
        let switch = div()
            .relative()
            .flex_none()
            .w(px(52.))
            .h(px(32.))
            .rounded(px(16.))
            .border_2()
            .border_color(border)
            .bg(track)
            .child(div().absolute().bg(thumb).with_spring(
                SharedString::from(format!("switch-{title}")),
                SpringAnimation::new(theme::spatial_fast()).to(if on { 1. } else { 0. }),
                |el, v: f32| {
                    // つまみはオンで大きくなる
                    let size = 16. + 8. * v;
                    el.size(px(size))
                        .rounded(px(size / 2.))
                        .top(px((28. - size) / 2.))
                        .left(px(6. - 4. * v + 20. * v))
                },
            ));
        setting_row(title, description, t)
            .operable(Role::Switch, title, 16.)
            .aria_description(description)
            .aria_toggled(toggled(on))
            .cursor_pointer()
            .hover(|s| s.bg(t.surface_container_high))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_setting(toggle, cx)))
            .child(switch)
    }
}

pub(super) fn setting_row(
    title: &'static str,
    description: impl Into<SharedString>,
    t: &Theme,
) -> Pressable {
    segment(title, t)
        .flex()
        .items_center()
        .gap_4()
        .min_h(px(72.))
        .px_4()
        .py_3()
        .bg(t.surface_container)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(div().type_style(Type::BodyLargeEmphasized).child(title))
                .child(
                    div()
                        .type_style(Type::BodySmall)
                        .text_color(t.on_surface_variant)
                        .child(description.into()),
                ),
        )
}
