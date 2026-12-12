//! `TMP_Settings` values the text path reads.

use std::collections::HashSet;

#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub missing_glyph_character: u32,
    pub enable_emoji_support: bool,
    pub use_modern_hangul_line_breaking_rules: bool,
    pub match_material_preset: bool,
    /// `linebreakingRules.leadingCharacters` / `followingCharacters`.
    pub leading_characters: HashSet<u32>,
    pub following_characters: HashSet<u32>,
    /// Font arena indices.
    pub fallback_font_assets: Vec<usize>,
    pub default_font_asset: Option<usize>,
    // Read by `LoadDefaultSettings` when the component's font size was never set (-99).
    pub default_text_mesh_pro_ui_text_container_size: crate::types::V2,
    pub text_wrapping_mode: i32,
    /// `fontFeatures` as `OTL_FeatureTag` values.
    pub font_features: Vec<u32>,
    pub enable_extra_padding: bool,
    pub enable_parse_escape_characters: bool,
    pub default_font_size: f32,
    pub default_auto_size_min_ratio: f32,
    pub default_auto_size_max_ratio: f32,
}
