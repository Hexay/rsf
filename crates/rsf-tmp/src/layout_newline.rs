//! `TMP_Text.InsertNewLine`: closes the current line at a word wrap and opens the next.

use crate::state::TextState;
use crate::types::*;

impl TextState {
    /// port: TMP_Text.InsertNewLine
    #[allow(clippy::too_many_arguments)]
    pub fn insert_new_line(&mut self, i: i32, base_scale: f32, current_element_scale: f32, current_em_scale: f32, bold_spacing_adjustment: f32, character_spacing_adjustment: f32, width: f32, line_gap: f32, is_max_visible_descender_set: &mut bool, max_visible_descender: &mut f32) {
        let growth = self.flow.max_line_ascender - self.flow.start_of_line_ascender;
        if self.flow.line_offset > 0.0 && f32::abs(growth) > 0.01 && !self.flow.is_driven_line_spacing && !self.is_new_page {
            self.adjust_line_offset(self.flow.first_character_of_line, self.character_count, growth);
            self.flow.element_descender -= growth;
            self.flow.line_offset += growth;
        }
        let ascender = self.flow.max_line_ascender - self.flow.line_offset;
        let descender = self.flow.max_line_descender - self.flow.line_offset;
        self.flow.element_descender = if self.flow.element_descender < descender { self.flow.element_descender } else { descender };
        if !*is_max_visible_descender_set {
            *max_visible_descender = self.flow.element_descender;
        }
        if self.use_max_visible_descender && (self.character_count >= self.max_visible_characters || self.flow.line_number >= self.max_visible_lines) {
            *is_max_visible_descender_set = true;
        }
        let count = self.character_count;
        let f = &mut self.flow;
        f.first_visible_character_of_line = if f.first_character_of_line > f.first_visible_character_of_line { f.first_character_of_line } else { f.first_visible_character_of_line };
        self.last_character_of_line = if count - 1 > 0 { count - 1 } else { 0 };
        f.last_visible_character_of_line = if f.last_visible_character_of_line < f.first_visible_character_of_line { f.first_visible_character_of_line } else { f.last_visible_character_of_line };
        let first_visible = self.text_info.character_info[f.first_visible_character_of_line as usize];
        let last_visible = self.text_info.character_info[f.last_visible_character_of_line as usize];
        let spacing = (last_visible.adjusted_horizontal_advance * current_element_scale + (self.fonts.assets[f.current_font_asset].source.normal_spacing_offset + character_spacing_adjustment + bold_spacing_adjustment) * current_em_scale + f.c_spacing) * (1.0 - self.char_width_adj_delta) * self.character_horizontal_scale;
        let max_advance = last_visible.x_advance + (if self.is_right_to_left { spacing } else { -spacing });
        let line = &mut self.text_info.line_info[f.line_number as usize];
        line.first_character_index = f.first_character_of_line;
        line.first_visible_character_index = f.first_visible_character_of_line;
        line.last_character_index = self.last_character_of_line;
        line.last_visible_character_index = f.last_visible_character_of_line;
        line.character_count = line.last_character_index - line.first_character_index + 1;
        line.visible_character_count = f.line_visible_character_count;
        line.visible_space_count = line.last_visible_character_index + 1 - line.first_character_index - f.line_visible_character_count;
        line.line_extents.min = v2(first_visible.bottom_left.x, descender);
        line.line_extents.max = v2(last_visible.top_right.x, ascender);
        line.length = line.line_extents.max.x;
        line.width = width;
        line.max_advance = max_advance;
        line.baseline = 0.0 - f.line_offset;
        line.ascender = ascender;
        line.descender = descender;
        line.line_height = ascender - descender + line_gap * base_scale;
        self.text_info.character_info[f.last_visible_character_of_line as usize].x_advance = max_advance;
        f.first_character_of_line = count;
        f.line_visible_character_count = 0;
        f.line_visible_space_count = 0;
        self.saved_line_state = self.save_word_wrapping_state(&self.saved_line_state, i, count - 1);
        self.flow.line_number += 1;
        if self.flow.line_number >= self.text_info.line_info.len() as i32 {
            self.resize_line_extents(self.flow.line_number);
        }
        if self.line_height == -32767.0 {
            let adjusted_ascender = self.chr(count).adjusted_ascender;
            let offset = 0.0 - self.flow.max_line_descender + adjusted_ascender + (line_gap + self.line_spacing_delta) * base_scale + self.line_spacing * current_em_scale;
            self.flow.line_offset += offset;
            self.flow.start_of_line_ascender = adjusted_ascender;
        } else {
            self.flow.line_offset += self.line_height + self.line_spacing * current_em_scale;
        }
        self.flow.max_line_ascender = LARGE_NEGATIVE_FLOAT;
        self.flow.max_line_descender = LARGE_POSITIVE_FLOAT;
        self.flow.x_advance = 0.0 + self.tag_indent;
    }
}
