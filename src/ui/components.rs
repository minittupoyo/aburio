//! M3 Expressiveのコンポーネント

use std::{
    f32::consts::TAU,
    sync::Arc,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, AppContext, BorderStyle, Bounds, Context,
    Corners, Div, ElementId, FocusHandle, Font, FontFeatures, Global, Hsla, Interactivity, LineCap,
    LineJoin, MouseButton, MouseDownEvent, ObjectFit, PathBuilder, PathStyle, Pixels, Role,
    SharedString, SpringAnimation, Stateful, StrokeOptions, StyleRefinement, Svg, Toggled, Window,
    canvas, div, fill, font, img, point, prelude::*, px, quad, sampled_easing, size, svg,
};

use crate::{
    model::resize_thumb,
    theme::{self, Theme, Type, TypeScale},
};

pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

#[derive(Clone, Copy, PartialEq)]
pub enum ButtonStyle {
    Text,
    Standard,
    Tonal,
    Filled,
    /// 元に戻せない操作の確定
    Danger,
}

#[derive(Clone, Copy)]
pub enum ButtonSize {
    Small,
    Medium,
}

/// 押せる範囲の最小の大きさ
const MIN_TARGET: f32 = 48.;
const FOCUS_RING: f32 = 3.;
const FOCUS_RING_OFFSET: f32 = 2.;
pub const PRESSABLE_GROUP: &str = "pressable";
/// リストの外側の角丸
const LIST_RADIUS: f32 = 16.;

/// マウスで押したときにフォーカスを置く先
pub struct DefaultFocus(pub FocusHandle);

impl Global for DefaultFocus {}

/// Tabで移動した先の位置。画面外ならスクロールする
#[derive(Default)]
pub struct FocusReveal {
    pub wanted: bool,
    pub bounds: Option<Bounds<Pixels>>,
}

impl Global for FocusReveal {}

/// 押した部品にフォーカスを残すと、Spaceが再生の操作でなくなる
pub fn keep_default_focus(_: &MouseDownEvent, window: &mut Window, cx: &mut App) {
    if let Some(focus) = cx.try_global::<DefaultFocus>().map(|f| f.0.clone()) {
        window.focus(&focus, cx);
        window.prevent_default();
    }
}

/// Tabで移動でき、読み上げに対応した要素にする
pub fn operable(el: Stateful<Div>, role: Role, label: impl Into<SharedString>) -> Stateful<Div> {
    el.tab_index(0)
        .role(role)
        .aria_label(label)
        .on_any_mouse_down(keep_default_focus)
}

pub fn toggled(on: bool) -> Toggled {
    if on { Toggled::True } else { Toggled::False }
}

/// 押下中は角丸がなめらかに変わる(shape morph)
#[derive(IntoElement)]
pub struct Pressable {
    id: ElementId,
    base: Stateful<Div>,
    /// 押せる範囲より小さく見せる場合の、見た目の部分
    visual: Option<Div>,
    radius: f32,
    pressed_radius: f32,
    /// まとまりの外側にあたる角。左上から時計回り
    outer: (f32, [bool; 4]),
    interactive: bool,
    ring: Hsla,
    ring_inset: f32,
}

pub fn pressable(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    radius: f32,
    pressed_radius: f32,
    t: &Theme,
) -> Pressable {
    surface(id, radius, t).operable(Role::Button, label, pressed_radius)
}

/// 押せない行など、形だけを揃える要素
pub fn surface(id: impl Into<ElementId>, radius: f32, t: &Theme) -> Pressable {
    let id = id.into();
    Pressable {
        base: div().id(id.clone()).relative().group(PRESSABLE_GROUP),
        id,
        visual: None,
        radius,
        pressed_radius: radius,
        outer: (0., [false; 4]),
        interactive: false,
        ring: t.secondary,
        ring_inset: -(FOCUS_RING + FOCUS_RING_OFFSET),
    }
}

/// セグメントリストの行
pub fn segment(id: impl Into<ElementId>, t: &Theme) -> Pressable {
    surface(id, 4., t).inner_ring()
}

/// connected button groupのボタン
pub fn connected_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    first: bool,
    last: bool,
    t: &Theme,
) -> Pressable {
    let label = label.into();
    let (bg, fg) = if selected {
        (t.primary, t.on_primary)
    } else {
        (t.surface_container_highest, t.on_surface_variant)
    };
    let hover = bg.blend(fg.opacity(0.08));
    let mut el = pressable(id, label.clone(), if selected { 20. } else { 8. }, 4., t)
        .outer(20., [first, last, last, first])
        .inner_ring();
    if selected {
        el.ring = t.on_primary;
    }
    el.flex()
        .items_center()
        .justify_center()
        .h(px(40.))
        .bg(bg)
        .text_color(fg)
        .type_style(Type::LabelLarge)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(label)
}

