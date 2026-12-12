//! `TMP_Text.CalculatePreferredValues`: setup, the character loop, the final sizes. The loop body is
//! split by phase: preferred_element.rs, preferred_adjust.rs, preferred_wrap.rs, preferred_break.rs.

use std::ops::ControlFlow;

use crate::font::{Character, GlyphMetrics, ValueRecord};
use crate::info::CharacterInfo;
use crate::preferred_util::next_power_of_two;
use crate::state::{MaterialReference, TextState, WordWrapState};
use crate::types::*;

/// `TMP_TextElementType.Character`
pub(crate) const CHARACTER: i32 = 0;

pub(crate) enum Exit {
    /// The loop's `continue`.
    NextElement,
    /// `return Vector2.zero` of an auto-size iteration.
    Resize,
}

pub(crate) type Step = ControlFlow<Exit>;

/// The method's locals that outlive one phase.
#[derive(Default)]
pub(crate) struct Locals {
    pub font_size: f32,
    pub margin_x: f32,
    pub auto_sizing: bool,
    pub wrap_mode: i32,
    pub total_character_count: i32,
    pub ortho: f32,
    pub base_scale: f32,
    pub element_scale: f32,
    pub em_scale: f32,
    pub line_gap: f32,
    pub kern: bool,
    pub mark: bool,
    pub mkmk: bool,
    pub width_of_text_area: f32,
    pub text_width: f32,
    pub max_visible_descender: f32,
    pub is_first_word: bool,
    pub substitution_index: i32,
    pub substitution_unicode: u32,
    pub ignore_soft_hyphen: bool,
    pub state: WordWrapState,
    pub i: i32,
    // One element.
    pub c: u32,
    pub is_injected: bool,
    pub is_alternate_typeface: bool,
    pub small_caps: f32,
    pub ascender: f32,
    pub descender: f32,
    pub element_scale_unzeroed: f32,
    pub cached: Character,
    pub metrics: GlyphMetrics,
    pub is_white_space: bool,
    pub record: ValueRecord,
    pub spacing_adjustment: f32,
    pub is_base_glyph: bool,
    pub mono_advance: f32,
    pub bold_spacing: f32,
    pub is_justified: bool,
}

impl TextState {
    /// port: TMP_Text.CalculatePreferredValues
    pub fn calculate_preferred_values(&mut self, font_size: &mut f32, margin_size: V2, is_text_auto_sizing_enabled: bool, text_wrap_mode: i32) -> V2 {
        match self.text_processing_array.first() {
            Some(first) if first.unicode != 0 => {}
            _ => {
                self.is_auto_size_point_size_set = true;
                return V2::default();
            }
        }
        let mut l = Locals { font_size: *font_size, margin_x: margin_size.x, auto_sizing: is_text_auto_sizing_enabled, wrap_mode: text_wrap_mode, ..Locals::default() };
        self.begin_preferred_pass(&mut l);
        while (l.i as usize) < self.text_processing_array.len() && self.text_processing_array[l.i as usize].unicode != 0 {
            if let ControlFlow::Break(Exit::Resize) = self.preferred_element(&mut l) {
                *font_size = l.font_size;
                return V2::default();
            }
            l.i += 1;
        }
        let result = self.end_preferred_pass(&mut l);
        *font_size = l.font_size;
        result
    }

