//! Layout loop: whether the element shows, the overflow tests of a showing one, and the per-line
//! counters either way.

use crate::chars;
use crate::layout::{CHARACTER, Control, Locals};
use crate::state::TextState;
use crate::types::*;

impl TextState {
    /// The text height so far, with the current line's ascender growth when the line is not the first.
    pub(crate) fn text_height(&self) -> f32 {
        let f = &self.flow;
        f.max_text_ascender - (f.max_line_descender - f.line_offset) + (if f.line_offset > 0.0 && !f.is_driven_line_spacing { f.max_line_ascender - f.start_of_line_ascender } else { 0.0 })
    }

    pub(crate) fn layout_visibility(&mut self, l: &mut Locals) -> Control {
        self.cur().is_visible = false;
        let justification = self.flow.line_justification;
        l.is_justified_or_flush = (justification & align::FLUSH) == align::FLUSH || (justification & align::JUSTIFIED) == align::JUSTIFIED;
        let u = l.unicode;
        let ws = l.is_white_space;
        let preserves = self.text_wrapping_mode == wrap::PRESERVE_WHITESPACE || self.text_wrapping_mode == wrap::PRESERVE_WHITESPACE_NO_WRAP;
        if u == 9 || (preserves && (ws || u == 8203)) || (!ws && u != 8203 && u != 173 && u != 3) || (u == 173 && !l.is_soft_hyphen_ignored) {
            self.cur().is_visible = true;
            l.margin_left = self.flow.margin_left;
            l.margin_right = self.flow.margin_right;
            if l.is_injected_character {
                l.margin_left = self.cur_line().margin_left;
                l.margin_right = self.cur_line().margin_right;
            }
            l.width_of_text_area = if self.width != -1.0 { min(l.margin_width + 0.0001 - l.margin_left - l.margin_right, self.width) } else { l.margin_width + 0.0001 - l.margin_left - l.margin_right };
            l.text_width = f32::abs(self.flow.x_advance) + (if !self.is_right_to_left { l.metrics.horizontal_advance } else { 0.0 }) * (1.0 - self.char_width_adj_delta) * self.character_horizontal_scale * (if u == 173 { l.unmodified_scale } else { l.element_scale });
            let text_height = self.text_height();
            l.test_character_count = self.character_count;
            if text_height > l.margin_height + 0.0001 {
                match self.layout_height_overflow(l, text_height) {
                    Control::Next => {}
                    other => return other,
                }
            }
            if l.is_base_glyph && l.text_width > l.width_of_text_area * (if l.is_justified_or_flush { 1.05 } else { 1.0 }) {
                match self.layout_width_overflow(l) {
                    Control::Next => {}
                    other => return other,
                }
            }
            let (margin_left, margin_right) = (l.margin_left, l.margin_right);
            if ws {
                self.cur().is_visible = false;
                self.flow.last_visible_character_of_line = self.character_count;
                let line = self.cur_line();
                line.space_count += 1;
                let space_count = line.space_count;
                line.margin_left = margin_left;
                line.margin_right = margin_right;
                self.flow.line_visible_space_count = space_count;
                self.text_info.space_count += 1;
                if u == 160 {
                    self.cur_line().control_character_count += 1;
                }
            } else if u == 173 {
                self.cur().is_visible = false;
            } else {
                let vertex_color = if !self.override_html_colors { self.flow.html_color } else { self.font_color32 };
                if self.text_element_type == CHARACTER {
                    self.save_glyph_vertex_info(l.padding, l.style_padding, vertex_color);
                }
                if l.is_start_of_new_line {
                    l.is_start_of_new_line = false;
                    self.flow.first_visible_character_of_line = self.character_count;
                }
                self.flow.line_visible_character_count += 1;
                self.flow.last_visible_character_of_line = self.character_count;
                let line = self.cur_line();
                line.margin_left = margin_left;
                line.margin_right = margin_right;
            }
        } else {
            if self.overflow_mode == overflow::LINKED && (u == 10 || u == 11) {
                let text_height = self.text_height();
                let count = self.character_count;
                if text_height > l.margin_height + 0.0001 {
                    if self.first_overflow_character_index == -1 {
                        self.first_overflow_character_index = self.character_count;
                    }
                    let state = self.saved_last_valid_state.clone();
                    l.i = self.restore_word_wrapping_state(&state);
                    l.substitution_index = count;
                    l.substitution_unicode = 3;
                    return Control::Continue;
                }
            }
            if (u == 10 || u == 11 || u == 160 || u == 8199 || u == 8232 || u == 8233 || chars::is_separator(u as u16)) && u != 173 && u != 8203 && u != 8288 {
                self.cur_line().space_count += 1;
                self.text_info.space_count += 1;
            }
            if u == 160 {
                self.cur_line().control_character_count += 1;
            }
        }
        Control::Next
    }
}
