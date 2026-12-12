//! `TextMeshProUGUI.GenerateTextMesh`: the driver. The method's phases live in `layout_*.rs`; each
//! takes the method's locals (`Locals` for the layout loop, `Finish` for the finishing loop) and says
//! through `Control` which of the original's `continue` / `return` paths it took.

use crate::font::{GlyphMetrics, ValueRecord};
use crate::state::{MaterialReference, TextState};
use crate::types::*;

/// `TMP_TextElementType.Character`
pub(crate) const CHARACTER: i32 = 0;

pub(crate) enum Control {
    /// Falls through to the next statement of the loop body.
    Next,
    Continue,
    Return,
}

/// The layout loop's locals; the comment is the decompiled name where the meaning is read off its use.
#[derive(Default)]
pub(crate) struct Locals {
    pub i: i32,
    pub total_character_count: i32,
    pub ortho: f32,
    pub base_scale: f32,
    pub element_scale: f32,
    pub em_scale: f32,
    pub unicode: u32,
    pub padding: f32,
    pub line_gap: f32,
    pub is_start_of_new_line: bool,
    pub kern: bool,
    pub mark: bool,
    pub mkmk: bool,
    pub page_to_display: i32,
    pub margins: V4,
    pub margin_width: f32,
    pub margin_height: f32,
    pub width_of_text_area: f32,
    pub max_visible_descender: f32,
    pub is_max_visible_descender_set: bool,
    pub is_first_word_of_line: bool,
    /// flag9: never set in this method.
    pub ignore_non_breaking_space: bool,
    pub last_soft_line_break: i32,
    pub substitution_index: i32,
    pub substitution_unicode: u32,
    pub is_soft_hyphen_ignored: bool,
    pub restore_count: i32,
    pub top_left: V3,
    pub bottom_left: V3,
    pub top_right: V3,
    pub bottom_right: V3,
    // Declared inside the loop body.
    pub is_using_alternate_typeface: bool,
    pub is_injected_character: bool,
    pub small_caps_multiplier: f32,
    pub baseline_offset: f32,
    pub element_ascent_line: f32,
    pub element_descent_line: f32,
    pub unmodified_scale: f32,
    pub metrics: GlyphMetrics,
    pub is_white_space: bool,
    pub adjustment: ValueRecord,
    pub character_spacing_adjustment: f32,
    pub is_base_glyph: bool,
    pub mono_advance: f32,
    pub bold_spacing_adjustment: f32,
    pub style_padding: f32,
    pub element_ascender: f32,
    pub element_descender: f32,
    pub is_first_character_of_line: bool,
    pub is_justified_or_flush: bool,
    pub margin_left: f32,
    pub margin_right: f32,
    pub text_width: f32,
    /// `m_characterCount` when the overflow tests of this character began.
    pub test_character_count: i32,
}

impl TextState {
    /// port: TextMeshProUGUI.GenerateTextMesh
    pub fn generate_text_mesh(&mut self) {
        self.text_info.clear();
        if self.text_processing_array.is_empty() || self.text_processing_array[0].unicode == 0 {
            self.flow.preferred_width = 0.0;
            self.flow.preferred_height = 0.0;
            self.is_auto_size_point_size_set = true;
            return;
        }
        let mut l = self.layout_setup();
        while (l.i as usize) < self.text_processing_array.len() && self.text_processing_array[l.i as usize].unicode != 0 {
            if let Control::Return = self.layout_character(&mut l) {
                return;
            }
            l.i += 1;
        }
        let font_size_delta = self.max_font_size - self.min_font_size;
        if self.enable_auto_sizing && font_size_delta > 0.051 && self.font_size < self.font_size_max && self.auto_size_iteration_count < self.auto_size_max_iteration_count {
            if self.char_width_adj_delta < self.char_width_max_adj / 100.0 {
                self.char_width_adj_delta = 0.0;
            }
            self.min_font_size = self.font_size;
            let step = max((self.max_font_size - self.font_size) / 2.0, 0.05);
            self.font_size += step;
            self.font_size = min(((self.font_size * 20.0 + 0.5) as i32) as f32 / 20.0, self.font_size_max);
            return;
        }
        self.is_auto_size_point_size_set = true;
        if self.character_count == 0 || (self.character_count == 1 && l.unicode == 3) {
            return;
        }
        self.finish_text_mesh(&l);
    }

    fn layout_character(&mut self, l: &mut Locals) -> Control {
        macro_rules! phase {
            ($f:ident) => {
                match self.$f(l) {
                    Control::Next => {}
                    other => return other,
                }
            };
        }
        phase!(layout_element);
        phase!(layout_adjustments);
        phase!(layout_quad);
        phase!(layout_ascender);
        phase!(layout_visibility);
        phase!(layout_advance);
        phase!(layout_line_end);
        self.layout_break_opportunity(l);
        Control::Next
    }

