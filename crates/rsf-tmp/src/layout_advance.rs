//! Layout loop: ellipsis insertion candidates, the pen advance (tab, mono, kerned), page records.

use crate::layout::{Control, Locals};
use crate::state::TextState;
use crate::types::*;

impl TextState {
    fn push_ellipsis_candidate(&mut self, l: &Locals) {
        let u = l.unicode;
        let face = self.fonts.assets[self.ellipsis.font].face;
        let character = self.ellipsis.character.unwrap_or_default();
        let f = &self.flow;
        let mut scale = f.current_font_size / face.point_size * face.scale * l.ortho * f.font_scale_multiplier * character.scale * character.glyph.scale;
        let mut margin_left = f.margin_left;
        let mut margin_right = f.margin_right;
        if u == 10 && self.character_count != f.first_character_of_line {
            scale = self.chr(self.character_count - 1).point_size / face.point_size * face.scale * l.ortho * f.font_scale_multiplier * character.scale * character.glyph.scale;
            let line = &self.text_info.line_info[f.line_number as usize];
            margin_left = line.margin_left;
            margin_right = line.margin_right;
        }
        let text_height = self.text_height();
        let text_width = f32::abs(f.x_advance) + (if !self.is_right_to_left { character.glyph.metrics.horizontal_advance } else { 0.0 }) * (1.0 - self.char_width_adj_delta) * self.character_horizontal_scale * scale;
        let width = if self.width != -1.0 { min(l.margin_width + 0.0001 - margin_left - margin_right, self.width) } else { l.margin_width + 0.0001 - margin_left - margin_right };
        if text_width < width * (if l.is_justified_or_flush { 1.05 } else { 1.0 }) && text_height < l.margin_height + 0.0001 {
            self.saved_ellipsis_state = self.save_word_wrapping_state(&self.saved_ellipsis_state, l.i, self.character_count);
            self.ellipsis_insertion_candidate_stack.push(self.saved_ellipsis_state.clone());
        }
    }

    pub(crate) fn layout_advance(&mut self, l: &mut Locals) -> Control {
        let u = l.unicode;
        if self.overflow_mode == overflow::ELLIPSIS && (!l.is_injected_character || u == 45) {
            self.push_ellipsis_candidate(l);
        }
        let (line_number, page_number) = (self.flow.line_number, self.page_number);
        let c = self.cur();
        c.line_number = line_number;
        c.page_number = page_number;
        if (u != 10 && u != 11 && u != 13 && !l.is_injected_character) || self.cur_line().character_count == 1 {
            self.cur_line().alignment = self.flow.line_justification;
        }
        let font = &self.fonts.assets[self.flow.current_font_asset];
        let scale = l.element_scale;
        let squeeze = 1.0 - self.char_width_adj_delta;
        let h_scale = self.character_horizontal_scale;
        let spacing_offset = font.source.normal_spacing_offset;
        let word_space = l.is_white_space || u == 8203;
        if u == 9 {
            let tab = font.face.tab_width * (font.source.tab_size as i32) as f32 * scale;
            let x = self.flow.x_advance;
            if self.is_right_to_left {
                let stop = ((x / tab) as f64).floor() as f32 * tab;
                self.flow.x_advance = if stop < x { stop } else { x - tab };
            } else {
                let stop = ((x / tab) as f64).ceil() as f32 * tab;
                self.flow.x_advance = if stop > x { stop } else { x + tab };
            }
        } else if self.flow.mono_spacing != 0.0 {
            let mono = if !self.duo_space || (u != 46 && u != 58 && u != 44) { self.flow.mono_spacing - l.mono_advance } else { self.flow.mono_spacing / 2.0 - l.mono_advance };
            self.flow.x_advance += (mono + (spacing_offset + l.character_spacing_adjustment) * l.em_scale + self.flow.c_spacing) * squeeze * h_scale;
            if word_space {
                self.flow.x_advance += self.word_spacing * l.em_scale;
            }
        } else if self.is_right_to_left {
            self.flow.x_advance -= (l.adjustment.x_advance * scale + (spacing_offset + l.character_spacing_adjustment + l.bold_spacing_adjustment) * l.em_scale + self.flow.c_spacing) * squeeze * h_scale;
            if word_space {
                self.flow.x_advance -= self.word_spacing * l.em_scale;
            }
        } else {
            self.flow.x_advance += ((l.metrics.horizontal_advance * self.flow.fx_scale.x + l.adjustment.x_advance) * scale + (spacing_offset + l.character_spacing_adjustment + l.bold_spacing_adjustment) * l.em_scale + self.flow.c_spacing) * squeeze * h_scale;
            if word_space {
                self.flow.x_advance += self.word_spacing * l.em_scale;
            }
        }
        self.cur().x_advance = self.flow.x_advance;
        if u == 13 {
            self.flow.x_advance = 0.0 + self.tag_indent;
        }
        if self.overflow_mode == overflow::PAGE && u != 10 && u != 11 && u != 13 && u != 8232 && u != 8233 {
            if self.page_number + 1 > self.text_info.page_info.len() as i32 {
                self.resize_page_info(self.page_number + 1);
            }
            let count = self.character_count;
            let page = &mut self.text_info.page_info[self.page_number as usize];
            page.ascender = self.flow.page_ascender;
            page.descender = if self.flow.element_descender < page.descender { self.flow.element_descender } else { page.descender };
            if self.is_new_page {
                self.is_new_page = false;
                page.first_character_index = count;
            }
            page.last_character_index = count;
        }
        Control::Next
    }
}
