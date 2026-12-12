//! `CalculatePreferredValues` loop, last part: the advance, explicit line ends, word-break candidates.

use std::ops::ControlFlow;

use crate::chars;
use crate::preferred_calc::{Exit, Locals, Step};
use crate::preferred_util::{approximately, is_cjk, is_hangul};
use crate::state::TextState;
use crate::types::*;

impl TextState {
    /// port: TMP_Text.CalculatePreferredValues (line offset correction / advance)
    pub(crate) fn preferred_advance(&mut self, l: &mut Locals) {
        let c = l.c;
        let scale = l.element_scale;
        let font = &self.fonts.assets[self.flow.current_font_asset];
        let flow = &mut self.flow;
        if flow.line_offset > 0.0 && !approximately(flow.max_line_ascender, flow.start_of_line_ascender) && !flow.is_driven_line_spacing && !self.is_new_page {
            let delta = flow.max_line_ascender - flow.start_of_line_ascender;
            flow.element_descender -= delta;
            flow.line_offset += delta;
            flow.rendered_height += delta;
            flow.start_of_line_ascender += delta;
            l.state.flow.line_offset = flow.line_offset;
            l.state.flow.start_of_line_ascender = flow.start_of_line_ascender;
        }
        let width_scale = 1.0 - self.char_width_adj_delta;
        if c == 9 {
            let tab = font.face.tab_width * (font.source.tab_size as i32 as f32) * scale;
            let stop = (flow.x_advance / tab).ceil() * tab;
            flow.x_advance = if stop > flow.x_advance { stop } else { flow.x_advance + tab };
        } else if flow.mono_spacing != 0.0 {
            flow.x_advance += (flow.mono_spacing - l.mono_advance + (font.source.normal_spacing_offset + l.spacing_adjustment) * l.em_scale + flow.c_spacing) * width_scale * self.character_horizontal_scale;
            if l.is_white_space || c == 8203 {
                flow.x_advance += self.word_spacing * l.em_scale;
            }
        } else {
            flow.x_advance += ((l.metrics.horizontal_advance * flow.fx_scale.x + l.record.x_advance) * scale + (font.source.normal_spacing_offset + l.spacing_adjustment + l.bold_spacing) * l.em_scale + flow.c_spacing)
                * width_scale
                * self.character_horizontal_scale;
            if l.is_white_space || c == 8203 {
                flow.x_advance += self.word_spacing * l.em_scale;
            }
        }
        if c == 13 {
            flow.x_advance = 0.0 + self.tag_indent;
        }
    }

    /// port: TMP_Text.CalculatePreferredValues (line feed / end of text)
    pub(crate) fn preferred_line_end(&mut self, l: &mut Locals) -> Step {
        let c = l.c;
        if !(c == 10 || c == 11 || c == 3 || c == 8232 || c == 8233 || self.character_count == l.total_character_count - 1) {
            return ControlFlow::Continue(());
        }
        let delta = self.flow.max_line_ascender - self.flow.start_of_line_ascender;
        if self.flow.line_offset > 0.0 && delta.abs() > 0.01 && !self.flow.is_driven_line_spacing && !self.is_new_page {
            self.flow.element_descender -= delta;
            self.flow.line_offset += delta;
        }
        self.is_new_page = false;
        let line_descender = self.flow.max_line_descender - self.flow.line_offset;
        self.flow.element_descender = if self.flow.element_descender < line_descender { self.flow.element_descender } else { line_descender };
        if c == 10 || c == 11 || (c == 45 && l.is_injected) || c == 8232 || c == 8233 {
            l.state = self.save_word_wrapping_state(&l.state, l.i, self.character_count);
            let flow = &mut self.flow;
            flow.line_number += 1;
            flow.first_character_of_line = self.character_count + 1;
            l.is_first_word = true;
            let adjusted_ascender = self.internal_character_info[self.character_count as usize].adjusted_ascender;
            let paragraph_spacing = if c == 10 || c == 8233 { self.paragraph_spacing } else { 0.0 };
            if self.line_height == -32767.0 {
                let advance = 0.0 - flow.max_line_descender + adjusted_ascender + (l.line_gap + self.line_spacing_delta) * l.base_scale + (self.line_spacing + paragraph_spacing) * l.em_scale;
                flow.line_offset += advance;
                flow.is_driven_line_spacing = false;
            } else {
                flow.line_offset += self.line_height + (self.line_spacing + paragraph_spacing) * l.em_scale;
                flow.is_driven_line_spacing = true;
            }
            flow.max_line_ascender = LARGE_NEGATIVE_FLOAT;
            flow.max_line_descender = LARGE_POSITIVE_FLOAT;
            flow.start_of_line_ascender = adjusted_ascender;
            flow.x_advance = 0.0 + self.tag_line_indent + self.tag_indent;
            self.character_count += 1;
            return ControlFlow::Break(Exit::NextElement);
        }
        if c == 3 {
            l.i = self.text_processing_array.len() as i32;
        }
        ControlFlow::Continue(())
    }

    /// port: TMP_Text.CalculatePreferredValues (word-break candidates)
    pub(crate) fn preferred_word_break(&mut self, l: &mut Locals) {
        let wraps = l.wrap_mode != wrap::NO_WRAP && l.wrap_mode != wrap::PRESERVE_WHITESPACE_NO_WRAP;
        if !(wraps || self.overflow_mode == overflow::TRUNCATE || self.overflow_mode == overflow::ELLIPSIS) {
            return;
        }
        let c = l.c;
        let cc = self.character_count;
        let info = &self.text_info.character_info;
        let next = if cc + 1 < l.total_character_count { info[cc as usize + 1].character as u32 } else { 0 };
        let non_breaking = self.flow.is_non_breaking_space;
        let rules = &self.settings;
        let mut is_candidate = false;
        if (l.is_white_space || c == 8203 || c == 45 || c == 173) && !non_breaking && c != 160 && c != 8199 && c != 8209 && c != 8239 && c != 8288 {
            if c != 45 || cc <= 0 || !chars::is_white_space(info[cc as usize - 1].character) || info[cc as usize - 1].line_number != self.flow.line_number {
                l.is_first_word = false;
                is_candidate = true;
            }
        } else if !non_breaking && ((is_hangul(c) && !rules.use_modern_hangul_line_breaking_rules) || is_cjk(c)) {
            let is_leading = rules.leading_characters.contains(&c);
            let is_following = cc < l.total_character_count - 1 && rules.following_characters.contains(&next);
            if !is_leading {
                if !is_following {
                    l.is_first_word = false;
                    is_candidate = true;
                }
                if l.is_first_word {
                    is_candidate = true;
                }
            } else if l.is_first_word {
                is_candidate = true;
            }
        } else if (!non_breaking && is_cjk(next) && !rules.following_characters.contains(&next)) || l.is_first_word {
            is_candidate = true;
        }
        if is_candidate {
            l.state = self.save_word_wrapping_state(&l.state, l.i, self.character_count);
        }
    }
}