impl Pressable {
    pub fn operable(
        mut self,
        role: Role,
        label: impl Into<SharedString>,
        pressed_radius: f32,
    ) -> Self {
        self.base = operable(self.base, role, label);
        self.interactive = true;
        self.pressed_radius = pressed_radius;
        self
    }

    fn outer(mut self, radius: f32, corners: [bool; 4]) -> Self {
        self.outer = (radius, corners);
        self
    }

    /// リストの両端だけ大きく丸める
    pub fn edges(self, first: bool, last: bool) -> Self {
        self.outer(LIST_RADIUS, [first, first, last, last])
    }

    /// 選択中の行は全体を丸める
    pub fn selected_shape(mut self, selected: bool) -> Self {
        if selected {
            self.radius = LIST_RADIUS;
        }
        self
    }

    /// 端が切れる場所では、フォーカスの枠を内側に描く
    pub fn inner_ring(mut self) -> Self {
        self.ring_inset = 0.;
        self
    }

    /// 高さ`height`の見た目のまま、押せる範囲を広げる。縦の配置には影響しない
    fn with_visual(mut self, visual: Div, height: f32) -> Self {
        let target = height.max(MIN_TARGET);
        self.base = self
            .base
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(target))
            .min_w(px(MIN_TARGET))
            .my(px((height - target) / 2.));
        self.visual = Some(visual);
        self
    }
}

fn round<E: Styled>(el: E, radius: f32, (outer, [tl, tr, br, bl]): (f32, [bool; 4])) -> E {
    let r = |on: bool| {
        px(if on {
            radius.max(outer)
        } else {
            radius.max(0.)
        })
    };
    el.rounded_tl(r(tl))
        .rounded_tr(r(tr))
        .rounded_br(r(br))
        .rounded_bl(r(bl))
}

impl Styled for Pressable {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Pressable {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.base.extend(elements);
    }
}

impl InteractiveElement for Pressable {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl StatefulInteractiveElement for Pressable {}

impl RenderOnce for Pressable {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let pressed = *state.read(cx);
        let set = move |value: bool| {
            let state = state.clone();
            move |cx: &mut App| {
                state.update(cx, |pressed, cx| {
                    if *pressed != value {
                        *pressed = value;
                        cx.notify();
                    }
                })
            }
        };
        let (down, up, up_out) = (set(true), set(false), set(false));
        let mut base = self.base;
        let mut ring = None;
        if self.interactive {
            let focus = window
                .use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle())
                .read(cx)
                .clone()
                .tab_index(0)
                .tab_stop(true);
            if focus.is_focused(window) && window.last_input_was_keyboard() {
                let inset = px(self.ring_inset);
                let (outer, corners) = self.outer;
                let outer = (outer - self.ring_inset, corners);
                ring = Some(
                    round(div(), self.radius - self.ring_inset, outer)
                        .absolute()
                        .top(inset)
                        .bottom(inset)
                        .left(inset)
                        .right(inset)
                        .border(px(FOCUS_RING))
                        .border_color(self.ring)
                        .child(report_focus()),
                );
            }
            base = base
                .track_focus(&focus)
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    // 中のボタンを押したときは変形しない
                    if !window.default_prevented() {
                        down(cx)
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_, _, cx| up(cx))
                .on_mouse_up_out(MouseButton::Left, move |_, _, cx| up_out(cx));
        }
        let shape = SpringAnimation::new(theme::press()).to(if pressed {
            self.pressed_radius
        } else {
            self.radius
        });
        let id = (self.id, "press");
        let outer = self.outer;
        match self.visual {
            Some(visual) => base
                .child(visual.relative().children(ring).with_spring(
                    id,
                    shape,
                    move |el, v: f32| round(el, v, outer),
                ))
                .into_any_element(),
            None => base
                .children(ring)
                .with_spring(id, shape, move |el, v: f32| round(el, v, outer))
                .into_any_element(),
        }
    }
}

