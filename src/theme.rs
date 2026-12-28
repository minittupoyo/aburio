use gpui::{FontWeight, Hsla, SpringConfig, Styled, px, rgb};
use material_colors::{
    color::Rgb,
    dynamic_color::{SpecVersion, Variant},
    quantize::{Quantizer, QuantizerCelebi},
    score::Score,
    theme::ThemeBuilder,
};

pub const DEFAULT_SEED: u32 = 0xff4e45;

#[derive(Clone, Copy)]
pub struct Theme {
    pub primary: Hsla,
    pub on_primary: Hsla,
    pub secondary: Hsla,
    pub secondary_container: Hsla,
    pub on_secondary_container: Hsla,
    pub surface: Hsla,
    pub surface_container_low: Hsla,
    pub surface_container: Hsla,
    pub surface_container_high: Hsla,
    pub surface_container_highest: Hsla,
    pub on_surface: Hsla,
    pub on_surface_variant: Hsla,
    pub inverse_surface: Hsla,
    pub inverse_on_surface: Hsla,
    pub error: Hsla,
    pub on_error: Hsla,
}

fn hsla(c: Rgb) -> Hsla {
    rgb(u32::from_be_bytes([0, c.red, c.green, c.blue])).into()
}

impl Theme {
    pub fn from_seed(seed: u32, dark: bool) -> Self {
        let [_, r, g, b] = seed.to_be_bytes();
        let schemes = ThemeBuilder::with_source(Rgb::new(r, g, b))
            .variant(Variant::Expressive)
            .spec_version(SpecVersion::Spec2025)
            .build()
            .schemes;
        let s = if dark { schemes.dark } else { schemes.light };
        Self {
            primary: hsla(s.primary),
            on_primary: hsla(s.on_primary),
            secondary: hsla(s.secondary),
            secondary_container: hsla(s.secondary_container),
            on_secondary_container: hsla(s.on_secondary_container),
            surface: hsla(s.surface),
            surface_container_low: hsla(s.surface_container_low),
            surface_container: hsla(s.surface_container),
            surface_container_high: hsla(s.surface_container_high),
            surface_container_highest: hsla(s.surface_container_highest),
            on_surface: hsla(s.on_surface),
            on_surface_variant: hsla(s.on_surface_variant),
            inverse_surface: hsla(s.inverse_surface),
            inverse_on_surface: hsla(s.inverse_on_surface),
            error: hsla(s.error),
            on_error: hsla(s.on_error),
        }
    }
}

/// ジャケット画像からシードカラーを抽出する
pub fn seed_from_image(bytes: &[u8]) -> Option<u32> {
    let image = image::load_from_memory(bytes)
        .ok()?
        .thumbnail(64, 64)
        .into_rgb8();
    let pixels: Vec<_> = image.pixels().map(|p| Rgb::new(p[0], p[1], p[2])).collect();
    let result = QuantizerCelebi::quantize(&pixels, 64);
    let c = *Score::score(&result.color_to_count, Some(1), None, None).first()?;
    Some(u32::from_be_bytes([0, c.red, c.green, c.blue]))
}

/// M3 Expressiveのモーション
fn spring(stiffness: f32, damping_ratio: f32) -> SpringConfig {
    SpringConfig::new(stiffness, 2.0 * damping_ratio * stiffness.sqrt(), 1.0)
}

pub fn spatial_default() -> SpringConfig {
    spring(380.0, 0.8)
}

pub fn spatial_fast() -> SpringConfig {
    spring(800.0, 0.6)
}

/// 色と不透明度は弾ませない
pub fn effects_default() -> SpringConfig {
    spring(1600.0, 1.0)
}

/// 押下の変形は弾ませない
pub fn press() -> SpringConfig {
    spring(600.0, 1.0)
}

/// M3の型スケール。見出しなどは強調スタイルの太さにする
#[derive(Clone, Copy)]
pub enum Type {
    DisplaySmall,
    HeadlineMedium,
    HeadlineSmall,
    TitleLarge,
    TitleMedium,
    BodyLarge,
    BodyLargeEmphasized,
    BodyMedium,
    BodySmall,
    LabelLarge,
    LabelMedium,
    LabelMediumEmphasized,
}

pub trait TypeScale: Styled {
    fn type_style(self, style: Type) -> Self {
        const REGULAR: FontWeight = FontWeight::NORMAL;
        const MEDIUM: FontWeight = FontWeight::MEDIUM;
        const BOLD: FontWeight = FontWeight::BOLD;
        let (size, line, weight) = match style {
            Type::DisplaySmall => (36., 44., MEDIUM),
            Type::HeadlineMedium => (28., 36., MEDIUM),
            Type::HeadlineSmall => (24., 32., MEDIUM),
            Type::TitleLarge => (22., 28., MEDIUM),
            Type::TitleMedium => (16., 24., BOLD),
            Type::BodyLarge => (16., 24., REGULAR),
            Type::BodyLargeEmphasized => (16., 24., MEDIUM),
            Type::BodyMedium => (14., 20., REGULAR),
            Type::BodySmall => (12., 16., REGULAR),
            Type::LabelLarge => (14., 20., BOLD),
            Type::LabelMedium => (12., 16., MEDIUM),
            Type::LabelMediumEmphasized => (12., 16., BOLD),
        };
        self.text_size(px(size))
            .line_height(px(line))
            .font_weight(weight)
    }
}

impl<T: Styled> TypeScale for T {}
