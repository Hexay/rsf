//! Layout loop: what happens when a showing element does not fit — auto-size steps, the overflow
//! modes, word wrap.

use crate::layout::{Control, Locals};
use crate::state::TextState;
use crate::types::*;

impl TextState {
    fn can_iterate(&self) -> bool {
        self.auto_size_iteration_count < self.auto_size_max_iteration_count
    }

    fn shrink_font_size(&mut self) {
        self.max_font_size = self.font_size;
        let step = max((self.font_size - self.min_font_size) / 2.0, 0.05);
        self.font_size -= step;
        self.font_size = max(((self.font_size * 20.0 + 0.5) as i32) as f32 / 20.0, self.font_size_min);
    }

    fn shrink_character_width(&mut self, l: &Locals) {
        let mut width = l.text_width;
        if self.char_width_adj_delta > 0.0 {
            width /= 1.0 - self.char_width_adj_delta;
        }
        let excess = l.text_width - (l.width_of_text_area - 0.0001) * (if l.is_justified_or_flush { 1.05 } else { 1.0 });
        self.char_width_adj_delta += excess / width;
        self.char_width_adj_delta = min(self.char_width_adj_delta, self.char_width_max_adj / 100.0);
    }

    fn restore_last_valid(&mut self, l: &mut Locals) {
        let state = self.saved_last_valid_state.clone();
        l.i = self.restore_word_wrapping_state(&state);
    }

    fn restore_word_wrap(&mut self, l: &mut Locals) {
        let state = self.saved_word_wrap_state.clone();
        l.i = self.restore_word_wrapping_state(&state);
    }

    fn restore_line(&mut self, l: &mut Locals) {
        let state = self.saved_line_state.clone();
        l.i = self.restore_word_wrapping_state(&state);
    }

    fn overflow_ellipsis(&mut self, l: &mut Locals) {
        if self.ellipsis_insertion_candidate_stack.count() == 0 {
            l.i = -1;
            self.character_count = 0;
            l.substitution_index = 0;
            l.substitution_unicode = 3;
            self.flow.first_character_of_line = 0;
        } else {
            let state = self.ellipsis_insertion_candidate_stack.pop();
            l.i = self.restore_word_wrapping_state(&state);
            l.i -= 1;
            self.character_count -= 1;
            l.substitution_index = self.character_count;
            l.substitution_unicode = 8230;
            l.restore_count += 1;
        }
    }

    fn soft_hyphen_to_hyphen(&mut self, l: &mut Locals) {
        l.substitution_index = self.character_count - 1;
        l.substitution_unicode = 45;
        l.i -= 1;
        self.character_count -= 1;
    }

    fn new_line(&mut self, l: &mut Locals) {
        self.insert_new_line(l.i, l.base_scale, l.element_scale, l.em_scale, l.bold_spacing_adjustment, l.character_spacing_adjustment, l.width_of_text_area, l.line_gap, &mut l.is_max_visible_descender_set, &mut l.max_visible_descender);
    }

    pub(crate) fn layout_height_overflow(&mut self, l: &mut Locals, text_height: f32) -> Control {
        if self.first_overflow_character_index == -1 {
            self.first_overflow_character_index = self.character_count;
        }
        if self.enable_auto_sizing {
            if self.line_spacing_delta > self.line_spacing_max && self.flow.line_offset > 0.0 && self.can_iterate() {
                let per_line = (l.margin_height - text_height) / self.flow.line_number as f32;
                self.line_spacing_delta = max(self.line_spacing_delta + per_line / l.base_scale, self.line_spacing_max);
                return Control::Return;
            }
            if self.font_size > self.font_size_min && self.can_iterate() {
                self.shrink_font_size();
                return Control::Return;
            }
        }
        match self.overflow_mode {
            overflow::TRUNCATE | overflow::LINKED => {
                self.restore_last_valid(l);
                l.substitution_index = l.test_character_count;
                l.substitution_unicode = 3;
                Control::Continue
            }
            overflow::ELLIPSIS => {
                self.overflow_ellipsis(l);
                Control::Continue
            }
            overflow::PAGE => {
                if l.i < 0 || l.test_character_count == 0 {
                    l.i = -1;
                    self.character_count = 0;
                    l.substitution_index = 0;
                    l.substitution_unicode = 3;
                    return Control::Continue;
                }
                if self.flow.max_line_ascender - self.flow.max_line_descender > l.margin_height + 0.0001 {
                    self.restore_line(l);
                    l.substitution_index = l.test_character_count;
                    l.substitution_unicode = 3;
                    return Control::Continue;
                }
                self.restore_line(l);
                self.is_new_page = true;
                self.flow.first_character_of_line = self.character_count;
                self.flow.max_line_ascender = LARGE_NEGATIVE_FLOAT;
                self.flow.max_line_descender = LARGE_POSITIVE_FLOAT;
                self.flow.start_of_line_ascender = 0.0;
                self.flow.x_advance = 0.0 + self.tag_indent;
                self.flow.line_offset = 0.0;
                self.flow.max_text_ascender = 0.0;
                self.flow.page_ascender = 0.0;
                self.flow.line_number += 1;
                self.page_number += 1;
                Control::Continue
            }
            _ => Control::Next,
        }
    }

