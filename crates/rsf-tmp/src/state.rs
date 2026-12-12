//! The text component's state: `TMP_Text` / `TextMeshProUGUI` fields the text path reads or writes,
//! under their original names in snake case (`m_xAdvance` -> `x_advance`, `tag_Indent` -> `tag_indent`).
//!
//! `Flow` is exactly the set `SaveWordWrappingState` copies, so a save is one clone; `TextState`
//! derefs to it. The C# statics (saved states, tag scratch arrays, material references) live here
//! too: one layout runs at a time.

use std::ops::{Deref, DerefMut};

use crate::font::Fonts;
use crate::info::{CharacterInfo, LineInfo, TextInfo};
use crate::settings::Settings;
use crate::stack::{FontStyleStack, Stack};
use crate::types::*;

/// `MaterialReference`: the font (and through it the material) of one mesh.
#[derive(Clone, Copy, Debug, Default)]
pub struct MaterialReference {
    pub index: i32,
    pub font: usize,
    /// False = the original's null `fontAsset` (a default reference, as a popped stack slot holds).
    pub has_font: bool,
    pub is_fallback_material: bool,
    pub padding: f32,
    pub reference_count: i32,
}

/// `TMP_Text.TextProcessingElement`
#[derive(Clone, Copy, Debug, Default)]
pub struct TextElement {
    /// 0 undefined, 1 character, 2 markup.
    pub element_type: i32,
    pub unicode: u32,
    pub string_index: i32,
    pub length: i32,
}

/// `TMP_Text.SpecialCharacter` (ellipsis, underline).
#[derive(Clone, Copy, Debug, Default)]
pub struct SpecialCharacter {
    pub character: Option<crate::font::Character>,
    pub font: usize,
    pub material_index: i32,
}

/// `RichTextTagAttribute`
#[derive(Clone, Copy, Debug, Default)]
pub struct TagAttribute {
    pub name_hash_code: i32,
    pub value_hash_code: i32,
    pub value_type: i32,
    pub value_start_index: i32,
    pub value_length: i32,
    pub unit_type: i32,
}

#[derive(Clone, Debug)]
pub struct Flow {
    pub current_font_asset: usize,
    pub current_material_index: i32,
    pub line_visible_character_count: i32,
    pub line_visible_space_count: i32,
    pub first_character_of_line: i32,
    pub first_visible_character_of_line: i32,
    pub last_visible_character_of_line: i32,
    pub font_style_internal: i32,
    pub italic_angle: i32,
    pub font_scale_multiplier: f32,
    pub current_font_size: f32,
    pub x_advance: f32,
    pub max_cap_height: f32,
    pub max_text_ascender: f32,
    pub element_descender: f32,
    pub start_of_line_ascender: f32,
    pub max_line_ascender: f32,
    pub max_line_descender: f32,
    pub page_ascender: f32,
    pub preferred_width: f32,
    pub preferred_height: f32,
    pub rendered_width: f32,
    pub rendered_height: f32,
    pub mesh_extents: Extents,
    pub line_number: i32,
    pub line_offset: f32,
    pub baseline_offset: f32,
    pub is_driven_line_spacing: bool,
    pub last_base_glyph_index: i32,
    pub c_spacing: f32,
    pub mono_spacing: f32,
    pub line_justification: i32,
    pub margin_left: f32,
    pub margin_right: f32,
    pub html_color: Color32,
    pub underline_color: Color32,
    pub strikethrough_color: Color32,
    pub highlight_state: HighlightState,
    pub is_non_breaking_space: bool,
    pub tag_no_parsing: bool,
    /// Quaternion x, y, z, w.
    pub fx_rotation: [f32; 4],
    pub fx_scale: V3,
    pub font_style_stack: FontStyleStack,
    pub italic_angle_stack: Stack<i32>,
    pub color_stack: Stack<Color32>,
    pub underline_color_stack: Stack<Color32>,
    pub strikethrough_color_stack: Stack<Color32>,
    pub highlight_state_stack: Stack<HighlightState>,
    pub size_stack: Stack<f32>,
    pub indent_stack: Stack<f32>,
    pub font_weight_stack: Stack<i32>,
    pub baseline_offset_stack: Stack<f32>,
    pub action_stack: Stack<i32>,
    pub material_reference_stack: Stack<MaterialReference>,
    pub line_justification_stack: Stack<i32>,
}

/// `WordWrapState`; `flow.x` holds what the original keeps in its own field for `m_x`.
#[derive(Clone, Debug)]
pub struct WordWrapState {
    pub previous_word_break: i32,
    pub total_character_count: i32,
    pub visible_link_count: i32,
    pub line_info: LineInfo,
    pub flow: Flow,
}

