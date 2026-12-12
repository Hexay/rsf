//! Layout loop, last part: the line record at a line's end, the line feed, mesh extents and the
//! states a later wrap restores.

use crate::chars;
use crate::layout::{Control, Locals};
use crate::preferred_util::{is_cjk, is_hangul};
use crate::state::TextState;
use crate::types::*;

impl TextState {
    pub(crate) fn layout_line_end(&mut self, l: &mut Locals) -> Control {
        let u = l.unicode;
        let injected_hyphen = u == 45 && l.is_injected_character;
        if !(u == 10 || u == 11 || u == 3 || u == 8232 || u == 8233 || injected_hyphen || self.character_count == l.total_character_count - 1) {
            return Control::Next;
        }
        let growth = self.flow.max_line_ascender - self.flow.start_of_line_ascender;
        if self.flow.line_offset > 0.0 && f32::abs(growth) > 0.01 && !self.flow.is_driven_line_spacing && !self.is_new_page {
            self.adjust_line_offset(self.flow.first_character_of_line, self.character_count, growth);
            self.flow.element_descender -= growth;
            self.flow.line_offset += growth;
            if self.saved_ellipsis_state.flow.line_number == self.flow.line_number {
                self.saved_ellipsis_state = self.ellipsis_insertion_candidate_stack.pop();
                self.saved_ellipsis_state.flow.start_of_line_ascender += growth;
                self.saved_ellipsis_state.flow.line_offset += growth;
                self.ellipsis_insertion_candidate_stack.push(self.saved_ellipsis_state.clone());
            }
        }
        self.is_new_page = false;
        let ascender = self.flow.max_line_ascender - self.flow.line_offset;
        let descender = self.flow.max_line_descender - self.flow.line_offset;
        self.flow.element_descender = if self.flow.element_descender < descender { self.flow.element_descender } else { descender };
        if !l.is_max_visible_descender_set {
            l.max_visible_descender = self.flow.element_descender;
        }
        if self.use_max_visible_descender && (self.character_count >= self.max_visible_characters || self.flow.line_number >= self.max_visible_lines) {
            l.is_max_visible_descender_set = true;
        }
        let count = self.character_count;
        let f = &mut self.flow;
        f.first_visible_character_of_line = if f.first_character_of_line > f.first_visible_character_of_line { f.first_character_of_line } else { f.first_visible_character_of_line };
        self.last_character_of_line = count;
        f.last_visible_character_of_line = if f.last_visible_character_of_line < f.first_visible_character_of_line { f.first_visible_character_of_line } else { f.last_visible_character_of_line };
        let first_visible = self.text_info.character_info[f.first_visible_character_of_line as usize];
        let last_visible = self.text_info.character_info[f.last_visible_character_of_line as usize];
        let last = self.text_info.character_info[count as usize];
        let spacing = ((self.fonts.assets[f.current_font_asset].source.normal_spacing_offset + l.character_spacing_adjustment + l.bold_spacing_adjustment) * l.em_scale + f.c_spacing) * (1.0 - self.char_width_adj_delta) * self.character_horizontal_scale;
        let line = &mut self.text_info.line_info[f.line_number as usize];
        line.first_character_index = f.first_character_of_line;
        line.first_visible_character_index = f.first_visible_character_of_line;
        line.last_character_index = count;
        line.last_visible_character_index = f.last_visible_character_of_line;
        line.character_count = line.last_character_index - line.first_character_index + 1;
        line.visible_character_count = f.line_visible_character_count;
        line.visible_space_count = line.last_visible_character_index + 1 - line.first_character_index - f.line_visible_character_count;
        line.line_extents.min = v2(first_visible.bottom_left.x, descender);
        line.line_extents.max = v2(last_visible.top_right.x, ascender);
        line.length = line.line_extents.max.x - l.padding * l.element_scale;
        line.width = l.width_of_text_area;
        if line.character_count == 1 {
            line.alignment = f.line_justification;
        }
        let end = if last_visible.is_visible { last_visible.x_advance } else { last.x_advance };
        line.max_advance = end + (if self.is_right_to_left { spacing } else { -spacing });
        line.baseline = 0.0 - f.line_offset;
        line.ascender = ascender;
        line.descender = descender;
        line.line_height = ascender - descender + l.line_gap * l.base_scale;
        if u == 10 || u == 11 || injected_hyphen || u == 8232 || u == 8233 {
            self.line_feed(l);
            return Control::Continue;
        }
        if u == 3 {
            l.i = self.text_processing_array.len() as i32;
        }
        Control::Next
    }