fn report_focus() -> impl IntoElement {
    canvas(
        |bounds, window, cx| {
            let reveal = cx.default_global::<FocusReveal>();
            if std::mem::take(&mut reveal.wanted) {
                reveal.bounds = Some(bounds);
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .size_full()
}

/// 同梱フォントはフォールバック先にできないOSがあるため、欧文と和文を結合している
pub fn ui_font() -> Font {
    font("Aburio Sans")
}

struct Tooltip {
    generation: usize,
    text: SharedString,
    bg: Hsla,
    fg: Hsla,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.generation != TOOLTIP_GENERATION.load(Ordering::Relaxed) {
            return div();
        }
        // カーソルに重ならないように下へずらす
        div().pt_2().child(
            div()
                .max_w(px(360.))
                .px_2()
                .py_1()
                .rounded(px(4.))
                .bg(self.bg)
                .text_color(self.fg)
                .font(ui_font())
                .type_style(Type::BodySmall)
                .shadow_md()
                .child(self.text.clone()),
        )
    }
}

static TOOLTIP_GENERATION: AtomicUsize = AtomicUsize::new(0);

/// 表示待ちも含め、今あるツールチップを出さないようにする
pub fn dismiss_tooltips() {
    TOOLTIP_GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// `tooltip`に渡すハンドラ
pub fn tip(
    text: impl Into<SharedString>,
    t: &Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    let (bg, fg) = (t.inverse_surface, t.inverse_on_surface);
    let generation = TOOLTIP_GENERATION.load(Ordering::Relaxed);
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tooltip {
            generation,
            text,
            bg,
            fg,
        })
        .into()
    }
}

pub fn icon_button(
    id: impl Into<ElementId>,
    name: &str,
    label: &'static str,
    size: f32,
    style: ButtonStyle,
    t: &Theme,
) -> Pressable {
    shaped_icon_button(id, name, label, size, size / 2., style, t)
}

/// オンの間は背景を付け、丸から角丸四角に変形する
pub fn toggle_button(
    id: impl Into<ElementId>,
    name: &str,
    label: &'static str,
    size: f32,
    on: bool,
    t: &Theme,
) -> Pressable {
    let (radius, style) = if on {
        (size * 0.3, ButtonStyle::Tonal)
    } else {
        (size / 2., ButtonStyle::Standard)
    };
    shaped_icon_button(id, name, label, size, radius, style, t).aria_toggled(toggled(on))
}

fn shaped_icon_button(
    id: impl Into<ElementId>,
    name: &str,
    label: &'static str,
    size: f32,
    radius: f32,
    style: ButtonStyle,
    t: &Theme,
) -> Pressable {
    let (bg, fg, hover) = button_colors(style, t);
    let icon_size = if size < 40. {
        20.
    } else {
        (size * 0.43).max(24.)
    };
    let visual = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .bg(bg)
        .group_hover(PRESSABLE_GROUP, move |s| s.bg(hover))
        .child(icon(name, icon_size, fg));
    pressable(id, label, radius, (size * 0.2).max(8.), t)
        .with_visual(visual, size)
        .cursor_pointer()
        .tooltip(tip(label, t))
}

/// 背景、文字、ホバー中の背景
fn button_colors(style: ButtonStyle, t: &Theme) -> (Hsla, Hsla, Hsla) {
    let clear = gpui::transparent_black();
    let filled = |bg: Hsla, fg: Hsla| (bg, fg, bg.blend(fg.opacity(0.08)));
    match style {
        ButtonStyle::Text => (clear, t.primary, t.primary.opacity(0.08)),
        ButtonStyle::Standard => (clear, t.on_surface_variant, t.on_surface.opacity(0.08)),
        ButtonStyle::Tonal => filled(t.secondary_container, t.on_secondary_container),
        ButtonStyle::Filled => filled(t.primary, t.on_primary),
        ButtonStyle::Danger => filled(t.error, t.on_error),
    }
}

/// `Medium`は画面の主な操作に使う
pub fn button<'a>(
    id: impl Into<ElementId>,
    icon_name: impl Into<Option<&'a str>>,
    label: impl Into<SharedString>,
    size: ButtonSize,
    style: ButtonStyle,
    t: &Theme,
) -> Pressable {
    let (bg, fg, hover) = button_colors(style, t);
    let label = label.into();
    let (height, padding, icon_size, text, pressed_radius) = match size {
        ButtonSize::Small => (40., 16., 20., Type::LabelLarge, 8.),
        ButtonSize::Medium => (56., 24., 24., Type::TitleMedium, 12.),
    };
    let visual = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(height))
        .px(px(padding))
        .bg(bg)
        .text_color(fg)
        .type_style(text)
        .group_hover(PRESSABLE_GROUP, move |s| s.bg(hover))
        .children(icon_name.into().map(|name| icon(name, icon_size, fg)))
        .child(label.clone());
    pressable(id, label, height / 2., pressed_radius, t)
        .with_visual(visual, height)
        .cursor_pointer()
}