#[derive(Clone, Debug)]
pub struct TextState {
    pub flow: Flow,
    pub fonts: Fonts,
    pub settings: Settings,
    // Serialized properties (a scenario's `pre.f`).
    pub text: Vec<u16>,
    pub font_asset: usize,
    pub is_right_to_left: bool,
    pub font_color32: Color32,
    pub font_color: [f32; 4],
    pub override_html_colors: bool,
    pub font_size: f32,
    pub font_size_base: f32,
    pub font_weight: i32,
    pub enable_auto_sizing: bool,
    pub font_size_min: f32,
    pub font_size_max: f32,
    pub font_style: i32,
    pub horizontal_alignment: i32,
    pub vertical_alignment: i32,
    pub character_spacing: f32,
    pub character_horizontal_scale: f32,
    pub word_spacing: f32,
    pub line_spacing: f32,
    pub line_spacing_max: f32,
    pub paragraph_spacing: f32,
    pub char_width_max_adj: f32,
    pub text_wrapping_mode: i32,
    pub word_wrapping_ratios: f32,
    pub overflow_mode: i32,
    pub enable_kerning: bool,
    /// `m_ActiveFontFeatures` as `OTL_FeatureTag` values (`types::feature`).
    pub active_font_features: Vec<u32>,
    pub enable_extra_padding: bool,
    pub is_rich_text: bool,
    pub parse_ctrl_characters: bool,
    pub horizontal_mapping: i32,
    pub vertical_mapping: i32,
    pub uv_line_offset: f32,
    pub geometry_sorting_order: i32,
    pub first_visible_character: i32,
    pub max_visible_characters: i32,
    pub max_visible_words: i32,
    pub max_visible_lines: i32,
    pub use_max_visible_descender: bool,
    pub page_to_display: i32,
    /// Left, top, right, bottom (Vector4 x, y, z, w).
    pub margin: V4,
    pub rect_size: V2,
    pub rect_pivot: V2,
    // Runtime state.
    pub is_sdf_shader: bool,
    pub font_weight_internal: i32,
    pub max_font_size: f32,
    pub min_font_size: f32,
    pub auto_size_iteration_count: i32,
    pub auto_size_max_iteration_count: i32,
    pub is_auto_size_point_size_set: bool,
    pub is_using_bold: bool,
    pub duo_space: bool,
    pub line_spacing_delta: f32,
    pub line_height: f32,
    pub char_width_adj_delta: f32,
    pub is_character_wrapping_enabled: bool,
    pub is_ignoring_alignment: bool,
    pub first_overflow_character_index: i32,
    pub is_text_truncated: bool,
    pub is_masking_enabled: bool,
    pub is_new_page: bool,
    pub margin_width: f32,
    pub margin_height: f32,
    pub width: f32,
    pub text_info: TextInfo,
    pub is_calculating_preferred_values: bool,
    pub tag_line_indent: f32,
    pub tag_indent: f32,
    pub is_text_layout_phase: bool,
    pub text_backing_array: Vec<u32>,
    pub text_processing_array: Vec<TextElement>,
    pub internal_text_processing_array_size: i32,
    pub internal_character_info: Vec<CharacterInfo>,
    pub total_character_count: i32,
    pub character_count: i32,
    pub last_character_of_line: i32,
    pub page_number: i32,
    pub element_ascender: f32,
    pub start_of_line_descender: f32,
    pub tab_spacing: f32,
    pub spacing: f32,
    pub padding: f32,
    pub text_element_type: i32,
    pub cached_text_element: Option<crate::font::Character>,
    pub ellipsis: SpecialCharacter,
    pub underline: SpecialCharacter,
    pub rect_transform_corners: [V3; 4],
    // C# statics.
    pub material_references: Vec<MaterialReference>,
    /// `m_materialReferenceIndexLookup`: the material key of each reference index.
    pub material_reference_index_lookup: Vec<i32>,
    /// `TMP_MaterialManager.m_fallbackMaterials` plus the material copies `SetArraySizes` makes.
    pub fallback_materials: Vec<crate::material::FallbackMaterial>,
    /// `m_textAlignment` (`TextAlignmentOptions`; 65535 = converted).
    pub text_alignment: i32,
    pub html_tag: Vec<u16>,
    pub xml_attribute: [TagAttribute; 8],
    pub attribute_parameter_values: [f32; 16],
    pub saved_word_wrap_state: WordWrapState,
    pub saved_line_state: WordWrapState,
    pub saved_ellipsis_state: WordWrapState,
    pub saved_last_valid_state: WordWrapState,
    pub saved_soft_line_break_state: WordWrapState,
    pub ellipsis_insertion_candidate_stack: Stack<WordWrapState>,
}

impl Deref for TextState {
    type Target = Flow;
    fn deref(&self) -> &Flow {
        &self.flow
    }
}

impl DerefMut for TextState {
    fn deref_mut(&mut self) -> &mut Flow {
        &mut self.flow
    }
}
