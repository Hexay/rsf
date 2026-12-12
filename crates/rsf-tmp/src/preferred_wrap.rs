//! `CalculatePreferredValues` loop: the width test of one element and the wrap back to the last word break.

use std::ops::ControlFlow;

use crate::preferred_calc::{Exit, Locals, Step};
use crate::state::TextState;
use crate::types::*;

const NEXT: Step = ControlFlow::Break(Exit::NextElement);
const RESIZE: Step = ControlFlow::Break(Exit::Resize);

impl TextState {
    /// port: TMP_Text.CalculatePreferredValues (width test)
    pub(crate) fn preferred_wrap(&mut self, l: &mut Locals) -> Step {
        let c = l.c;
        let ws = l.is_white_space;
        let preserves = l.wrap_mode == wrap::PRESERVE_WHITESPACE || l.wrap_mode == wrap::PRESERVE_WHITESPACE_NO_WRAP;
        if !(c == 9 || (preserves && (ws || c == 8203)) || (!ws && c != 8203 && c != 173 && c != 3) || (c == 173 && !l.ignore_soft_hyphen)) {
            return ControlFlow::Continue(());
        }
        let available = l.margin_x + 0.0001 - self.flow.margin_left - self.flow.margin_right;
        l.width_of_text_area = if self.width != -1.0 { min(available, self.width) } else { available };
        let scale = if c == 173 { l.element_scale_unzeroed } else { l.element_scale };
        l.text_width = self.flow.x_advance.abs() + l.metrics.horizontal_advance * (1.0 - self.char_width_adj_delta) * self.character_horizontal_scale * scale;
        let tolerance = if l.is_justified { 1.05 } else { 1.0 };
        if l.is_base_glyph
            && l.text_width > l.width_of_text_area * tolerance
            && l.wrap_mode != wrap::NO_WRAP
            && l.wrap_mode != wrap::PRESERVE_WHITESPACE_NO_WRAP
            && self.character_count != self.flow.first_character_of_line
        {
            return self.preferred_wrap_line(l, tolerance);
        }
        self.flow.rendered_width = max(self.flow.rendered_width, l.text_width + self.flow.margin_left + self.flow.margin_right);
        self.flow.rendered_height = max(self.flow.rendered_height, self.flow.max_text_ascender - l.max_visible_descender);
        ControlFlow::Continue(())
    }

    /// Every path leaves the iteration.
    fn preferred_wrap_line(&mut self, l: &mut Locals, tolerance: f32) -> Step {
        l.i = self.restore_word_wrapping_state(&l.state);
        let cc = self.character_count as usize;
        if self.internal_character_info[cc - 1].character == 0xad && !l.ignore_soft_hyphen && self.overflow_mode == overflow::OVERFLOW {
            l.substitution_index = self.character_count - 1;
            l.substitution_unicode = 45;
            l.i -= 1;
            self.character_count -= 1;
            return NEXT;
        }
        l.ignore_soft_hyphen = false;
        if self.internal_character_info[cc].character == 0xad {
            l.ignore_soft_hyphen = true;
            return NEXT;
        }
        if l.auto_sizing && l.is_first_word {
            let can_iterate = self.auto_size_iteration_count < self.auto_size_max_iteration_count;
            if self.char_width_adj_delta < self.char_width_max_adj / 100.0 && can_iterate {
                let mut unadjusted_width = l.text_width;
                if self.char_width_adj_delta > 0.0 {
                    unadjusted_width /= 1.0 - self.char_width_adj_delta;
                }
                let excess = l.text_width - (l.width_of_text_area - 0.0001) * tolerance;
                self.char_width_adj_delta += excess / unadjusted_width;
                self.char_width_adj_delta = min(self.char_width_adj_delta, self.char_width_max_adj / 100.0);
                return RESIZE;
            }
            if l.font_size > self.font_size_min && can_iterate {
                self.max_font_size = l.font_size;
                let step = max((l.font_size - self.min_font_size) / 2.0, 0.05);
                l.font_size -= step;
                l.font_size = max((l.font_size * 20.0 + 0.5) as i32 as f32 / 20.0, self.font_size_min);
                return RESIZE;
            }
        }
        let flow = &mut self.flow;
        let ascender_delta = flow.max_line_ascender - flow.start_of_line_ascender;
        if flow.line_offset > 0.0 && ascender_delta.abs() > 0.01 && !flow.is_driven_line_spacing && !self.is_new_page {
            flow.element_descender -= ascender_delta;
            flow.line_offset += ascender_delta;
        }
        let line_descender = flow.max_line_descender - flow.line_offset;
        flow.element_descender = if flow.element_descender < line_descender { flow.element_descender } else { line_descender };
        flow.first_character_of_line = self.character_count;
        flow.line_visible_character_count = 0;
        flow.line_number += 1;
        let adjusted_ascender = self.internal_character_info[cc].adjusted_ascender;
        if self.line_height == -32767.0 {
            flow.line_offset += 0.0 - flow.max_line_descender + adjusted_ascender + (l.line_gap + self.line_spacing_delta) * l.base_scale + self.line_spacing * l.em_scale;
            flow.is_driven_line_spacing = false;
        } else {
            flow.line_offset += self.line_height + self.line_spacing * l.em_scale;
            flow.is_driven_line_spacing = true;
        }
        flow.max_line_ascender = LARGE_NEGATIVE_FLOAT;
        flow.max_line_descender = LARGE_POSITIVE_FLOAT;
        flow.start_of_line_ascender = adjusted_ascender;
        flow.x_advance = 0.0 + self.tag_indent;
        l.is_first_word = true;
        NEXT
    }
}