    fn begin_preferred_pass(&mut self, l: &mut Locals) {
        self.flow.current_font_asset = self.font_asset;
        self.flow.current_material_index = 0;
        let reference = MaterialReference { index: 0, font: self.flow.current_font_asset, has_font: true, padding: self.padding, ..MaterialReference::default() };
        self.flow.material_reference_stack.set_default(reference);
        l.total_character_count = self.total_character_count;
        if l.total_character_count > self.internal_character_info.len() as i32 {
            let n = if l.total_character_count > 1024 { l.total_character_count + 256 } else { next_power_of_two(l.total_character_count) };
            self.internal_character_info = vec![CharacterInfo::default(); n as usize];
        }
        let face = self.fonts.assets[self.font_asset].face;
        l.ortho = 1.0;
        l.base_scale = l.font_size / face.point_size * face.scale * l.ortho;
        l.element_scale = l.base_scale;
        l.em_scale = l.font_size * 0.01 * l.ortho;
        self.flow.font_scale_multiplier = 1.0;
        self.flow.current_font_size = l.font_size;
        self.flow.size_stack.set_default(l.font_size);
        self.flow.font_style_internal = self.font_style;
        self.flow.line_justification = self.horizontal_alignment;
        self.flow.line_justification_stack.set_default(self.horizontal_alignment);
        self.flow.baseline_offset = 0.0;
        self.flow.baseline_offset_stack.clear();
        self.flow.fx_scale = v3(1.0, 1.0, 1.0);
        self.flow.line_offset = 0.0;
        self.line_height = -32767.0;
        let current = self.fonts.assets[self.flow.current_font_asset].face;
        l.line_gap = current.line_height - (current.ascent_line - current.descent_line);
        self.flow.c_spacing = 0.0;
        self.flow.mono_spacing = 0.0;
        self.flow.x_advance = 0.0;
        self.tag_line_indent = 0.0;
        self.tag_indent = 0.0;
        self.flow.indent_stack.set_default(0.0);
        self.flow.tag_no_parsing = false;
        self.character_count = 0;
        self.flow.first_character_of_line = 0;
        self.flow.max_line_ascender = LARGE_NEGATIVE_FLOAT;
        self.flow.max_line_descender = LARGE_POSITIVE_FLOAT;
        self.flow.line_number = 0;
        self.flow.start_of_line_ascender = 0.0;
        self.flow.is_driven_line_spacing = false;
        self.flow.last_base_glyph_index = i32::MIN;
        l.kern = self.active_font_features.contains(&feature::KERN);
        l.mark = self.active_font_features.contains(&feature::MARK);
        l.mkmk = self.active_font_features.contains(&feature::MKMK);
        self.flow.margin_left = 0.0;
        self.flow.margin_right = 0.0;
        self.width = -1.0;
        l.width_of_text_area = l.margin_x + 0.0001 - self.flow.margin_left - self.flow.margin_right;
        self.flow.rendered_width = 0.0;
        self.flow.rendered_height = 0.0;
        l.text_width = 0.0;
        self.is_calculating_preferred_values = true;
        self.flow.max_cap_height = 0.0;
        self.flow.max_text_ascender = 0.0;
        l.max_visible_descender = 0.0;
        self.flow.element_descender = 0.0;
        l.is_first_word = true;
        self.flow.is_non_breaking_space = false;
        l.substitution_index = -1;
        l.substitution_unicode = 0;
        l.ignore_soft_hyphen = false;
        self.auto_size_iteration_count += 1;
    }

    fn end_preferred_pass(&mut self, l: &mut Locals) -> V2 {
        let font_size_range = self.max_font_size - self.min_font_size;
        if l.auto_sizing && font_size_range > 0.051 && l.font_size < self.font_size_max && self.auto_size_iteration_count < self.auto_size_max_iteration_count {
            if self.char_width_adj_delta < self.char_width_max_adj / 100.0 {
                self.char_width_adj_delta = 0.0;
            }
            self.min_font_size = l.font_size;
            let step = max((self.max_font_size - l.font_size) / 2.0, 0.05);
            l.font_size += step;
            l.font_size = min((l.font_size * 20.0 + 0.5) as i32 as f32 / 20.0, self.font_size_max);
            return V2::default();
        }
        self.is_auto_size_point_size_set = true;
        self.is_calculating_preferred_values = false;
        self.flow.rendered_width += if self.margin.x > 0.0 { self.margin.x } else { 0.0 };
        self.flow.rendered_width += if self.margin.z > 0.0 { self.margin.z } else { 0.0 };
        self.flow.rendered_height += if self.margin.y > 0.0 { self.margin.y } else { 0.0 };
        self.flow.rendered_height += if self.margin.w > 0.0 { self.margin.w } else { 0.0 };
        self.flow.rendered_width = (self.flow.rendered_width * 100.0 + 1.0) as i32 as f32 / 100.0;
        self.flow.rendered_height = (self.flow.rendered_height * 100.0 + 1.0) as i32 as f32 / 100.0;
        v2(self.flow.rendered_width, self.flow.rendered_height)
    }

    /// One loop iteration; `Continue` after the element was counted.
    fn preferred_element(&mut self, l: &mut Locals) -> Step {
        self.preferred_resolve(l)?;
        self.preferred_adjust(l);
        self.preferred_extents(l);
        self.preferred_wrap(l)?;
        self.preferred_advance(l);
        self.preferred_line_end(l)?;
        self.preferred_word_break(l);
        self.character_count += 1;
        ControlFlow::Continue(())
    }
}