/// 現れるときの動き
#[derive(Clone, Copy, PartialEq)]
pub enum Enter {
    /// その場で現れる
    Fade,
    /// 下からせり上がる
    Rise,
    /// 階層を進む
    Forward,
    /// 階層を戻る
    Backward,
}

/// `id`が変わるたびに再生される
pub fn enter(id: impl Into<ElementId>, motion: Enter, el: Div) -> impl IntoElement {
    let (duration, spatial) = sampled_easing(theme::spatial_default(), 0.001);
    let (fade, effects) = sampled_easing(theme::effects_default(), 0.001);
    let fade = duration.as_secs_f32() / fade.as_secs_f32();
    el.relative()
        .with_animation(id, Animation::new(duration), move |el, v| {
            let el = el.opacity(effects((v * fade).min(1.)).clamp(0., 1.));
            let rest = px(1. - spatial(v));
            match motion {
                Enter::Fade => el,
                Enter::Rise => el.top(rest * 24.),
                Enter::Forward => el.left(rest * 32.),
                Enter::Backward => el.left(rest * -32.),
            }
        })
}

/// `open`に合わせて現れたり消えたりする
pub fn reveal(id: &'static str, open: bool, el: Div) -> impl IntoElement {
    let to = if open { 1. } else { 0. };
    let el = el.with_spring(
        "reveal-fade",
        SpringAnimation::new(theme::effects_default())
            .to(to)
            .from(0.),
        |el, v: f32| el.opacity(v.clamp(0., 1.)),
    );
    div().relative().child(el).with_spring(
        id,
        SpringAnimation::new(theme::spatial_default())
            .to(to)
            .from(0.),
        |el, v: f32| el.top(px(24. * (1. - v))),
    )
}

/// 閉じるアニメーション中の要素を操作できなくする
pub fn shield() -> Div {
    div().absolute().top_0().left_0().size_full().occlude()
}

/// 時刻の桁がずれないように等幅数字にする
pub fn tabular_nums() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

pub fn headline(text: impl Into<SharedString>) -> Div {
    div().type_style(Type::HeadlineSmall).child(text.into())
}

pub fn artwork(url: &str, size: f32, radius: f32, t: &Theme) -> Div {
    scaled_artwork(url, size, size, radius, t)
}

/// 大きさ`size`の画像を`shown`で表示する。変形中に画像を取り直さない
pub fn scaled_artwork(url: &str, size: f32, shown: f32, radius: f32, t: &Theme) -> Div {
    let frame = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(shown))
        .rounded(px(radius))
        .bg(t.surface_container_highest);
    if url.is_empty() {
        frame.child(icon("music_note", shown * 0.4, t.on_surface_variant))
    } else {
        // HiDPIでもぼけないように表示の2倍を取得する
        frame.child(
            img(resize_thumb(url, size as u32 * 2))
                .size(px(shown))
                .rounded(px(radius))
                .object_fit(ObjectFit::Cover),
        )
    }
}

/// M3 Expressiveのローディング: 形を変えながら回る図形
pub fn loading_indicator(id: impl Into<ElementId>, size: f32, color: Hsla) -> impl IntoElement {
    const SHAPES: [(f32, f32); 5] = [(10., 0.08), (5., 0.12), (2., 0.14), (7., 0.1), (4., 0.13)];
    div().size(px(size)).flex_none().with_animation(
        id,
        Animation::new(Duration::from_millis(650 * SHAPES.len() as u64)).repeat(),
        move |el, delta| {
            let step = delta * SHAPES.len() as f32;
            let index = step as usize % SHAPES.len();
            let (a, b) = (SHAPES[index], SHAPES[(index + 1) % SHAPES.len()]);
            let p = step.fract();
            let mix = p * p * (3. - 2. * p);
            let rotation = (delta * 2. + (index as f32 + mix) * 0.25) * TAU;
            el.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let center = bounds.center();
                        let radius = f32::from(bounds.size.width) / 2. / 1.14;
                        let mut path = PathBuilder::fill();
                        for i in 0..=120 {
                            let angle = i as f32 / 120. * TAU;
                            let wave = a.1 * (a.0 * angle).cos() * (1. - mix)
                                + b.1 * (b.0 * angle).cos() * mix;
                            let r = radius * (1. + wave);
                            let (sin, cos) = (angle + rotation).sin_cos();
                            let to = center + point(px(r * cos), px(r * sin));
                            if i == 0 {
                                path.move_to(to);
                            } else {
                                path.line_to(to);
                            }
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                    },
                )
                .size_full(),
            )
        },
    )
}

