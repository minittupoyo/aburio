use gpui::{Hsla, SpringConfig, rgb};
use material_colors::{
    color::Rgb,
    dynamic_color::{SpecVersion, Variant},
    quantize::{Quantizer, QuantizerCelebi},
    score::Score,
    theme::ThemeBuilder,
};

pub const DEFAULT_SEED: u32 = 0xff4e45;

pub struct Theme {
    pub primary: Hsla,
    pub on_primary: Hsla,
    pub secondary: Hsla,
    pub secondary_container: Hsla,
    pub on_secondary_container: Hsla,
    pub tertiary: Hsla,
    pub tertiary_container: Hsla,
    pub on_tertiary_container: Hsla,
    pub surface: Hsla,
    pub surface_container_low: Hsla,
    pub surface_container: Hsla,
    pub surface_container_high: Hsla,
    pub surface_container_highest: Hsla,
    pub on_surface: Hsla,
    pub on_surface_variant: Hsla,
    pub inverse_surface: Hsla,
    pub inverse_on_surface: Hsla,
}

fn hsla(c: Rgb) -> Hsla {
    rgb(u32::from_be_bytes([0, c.red, c.green, c.blue])).into()
}

impl Theme {
    pub fn from_seed(seed: u32) -> Self {
        let [_, r, g, b] = seed.to_be_bytes();
        let s = ThemeBuilder::with_source(Rgb::new(r, g, b))
            .variant(Variant::Expressive)
            .spec_version(SpecVersion::Spec2025)
            .build()
            .schemes
            .dark;
        Self {
            primary: hsla(s.primary),
            on_primary: hsla(s.on_primary),
            secondary: hsla(s.secondary),
            secondary_container: hsla(s.secondary_container),
            on_secondary_container: hsla(s.on_secondary_container),
            tertiary: hsla(s.tertiary),
            tertiary_container: hsla(s.tertiary_container),
            on_tertiary_container: hsla(s.on_tertiary_container),
            surface: hsla(s.surface),
            surface_container_low: hsla(s.surface_container_low),
            surface_container: hsla(s.surface_container),
            surface_container_high: hsla(s.surface_container_high),
            surface_container_highest: hsla(s.surface_container_highest),
            on_surface: hsla(s.on_surface),
            on_surface_variant: hsla(s.on_surface_variant),
            inverse_surface: hsla(s.inverse_surface),
            inverse_on_surface: hsla(s.inverse_on_surface),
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
    spring(500.0, 0.8)
}

/// 押下の変形は弾ませない
pub fn press() -> SpringConfig {
    spring(600.0, 1.0)
}
