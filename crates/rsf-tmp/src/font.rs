//! Font data: the serialized `TMP_FontAsset` tables (`FontSource`, one field per serialized field the
//! layout reads) and the runtime lookups the original builds from them (`FontAsset`, see font_read.rs).

use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, Default)]
pub struct FaceInfo {
    pub point_size: f32,
    pub scale: f32,
    pub line_height: f32,
    pub ascent_line: f32,
    pub cap_line: f32,
    pub mean_line: f32,
    pub baseline: f32,
    pub descent_line: f32,
    pub superscript_offset: f32,
    pub superscript_size: f32,
    pub subscript_offset: f32,
    pub subscript_size: f32,
    pub underline_offset: f32,
    pub underline_thickness: f32,
    pub strikethrough_offset: f32,
    pub strikethrough_thickness: f32,
    pub tab_width: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GlyphMetrics {
    pub width: f32,
    pub height: f32,
    pub horizontal_bearing_x: f32,
    pub horizontal_bearing_y: f32,
    pub horizontal_advance: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GlyphRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Glyph {
    pub index: u32,
    pub metrics: GlyphMetrics,
    pub rect: GlyphRect,
    pub scale: f32,
    pub atlas_index: i32,
}

/// `TMP_Character` with its glyph and owning font resolved (`textAsset`, `glyph`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Character {
    pub unicode: u32,
    pub glyph_index: u32,
    pub scale: f32,
    pub glyph: Glyph,
    /// Font arena index.
    pub font: usize,
}

/// `GlyphValueRecord`
#[derive(Clone, Copy, Debug, Default)]
pub struct ValueRecord {
    pub x_placement: f32,
    pub y_placement: f32,
    pub x_advance: f32,
    pub y_advance: f32,
}

/// `GlyphPairAdjustmentRecord`
#[derive(Clone, Copy, Debug, Default)]
pub struct PairRecord {
    pub first_glyph: u32,
    pub first: ValueRecord,
    pub second_glyph: u32,
    pub second: ValueRecord,
    pub feature_lookup_flags: i32,
}

/// `MarkToBaseAdjustmentRecord` and `MarkToMarkAdjustmentRecord` (same shape: base, anchor, mark, adjustment).
#[derive(Clone, Copy, Debug, Default)]
pub struct MarkRecord {
    pub base_glyph: u32,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub mark_glyph: u32,
    pub adjust_x: f32,
    pub adjust_y: f32,
}

/// The shader property bag of a font material; names as in the shader (`_GradientScale`, ...).
#[derive(Clone, Debug, Default)]
pub struct Material {
    pub name: String,
    pub floats: HashMap<String, f32>,
    pub textures: BTreeSet<String>,
    pub keywords: BTreeSet<String>,
}

impl Material {
    /// `Material.HasProperty`: any property of the bag, whatever its type.
    pub fn has_property(&self, name: &str) -> bool {
        self.floats.contains_key(name) || self.textures.contains(name)
    }

    pub fn float(&self, name: &str) -> f32 {
        self.floats.get(name).copied().unwrap_or(0.0)
    }
}

/// One `m_CharacterTable` entry.
#[derive(Clone, Copy, Debug, Default)]
pub struct CharacterEntry {
    pub unicode: u32,
    pub glyph_index: u32,
    pub scale: f32,
}

/// The serialized font asset. Fonts refer to each other by arena index.
#[derive(Clone, Debug, Default)]
pub struct FontSource {
    pub name: String,
    pub version: String,
    pub face: FaceInfo,
    pub glyphs: Vec<Glyph>,
    pub characters: Vec<CharacterEntry>,
    pub atlas_width: i32,
    pub atlas_height: i32,
    pub atlas_padding: i32,
    /// `m_AtlasRenderMode` (`GlyphRenderMode`; bit 0x10000 = color glyphs).
    pub atlas_render_mode: i32,
    pub atlas_population_mode: i32,
    pub is_multi_atlas_textures_enabled: bool,
    pub pairs: Vec<PairRecord>,
    pub mark_to_base: Vec<MarkRecord>,
    pub mark_to_mark: Vec<MarkRecord>,
    /// `m_FontWeightTable`: (regularTypeface, italicTypeface) by weight / 100.
    pub weights: Vec<(Option<usize>, Option<usize>)>,
    pub fallbacks: Vec<usize>,
    pub normal_style: f32,
    pub normal_spacing_offset: f32,
    pub bold_style: f32,
    pub bold_spacing: f32,
    pub italic_style: u8,
    pub tab_size: u8,
    pub material: Material,
}

/// A font after `ReadFontAssetDefinition`.
#[derive(Clone, Debug, Default)]
pub struct FontAsset {
    pub source: FontSource,
    /// `TMP_Asset.hashCode`
    pub hash_code: i32,
    /// `TMP_Asset.materialHashCode`
    pub material_hash_code: i32,
    pub face: FaceInfo,
    pub glyph_lookup: HashMap<u32, Glyph>,
    pub character_lookup: HashMap<u32, Character>,
    /// Keyed `(second glyph << 16) | first glyph`.
    pub pair_lookup: HashMap<u32, PairRecord>,
    /// Keyed `(mark glyph << 16) | base glyph`.
    pub mark_to_base_lookup: HashMap<u32, MarkRecord>,
    pub mark_to_mark_lookup: HashMap<u32, MarkRecord>,
}

/// The font arena: every font a scenario can reach (primary, fallbacks, weight typefaces).
#[derive(Clone, Debug, Default)]
pub struct Fonts {
    pub assets: Vec<FontAsset>,
}
