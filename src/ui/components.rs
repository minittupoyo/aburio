//! M3 Expressiveのコンポーネント

use std::{f32::consts::TAU, sync::Arc, time::Duration};

use gpui::{
    Animation, AnimationExt, App, Bounds, Div, ElementId, FontFeatures, FontWeight, Hsla, LineCap,
    LineJoin, ObjectFit, PathBuilder, PathStyle, Pixels, SharedString, Stateful, StrokeOptions,
    Svg, Window, canvas, div, fill, img, point, prelude::*, px, sampled_easing, size, svg,
};

use crate::theme::{self, Theme};

pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

#[derive(Clone, Copy, PartialEq)]
pub enum ButtonStyle {
    Standard,
    Tonal,
    Filled,
}

/// 押下中は角丸が縮む(shape morph)
pub fn icon_button(
    id: impl Into<ElementId>,
    name: &str,
    size: f32,
    style: ButtonStyle,
    t: &Theme,
) -> Stateful<Div> {
    let (bg, fg) = match style {
        ButtonStyle::Standard => (gpui::transparent_black(), t.on_surface_variant),
        ButtonStyle::Tonal => (t.secondary_container, t.on_secondary_container),
        ButtonStyle::Filled => (t.primary, t.on_primary),
    };
    let hover = if style == ButtonStyle::Standard {
        t.on_surface.opacity(0.08)
    } else {
        bg.opacity(0.88)
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(size / 2.))
        .bg(bg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.rounded(px(size / 4.)))
        .child(icon(name, size * 0.55, fg))
}

pub fn button(
    id: impl Into<ElementId>,
    icon_name: &str,
    label: impl Into<SharedString>,
    style: ButtonStyle,
    t: &Theme,
) -> Stateful<Div> {
    let (bg, fg) = match style {
        ButtonStyle::Filled => (t.primary, t.on_primary),
        _ => (t.secondary_container, t.on_secondary_container),
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(56.))
        .px_6()
        .rounded(px(28.))
        .bg(bg)
        .text_color(fg)
        .font_weight(FontWeight::BOLD)
        .cursor_pointer()
        .hover(move |s| s.bg(bg.opacity(0.88)))
        .active(|s| s.rounded(px(16.)))
        .child(icon(icon_name, 24., fg))
        .child(label.into())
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
        frame.child(
            img(url.to_string())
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