    fn line_feed(&mut self, l: &mut Locals) {
        let u = l.unicode;
        self.saved_line_state = self.save_word_wrapping_state(&self.saved_line_state, l.i, self.character_count);
        self.flow.line_number += 1;
        l.is_start_of_new_line = true;
        l.ignore_non_breaking_space = false;
        l.is_first_word_of_line = true;
        self.flow.first_character_of_line = self.character_count + 1;
        self.flow.line_visible_character_count = 0;
        self.flow.line_visible_space_count = 0;
        if self.flow.line_number >= self.text_info.line_info.len() as i32 {
            self.resize_line_extents(self.flow.line_number);
        }
        let ascender = self.cur().adjusted_ascender;
        let paragraph = if u == 10 || u == 8233 { self.paragraph_spacing } else { 0.0 };
        if self.line_height == -32767.0 {
            let offset = 0.0 - self.flow.max_line_descender + ascender + (l.line_gap + self.line_spacing_delta) * l.base_scale + (self.line_spacing + paragraph) * l.em_scale;
            self.flow.line_offset += offset;
            self.flow.is_driven_line_spacing = false;
        } else {
            self.flow.line_offset += self.line_height + (self.line_spacing + paragraph) * l.em_scale;
            self.flow.is_driven_line_spacing = true;
        }
        self.flow.max_line_ascender = LARGE_NEGATIVE_FLOAT;
        self.flow.max_line_descender = LARGE_POSITIVE_FLOAT;
        self.flow.start_of_line_ascender = ascender;
        self.flow.x_advance = 0.0 + self.tag_line_indent + self.tag_indent;
        self.saved_word_wrap_state = self.save_word_wrapping_state(&self.saved_word_wrap_state, l.i, self.character_count);
        self.saved_last_valid_state = self.save_word_wrapping_state(&self.saved_last_valid_state, l.i, self.character_count);
        self.character_count += 1;
    }

    pub(crate) fn layout_break_opportunity(&mut self, l: &mut Locals) {
        let u = l.unicode;
        let ws = l.is_white_space;
        let count = self.character_count;
        let c = *self.chr(count);
        if c.is_visible {
            let e = &mut self.flow.mesh_extents;
            e.min.x = min(e.min.x, c.bottom_left.x);
            e.min.y = min(e.min.y, c.bottom_left.y);
            e.max.x = max(e.max.x, c.top_right.x);
            e.max.y = max(e.max.y, c.top_right.y);
        }
        let wraps = self.text_wrapping_mode != wrap::NO_WRAP && self.text_wrapping_mode != wrap::PRESERVE_WHITESPACE_NO_WRAP;
        if wraps || self.overflow_mode == overflow::TRUNCATE || self.overflow_mode == overflow::ELLIPSIS || self.overflow_mode == overflow::LINKED {
            let mut save_word_wrap = false;
            let mut save_soft_break = false;
            let next: u32 = if count + 1 < l.total_character_count { self.chr(count + 1).character as u32 } else { 0 };
            let nbsp = self.flow.is_non_breaking_space;
            let following = &self.settings.following_characters;
            if (ws || u == 8203 || u == 45 || u == 173) && (!nbsp || l.ignore_non_breaking_space) && u != 160 && u != 8199 && u != 8209 && u != 8239 && u != 8288 {
                if u != 45 || count <= 0 || !chars::is_white_space(self.chr(count - 1).character) || self.chr(count - 1).line_number != self.flow.line_number {
                    l.is_first_word_of_line = false;
                    save_word_wrap = true;
                    self.saved_soft_line_break_state.previous_word_break = -1;
                }
            } else if !nbsp && ((is_hangul(u) && !self.settings.use_modern_hangul_line_breaking_rules) || is_cjk(u)) {
                let is_leading = self.settings.leading_characters.contains(&u);
                let is_following = count < l.total_character_count - 1 && following.contains(&next);
                if !is_leading {
                    if !is_following {
                        l.is_first_word_of_line = false;
                        save_word_wrap = true;
                    }
                    if l.is_first_word_of_line {
                        if ws {
                            save_soft_break = true;
                        }
                        save_word_wrap = true;
                    }
                } else if l.is_first_word_of_line {
                    if ws {
                        save_soft_break = true;
                    }
                    save_word_wrap = true;
                }
            } else if !nbsp && is_cjk(next) && !following.contains(&next) {
                save_word_wrap = true;
            } else if l.is_first_word_of_line {
                if (ws && u != 160) || (u == 173 && !l.is_soft_hyphen_ignored) {
                    save_soft_break = true;
                }
                save_word_wrap = true;
            }
            if save_word_wrap {
                self.saved_word_wrap_state = self.save_word_wrapping_state(&self.saved_word_wrap_state, l.i, count);
            }
            if save_soft_break {
                self.saved_soft_line_break_state = self.save_word_wrapping_state(&self.saved_soft_line_break_state, l.i, count);
            }
        }
        self.saved_last_valid_state = self.save_word_wrapping_state(&self.saved_last_valid_state, l.i, count);
        self.character_count += 1;
    }
}