    /// Everything up to the layout loop.
    fn layout_setup(&mut self) -> Locals {
        self.flow.current_font_asset = self.font_asset;
        self.flow.current_material_index = 0;
        let reference = MaterialReference { index: 0, font: self.font_asset, has_font: true, is_fallback_material: false, padding: self.padding, reference_count: 0 };
        self.flow.material_reference_stack.set_default(reference);
        let face = self.fonts.assets[self.font_asset].face;
        let ortho = 1.0f32;
        let base_scale = self.font_size / face.point_size * face.scale * ortho;
        let em_scale = self.font_size * 0.01 * ortho;
        self.flow.font_scale_multiplier = 1.0;
        self.flow.current_font_size = self.font_size;
        self.flow.size_stack.set_default(self.font_size);
        self.flow.font_style_internal = self.font_style;
        self.font_weight_internal = if (self.font_style & style::BOLD) == style::BOLD { weight::BOLD } else { self.font_weight };
        self.flow.font_weight_stack.set_default(self.font_weight_internal);
        self.flow.font_style_stack.clear();
        self.flow.line_justification = self.horizontal_alignment;
        self.flow.line_justification_stack.set_default(self.horizontal_alignment);
        self.flow.baseline_offset = 0.0;
        self.flow.baseline_offset_stack.clear();
        self.font_color32 = crate::layout_util::color_to_color32(self.font_color);
        let color = self.font_color32;
        self.flow.html_color = color;
        self.flow.underline_color = color;
        self.flow.strikethrough_color = color;
        self.flow.color_stack.set_default(color);
        self.flow.underline_color_stack.set_default(color);
        self.flow.strikethrough_color_stack.set_default(color);
        self.flow.highlight_state_stack.set_default(HighlightState { color, padding: Offset::default() });
        let current = &self.fonts.assets[self.font_asset];
        self.flow.italic_angle = current.source.italic_style as i32;
        self.flow.italic_angle_stack.set_default(current.source.italic_style as i32);
        self.flow.action_stack.clear();
        self.flow.fx_scale = v3(1.0, 1.0, 1.0);
        self.flow.fx_rotation = [0.0, 0.0, 0.0, 1.0];
        self.flow.line_offset = 0.0;
        self.line_height = -32767.0;
        let line_gap = current.face.line_height - (current.face.ascent_line - current.face.descent_line);
        self.flow.c_spacing = 0.0;
        self.flow.mono_spacing = 0.0;
        self.flow.x_advance = 0.0;
        self.tag_line_indent = 0.0;
        self.tag_indent = 0.0;
        self.flow.indent_stack.set_default(0.0);
        self.flow.tag_no_parsing = false;
        self.character_count = 0;
        self.flow.first_character_of_line = self.first_visible_character;
        self.last_character_of_line = 0;
        self.flow.first_visible_character_of_line = 0;
        self.flow.last_visible_character_of_line = 0;
        self.flow.max_line_ascender = LARGE_NEGATIVE_FLOAT;
        self.flow.max_line_descender = LARGE_POSITIVE_FLOAT;
        self.flow.line_number = 0;
        self.flow.start_of_line_ascender = 0.0;
        self.start_of_line_descender = 0.0;
        self.flow.line_visible_character_count = 0;
        self.flow.line_visible_space_count = 0;
        self.flow.is_driven_line_spacing = false;
        self.first_overflow_character_index = -1;
        self.flow.last_base_glyph_index = i32::MIN;
        self.page_number = 0;
        let last_page = self.text_info.page_info.len() as i32 - 1;
        let page = self.page_to_display - 1;
        let page_to_display = if page < 0 { 0 } else if page > last_page { last_page } else { page };
        self.clear_page_info();
        let margin_width = if self.margin_width > 0.0 { self.margin_width } else { 0.0 };
        let margin_height = if self.margin_height > 0.0 { self.margin_height } else { 0.0 };
        self.flow.margin_left = 0.0;
        self.flow.margin_right = 0.0;
        self.width = -1.0;
        let width_of_text_area = margin_width + 0.0001 - self.flow.margin_left - self.flow.margin_right;
        self.flow.mesh_extents.min = LARGE_POSITIVE_V2;
        self.flow.mesh_extents.max = LARGE_NEGATIVE_V2;
        self.clear_line_info();
        self.flow.max_cap_height = 0.0;
        self.flow.max_text_ascender = 0.0;
        self.flow.element_descender = 0.0;
        self.flow.page_ascender = 0.0;
        self.is_new_page = false;
        self.flow.is_non_breaking_space = false;
        self.saved_word_wrap_state = self.save_word_wrapping_state(&self.saved_word_wrap_state, -1, -1);
        self.saved_line_state = self.save_word_wrapping_state(&self.saved_line_state, -1, -1);
        self.saved_ellipsis_state = self.save_word_wrapping_state(&self.saved_ellipsis_state, -1, -1);
        self.saved_last_valid_state = self.save_word_wrapping_state(&self.saved_last_valid_state, -1, -1);
        self.saved_soft_line_break_state = self.save_word_wrapping_state(&self.saved_soft_line_break_state, -1, -1);
        self.ellipsis_insertion_candidate_stack.clear();
        Locals {
            total_character_count: self.total_character_count,
            ortho,
            base_scale,
            element_scale: base_scale,
            em_scale,
            line_gap,
            is_start_of_new_line: true,
            kern: self.active_font_features.contains(&feature::KERN),
            mark: self.active_font_features.contains(&feature::MARK),
            mkmk: self.active_font_features.contains(&feature::MKMK),
            page_to_display,
            margins: self.margin,
            margin_width,
            margin_height,
            width_of_text_area,
            is_first_word_of_line: true,
            substitution_index: -1,
            ..Locals::default()
        }
    }
}
