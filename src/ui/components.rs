//! M3 Expressiveのコンポーネント

use std::{f32::consts::TAU, sync::Arc, time::Duration};

use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, AppContext, Bounds, Context, Div, ElementId,
    FocusHandle, Font, FontFeatures, FontWeight, Global, Hsla, Interactivity, LineCap, LineJoin,
    MouseButton, MouseDownEvent, ObjectFit, PathBuilder, PathStyle, Pixels, Role, SharedString,
    SpringAnimation, Stateful, StrokeOptions, StyleRefinement, Svg, Toggled, Window, canvas, div,
    fill, font, img, point, prelude::*, px, sampled_easing, size, svg,
};

use crate::{
    model::resize_thumb,
    theme::{self, Theme},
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
const PRESSABLE_GROUP: &str = "pressable";

/// マウスで押したときにフォーカスを置く先
pub struct DefaultFocus(pub FocusHandle);

impl Global for DefaultFocus {}

/// 押した部品にフォーカスを残すと、Spaceが再生の操作でなくなる
fn keep_default_focus(_: &MouseDownEvent, window: &mut Window, cx: &mut App) {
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

/// 押下中は角丸がなめらかに縮む(shape morph)
#[derive(IntoElement)]
pub struct Pressable {
    id: ElementId,
    base: Stateful<Div>,
    /// 押せる範囲より小さく見せる場合の、見た目の部分
    visual: Option<Div>,
    radius: f32,
    pressed_radius: f32,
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
    let id = id.into();
    Pressable {
        base: operable(div().id(id.clone()), Role::Button, label)
            .relative()
            .group(PRESSABLE_GROUP),
        id,
        visual: None,
        radius,
        pressed_radius,
        ring: t.secondary,
        ring_inset: -(FOCUS_RING + FOCUS_RING_OFFSET),
    }
}

impl Pressable {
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
        let focus = window
            .use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone()
            .tab_index(0)
            .tab_stop(true);
        let focused = focus.is_focused(window) && window.last_input_was_keyboard();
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
        let (inset, ring) = (px(self.ring_inset), self.ring);
        let ring_radius = px(self.radius - self.ring_inset);
        let ring = focused.then(|| {
            div()
                .absolute()
                .top(inset)
                .bottom(inset)
                .left(inset)
                .right(inset)
                .rounded(ring_radius)
                .border(px(FOCUS_RING))
                .border_color(ring)
        });
        let shape = SpringAnimation::new(theme::press()).to(if pressed {
            self.pressed_radius
        } else {
            self.radius
        });
        let id = (self.id, "press");
        let base = self
            .base
            .track_focus(&focus)
            .on_mouse_down(MouseButton::Left, move |_, _, cx| down(cx))
            .on_mouse_up(MouseButton::Left, move |_, _, cx| up(cx))
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| up_out(cx));
        match self.visual {
            Some(visual) => base
                .child(
                    visual
                        .relative()
                        .children(ring)
                        .with_spring(id, shape, |el, v: f32| el.rounded(px(v))),
                )
                .into_any_element(),
            None => base
                .children(ring)
                .with_spring(id, shape, |el, v: f32| el.rounded(px(v)))
                .into_any_element(),
        }
    }
}

/// 同梱フォントはフォールバック先にできないOSがあるため、欧文と和文を結合している
pub fn ui_font() -> Font {
    font("Aburio Sans")
}

struct Tooltip {
    text: SharedString,
    bg: Hsla,
    fg: Hsla,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // カーソルに重ならないように下へずらす
        div().pt_2().child(
            div()
                .max_w(px(360.))
                .px_2()
                .py_1()
                .rounded(px(8.))
                .bg(self.bg)
                .text_color(self.fg)
                .font(ui_font())
                .text_size(px(12.))
                .shadow_md()
                .child(self.text.clone()),
        )
    }
}