fn pill(window: &mut Window, x: f32, y: f32, width: f32, height: f32, color: Hsla) {
    let bounds = Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
    window.paint_quad(fill(bounds, color).corner_radii(px(width.min(height) / 2.)));
}

/// つまみの状態
#[derive(Clone, Copy, Default)]
pub struct Handle {
    pub dragging: bool,
    /// フォーカスの枠の色
    pub ring: Option<Hsla>,
}

fn paint_handle(window: &mut Window, x: f32, y: f32, height: f32, color: Hsla, state: Handle) {
    let width = if state.dragging { 2. } else { 4. };
    pill(
        window,
        x - width / 2.,
        y - height / 2.,
        width,
        height,
        color,
    );
    if let Some(ring) = state.ring {
        let bounds = Bounds::new(
            point(px(x - 7.), px(y - height / 2. - 2.)),
            size(px(14.), px(height + 4.)),
        );
        window.paint_quad(quad(
            bounds,
            px(7.),
            gpui::transparent_black(),
            px(2.),
            ring,
            BorderStyle::Solid,
        ));
    }
}

/// つまみと前後のトラックの間隔
const HANDLE_GAP: f32 = 6.;

/// 再生済みが波形になるプログレスバー。`phase`で波を流す
pub fn paint_wavy_progress(
    bounds: Bounds<Pixels>,
    value: f32,
    amplitude: f32,
    phase: f32,
    (active, track): (Hsla, Hsla),
    state: Handle,
    window: &mut Window,
) {
    let x0 = f32::from(bounds.origin.x);
    let y = f32::from(bounds.center().y);
    let width = f32::from(bounds.size.width);
    let handle = x0 + width * value.clamp(0., 1.);

    // 線の端の丸みの分だけ短くする
    let end = handle - 2. - HANDLE_GAP - 2.;
    if end > x0 + 2. {
        let style = PathStyle::Stroke(StrokeOptions {
            line_width: 4.,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        });
        let mut path = PathBuilder::stroke(px(4.)).with_style(style);
        let mut x = x0 + 2.;
        let wave = |x: f32| {
            point(
                px(x),
                px(y + amplitude * ((x - x0) / 40. * TAU - phase).sin()),
            )
        };
        path.move_to(wave(x));
        while x < end {
            x = (x + 2.).min(end);
            path.line_to(wave(x));
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, active);
        }
    }
    let start = handle + 2. + HANDLE_GAP;
    if start < x0 + width {
        pill(window, start, y - 2., x0 + width - start, 4., track);
        pill(window, x0 + width - 4., y - 2., 4., 4., active);
    }
    paint_handle(window, handle, y, 20., active, state);
}

/// `colors`は再生済み、残り、終端の印
pub fn paint_slider(
    bounds: Bounds<Pixels>,
    value: f32,
    (active, track, stop): (Hsla, Hsla, Hsla),
    state: Handle,
    window: &mut Window,
) {
    const TRACK: f32 = 16.;
    let y = f32::from(bounds.center().y);
    // つまみが端からはみ出さないようにする
    let x0 = f32::from(bounds.origin.x) + 2.;
    let width = f32::from(bounds.size.width) - 4.;
    let handle = x0 + width * value.clamp(0., 1.);
    let mut segment = |from: f32, to: f32, left: f32, right: f32, color: Hsla| {
        if to - from < 2. {
            return;
        }
        let bounds = Bounds::new(
            point(px(from), px(y - TRACK / 2.)),
            size(px(to - from), px(TRACK)),
        );
        let limit = (to - from) / 2.;
        let (left, right) = (px(left.min(limit)), px(right.min(limit)));
        window.paint_quad(fill(bounds, color).corner_radii(Corners {
            top_left: left,
            bottom_left: left,
            top_right: right,
            bottom_right: right,
        }));
    };
    let gap = 2. + HANDLE_GAP;
    segment(x0, handle - gap, TRACK / 2., 2., active);
    segment(handle + gap, x0 + width, 2., TRACK / 2., track);
    if x0 + width - handle - gap > 12. {
        pill(window, x0 + width - 8., y - 2., 4., 4., stop);
    }
    paint_handle(window, handle, y, 44., active, state);
}