    // The negated `>` keeps the original's NaN path.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub(crate) fn layout_width_overflow(&mut self, l: &mut Locals) -> Control {
        let wraps = self.text_wrapping_mode != wrap::NO_WRAP && self.text_wrapping_mode != wrap::PRESERVE_WHITESPACE_NO_WRAP;
        if !(wraps && self.character_count != self.flow.first_character_of_line) {
            return self.layout_unwrapped_overflow(l);
        }
        self.restore_word_wrap(l);
        let line_height;
        if self.line_height == -32767.0 {
            let ascender = self.cur().adjusted_ascender;
            let f = &self.flow;
            line_height = (if f.line_offset > 0.0 && !f.is_driven_line_spacing { f.max_line_ascender - f.start_of_line_ascender } else { 0.0 }) - f.max_line_descender + ascender + (l.line_gap + self.line_spacing_delta) * l.base_scale + self.line_spacing * l.em_scale;
        } else {
            line_height = self.line_height + self.line_spacing * l.em_scale;
            self.flow.is_driven_line_spacing = true;
        }
        let new_text_height = self.flow.max_text_ascender + line_height + self.flow.line_offset - self.cur().adjusted_descender;
        if self.chr(self.character_count - 1).character == 0xad && !l.is_soft_hyphen_ignored && (self.overflow_mode == overflow::OVERFLOW || new_text_height < l.margin_height + 0.0001) {
            self.soft_hyphen_to_hyphen(l);
            return Control::Continue;
        }
        l.is_soft_hyphen_ignored = false;
        if self.cur().character == 0xad {
            l.is_soft_hyphen_ignored = true;
            return Control::Continue;
        }
        if self.enable_auto_sizing && l.is_first_word_of_line {
            if self.char_width_adj_delta < self.char_width_max_adj / 100.0 && self.can_iterate() {
                self.shrink_character_width(l);
                return Control::Return;
            }
            if self.font_size > self.font_size_min && self.can_iterate() {
                self.shrink_font_size();
                return Control::Return;
            }
        }
        let soft_break = self.saved_soft_line_break_state.previous_word_break;
        if l.is_first_word_of_line && soft_break != -1 && soft_break != l.last_soft_line_break {
            let state = self.saved_soft_line_break_state.clone();
            l.i = self.restore_word_wrapping_state(&state);
            l.last_soft_line_break = soft_break;
            if self.chr(self.character_count - 1).character == 0xad {
                self.soft_hyphen_to_hyphen(l);
                return Control::Continue;
            }
        }
        if !(new_text_height > l.margin_height + 0.0001) {
            self.new_line(l);
            l.is_start_of_new_line = true;
            l.is_first_word_of_line = true;
            return Control::Continue;
        }
        if self.first_overflow_character_index == -1 {
            self.first_overflow_character_index = self.character_count;
        }
        if self.enable_auto_sizing {
            if self.line_spacing_delta > self.line_spacing_max && self.can_iterate() {
                let per_line = (l.margin_height - new_text_height) / (self.flow.line_number + 1) as f32;
                self.line_spacing_delta = max(self.line_spacing_delta + per_line / l.base_scale, self.line_spacing_max);
                return Control::Return;
            }
            if self.char_width_adj_delta < self.char_width_max_adj / 100.0 && self.can_iterate() {
                self.shrink_character_width(l);
                return Control::Return;
            }
            if self.font_size > self.font_size_min && self.can_iterate() {
                self.shrink_font_size();
                return Control::Return;
            }
        }
        match self.overflow_mode {
            overflow::OVERFLOW | overflow::MASKING | overflow::SCROLL_RECT => {
                self.new_line(l);
                l.is_start_of_new_line = true;
                l.is_first_word_of_line = true;
                Control::Continue
            }
            overflow::TRUNCATE => {
                self.restore_last_valid(l);
                l.substitution_index = l.test_character_count;
                l.substitution_unicode = 3;
                Control::Continue
            }
            overflow::ELLIPSIS => {
                self.overflow_ellipsis(l);
                Control::Continue
            }
            overflow::LINKED => {
                l.substitution_index = self.character_count;
                l.substitution_unicode = 3;
                Control::Continue
            }
            overflow::PAGE => {
                self.is_new_page = true;
                self.new_line(l);
                self.flow.start_of_line_ascender = 0.0;
                self.flow.line_offset = 0.0;
                self.flow.max_text_ascender = 0.0;
                self.flow.page_ascender = 0.0;
                self.page_number += 1;
                l.is_start_of_new_line = true;
                l.is_first_word_of_line = true;
                Control::Continue
            }
            _ => Control::Next,
        }
    }

    /// The element is too wide and the line cannot wrap (wrapping off, or first character of the line).
    fn layout_unwrapped_overflow(&mut self, l: &mut Locals) -> Control {
        if self.enable_auto_sizing && self.can_iterate() {
            if self.char_width_adj_delta < self.char_width_max_adj / 100.0 {
                self.shrink_character_width(l);
                return Control::Return;
            }
            if self.font_size > self.font_size_min {
                self.shrink_font_size();
                return Control::Return;
            }
        }
        match self.overflow_mode {
            overflow::TRUNCATE => {
                self.restore_word_wrap(l);
                l.substitution_index = l.test_character_count;
                l.substitution_unicode = 3;
                Control::Continue
            }
            overflow::ELLIPSIS => {
                self.overflow_ellipsis(l);
                Control::Continue
            }
            overflow::LINKED => {
                self.restore_word_wrap(l);
                l.substitution_index = self.character_count;
                l.substitution_unicode = 3;
                Control::Continue
            }
            _ => Control::Next,
        }
    }
}