/// `tooltip`に渡すハンドラ
pub fn tip(
    text: impl Into<SharedString>,
    t: &Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    let (bg, fg) = (t.inverse_surface, t.inverse_on_surface);
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tooltip { text, bg, fg }).into()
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
    match style {
        ButtonStyle::Text => (clear, t.primary, t.primary.opacity(0.08)),
        ButtonStyle::Standard => (clear, t.on_surface_variant, t.on_surface.opacity(0.08)),
        ButtonStyle::Tonal => (
            t.secondary_container,
            t.on_secondary_container,
            t.secondary_container.opacity(0.88),
        ),
        ButtonStyle::Filled => (t.primary, t.on_primary, t.primary.opacity(0.88)),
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
    let (height, padding, icon_size, text_size, pressed_radius) = match size {
        ButtonSize::Small => (40., 16., 20., 14., 8.),
        ButtonSize::Medium => (56., 24., 24., 16., 12.),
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
        .text_size(px(text_size))
        .font_weight(FontWeight::BOLD)
        .group_hover(PRESSABLE_GROUP, move |s| s.bg(hover))
        .children(icon_name.into().map(|name| icon(name, icon_size, fg)))
        .child(label.clone());
    pressable(id, label, height / 2., pressed_radius, t)
        .with_visual(visual, height)
        .cursor_pointer()
}

/// 下からせり上がりながら現れる。`id`が変わるたびに再生される
pub fn enter(id: impl Into<ElementId>, el: Div) -> impl IntoElement {
    let (duration, easing) = sampled_easing(theme::spatial_default(), 0.001);
    el.relative()
        .with_animation(id, Animation::new(duration).with_easing(easing), |el, v| {
            el.opacity(v.clamp(0., 1.)).top(px((1. - v) * 24.))
        })
}

/// 時刻の桁がずれないように等幅数字にする
pub fn tabular_nums() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

pub fn headline(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(24.))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}

pub fn artwork(url: &str, size: f32, radius: f32, t: &Theme) -> Div {
    let frame = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(radius))
        .bg(t.surface_container_highest);
    if url.is_empty() {
        frame.child(icon("music_note", size * 0.4, t.on_surface_variant))
    } else {
        // HiDPIでもぼけないように表示の2倍を取得する
        frame.child(
            img(resize_thumb(url, size as u32 * 2))
                .size(px(size))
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

/// 再生済みが波形になるプログレスバー。`phase`で波を流す
pub fn paint_wavy_progress(
    bounds: Bounds<Pixels>,
    value: f32,
    amplitude: f32,
    phase: f32,
    t: (Hsla, Hsla),
    window: &mut Window,
    _: &mut App,
) {
    let (active, track) = t;
    let x0 = f32::from(bounds.origin.x);
    let y = f32::from(bounds.center().y);
    let width = f32::from(bounds.size.width);
    let handle = x0 + width * value.clamp(0., 1.);
    let gap = 7.;

    let end = handle - gap;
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
                px(y + amplitude * ((x - x0) / 36. * TAU - phase).sin()),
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
    let start = handle + gap;
    if start < x0 + width {
        pill(window, start, y - 2., x0 + width - start, 4., track);
        pill(window, x0 + width - 4., y - 2., 4., 4., active);
    }
    pill(window, handle - 2., y - 10., 4., 20., active);
}

pub fn paint_slider(
    bounds: Bounds<Pixels>,
    value: f32,
    colors: (Hsla, Hsla),
    window: &mut Window,
    _: &mut App,
) {
    let x0 = f32::from(bounds.origin.x);
    let y = f32::from(bounds.center().y);
    let width = f32::from(bounds.size.width);
    let handle = x0 + width * value.clamp(0., 1.);
    if handle - 5. > x0 {
        pill(window, x0, y - 5., handle - 5. - x0, 10., colors.0);
    }
    if handle + 5. < x0 + width {
        pill(
            window,
            handle + 5.,
            y - 5.,
            x0 + width - handle - 5.,
            10.,
            colors.1,
        );
    }
    pill(window, handle - 2., y - 12., 4., 24., colors.0);
}
