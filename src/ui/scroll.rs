use std::{cell::Cell, rc::Rc, time::Instant};

use gpui::{App, Pixels, ScrollEvent, ScrollHandle, Window, point, px};

/// 縦スクロールのホイール操作を滑らかにする
#[derive(Default)]
pub struct SmoothScroll {
    pub handle: ScrollHandle,
    wheel: Rc<Cell<bool>>,
    shown: Cell<Pixels>,
    target: Cell<Option<Pixels>>,
    frame: Cell<Option<Instant>>,
}

impl SmoothScroll {
    /// 対象の要素の`on_scroll`に渡す
    pub fn listener(&self) -> impl Fn(&ScrollEvent, &mut Window, &mut App) + 'static {
        let wheel = self.wheel.clone();
        // タッチパッドなどの精密な入力はそのまま反映する
        move |event, _, _| wheel.set(!event.delta.precise())
    }

    /// `distance`だけ滑らかに動かす
    pub fn scroll_by(&self, distance: Pixels) {
        let max = self.handle.max_offset().y.max(px(0.));
        let target = self.target.get().unwrap_or(self.handle.offset().y) + distance;
        self.target.set(Some(target.min(px(0.)).max(-max)));
    }

    /// ホイールで動いた分を目標に積み、毎フレーム寄せる
    pub fn update(&self, window: &mut Window, cx: &App) {
        let offset = self.handle.offset();
        let shown = self.shown.get();
        let mut y = offset.y;
        if self.wheel.take() {
            let max = self.handle.max_offset().y.max(px(0.));
            let target = self.target.get().unwrap_or(shown) + (offset.y - shown);
            self.target.set(Some(target.min(px(0.)).max(-max)));
            y = shown;
        } else if offset.y != shown {
            // 別の操作で動いた場合は打ち切る
            self.target.set(None);
        }
        if let Some(target) = self.target.get() {
            let now = Instant::now();
            let elapsed = self
                .frame
                .replace(Some(now))
                .map_or(0.007, |last| (now - last).as_secs_f32().min(0.033));
            let distance = target - y;
            if distance.abs() > px(0.5) && !cx.reduce_motion() {
                y += distance * (1. - (-18. * elapsed).exp());
                window.request_animation_frame();
            } else {
                y = target;
                self.target.set(None);
            }
        }
        if self.target.get().is_none() {
            self.frame.set(None);
        }
        self.handle.set_offset(point(offset.x, y));
        self.shown.set(y);
    }
}
