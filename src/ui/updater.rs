//! アプリの更新の確認と適用

use gpui::{Context, prelude::*};

use super::{Root, components::*, settings::setting_row};
use crate::update::{self, Applied, Install, Release};

#[derive(Default)]
pub(super) enum State {
    #[default]
    Idle,
    Checking,
    Latest,
    Available(Release),
    Applying(Release),
}

impl Root {
    /// `manual`でなければ、更新があるときだけ知らせる
    pub(super) fn check_update(&mut self, manual: bool, cx: &mut Context<Self>) {
        if update::install_kind() == Install::Managed
            || matches!(self.update, State::Checking | State::Applying(_))
        {
            return;
        }
        self.update = State::Checking;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = update::check().await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Some(release)) => {
                        this.notify_message(
                            format!(
                                "aburio {}が利用できます。設定から更新できます",
                                release.version
                            ),
                            cx,
                        );
                        this.update = State::Available(release);
                    }
                    Ok(None) => this.update = State::Latest,
                    Err(e) => {
                        this.update = State::Idle;
                        if manual {
                            this.notify_message(format!("更新を確認できません: {e:#}"), cx);
                        } else {
                            eprintln!("更新を確認できません: {e:#}");
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_update(&mut self, cx: &mut Context<Self>) {
        let State::Available(release) = &self.update else {
            return;
        };
        let release = release.clone();
        if update::install_kind() == Install::Manual {
            cx.open_url(&format!("{}/tag/v{}", update::RELEASES, release.version));
            return;
        }
        self.update = State::Applying(release.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = update::apply(release.clone()).await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Applied::Restart(path)) => {
                    cx.set_restart_path(path);
                    cx.restart();
                }
                Ok(Applied::Quit) => cx.quit(),
                Err(e) => {
                    this.update = State::Available(release);
                    this.notify_message(format!("更新できません: {e:#}"), cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn update_row(&self, cx: &mut Context<Self>) -> Pressable {
        let t = &self.theme;
        let kind = update::install_kind();
        let current = env!("CARGO_PKG_VERSION");
        let (description, label) = match &self.update {
            State::Idle => (format!("現在のバージョンは{current}です"), "更新を確認"),
            State::Checking => ("確認しています".into(), "更新を確認"),
            State::Latest => (format!("{current}は最新です"), "更新を確認"),
            State::Available(release) => (
                match kind {
                    Install::MacPkg => format!(
                        "{}があります。アプリを終了してインストーラーを開きます",
                        release.version
                    ),
                    Install::Manual => format!("{}があります", release.version),
                    _ => format!("{}があります。更新後に起動し直します", release.version),
                },
                if kind == Install::Manual {
                    "ダウンロードページ"
                } else {
                    "更新する"
                },
            ),
            State::Applying(release) => (
                format!("{}をダウンロードしています", release.version),
                "更新する",
            ),
        };
        let busy = matches!(self.update, State::Checking | State::Applying(_));
        let action = button(
            "app-update",
            "repeat",
            label,
            ButtonSize::Small,
            ButtonStyle::Tonal,
            t,
        )
        .when(busy, |el| el.opacity(0.38))
        .on_click(cx.listener(|this, _, _, cx| match this.update {
            State::Available(_) => this.apply_update(cx),
            _ => this.check_update(true, cx),
        }));
        setting_row("aburio", description, t).child(action)
    }
}
