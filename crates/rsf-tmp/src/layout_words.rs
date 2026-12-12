//! Finishing loop: word records and underline segments.

use crate::chars;
use crate::layout_finish::Finish;
use crate::state::TextState;
use crate::types::*;

impl TextState {
    fn add_word(&mut self, f: &mut Finish) {
        let length = self.text_info.word_info.len() as i32;
        let at = self.text_info.word_count as usize;
        if self.text_info.word_count + 1 > length {
            self.resize_word_info(length + 1);
        }
        let word = &mut self.text_info.word_info[at];
        word.first_character_index = f.word_first_char;
        word.last_character_index = f.word_last_char;
        word.character_count = f.word_last_char - f.word_first_char + 1;
        f.word_count += 1;
        self.text_info.word_count += 1;
        self.text_info.line_info[f.line_number as usize].word_count += 1;
    }

    pub(crate) fn finish_words(&mut self, f: &mut Finish) {
        let j = f.j;
        let ch = f.character;
        let last = self.character_count - 1;
        if chars::is_letter_or_digit(ch) || ch == 45 || ch == 0xad || ch == 0x2010 || ch == 0x2011 {
            if !f.is_start_of_word {
                f.is_start_of_word = true;
                f.word_first_char = j;
            }
            if f.is_start_of_word && j == last {
                f.word_last_char = j;
                self.add_word(f);
            }
        } else if (f.is_start_of_word || (j == 0 && (!chars::is_punctuation(ch) || f.is_white_space || ch == 0x200b || j == last)))
            && (j <= 0
                || j >= self.text_info.character_info.len() as i32 - 1
                || j >= self.character_count
                || (ch != 39 && ch != 0x2019)
                || !chars::is_letter_or_digit(self.chr(j - 1).character)
                || !chars::is_letter_or_digit(self.chr(j + 1).character))
        {
            f.word_last_char = if j == last && chars::is_letter_or_digit(ch) { j } else { j - 1 };
            f.is_start_of_word = false;
            self.add_word(f);
        }
    }

    fn draw_underline(&mut self, f: &mut Finish) {
        self.draw_underline_mesh(f.underline_start, f.underline_end, &mut f.vertex_index, f.underline_start_scale, f.underline_end_scale, f.underline_max_scale, f.underline_xscale, f.underline_color);
        f.underline_max_scale = 0.0;
        f.underline_xscale = 0.0;
        f.underline_baseline = LARGE_POSITIVE_FLOAT;
    }

    fn end_underline_at(&mut self, f: &mut Finish, at: i32) {
        f.underline_begun = false;
        let c = self.chr(at);
        f.underline_end = v3(c.top_right.x, f.underline_baseline, 0.0);
        f.underline_end_scale = c.scale;
        self.draw_underline(f);
    }

    pub(crate) fn finish_underline(&mut self, f: &mut Finish) {
        let j = f.j;
        let ch = f.character;
        let c = *self.chr(j);
        if (c.style & style::UNDERLINE) != style::UNDERLINE {
            if f.underline_begun {
                self.end_underline_at(f, j - 1);
            }
            return;
        }
        let mut shows = true;
        let page = c.page_number;
        self.text_info.character_info[j as usize].underline_vertex_index = f.vertex_index;
        if j > self.max_visible_characters || f.line_number > self.max_visible_lines || (self.overflow_mode == overflow::PAGE && page + 1 != self.page_to_display) {
            shows = false;
        }
        if !f.is_white_space && ch != 0x200b {
            f.underline_max_scale = max(f.underline_max_scale, c.scale);
            f.underline_xscale = max(f.underline_xscale, f32::abs(f.xscale));
            let underline_offset = self.fonts.assets[self.font_asset].face.underline_offset;
            f.underline_baseline = min(if page == f.underline_page { f.underline_baseline } else { LARGE_POSITIVE_FLOAT }, c.base_line + underline_offset * f.underline_max_scale);
            f.underline_page = page;
        }
        let last_visible = f.line.last_visible_character_index;
        if !f.underline_begun && shows && j <= last_visible && ch != 10 && ch != 11 && ch != 13 && (j != last_visible || !chars::is_separator(ch)) {
            f.underline_begun = true;
            f.underline_start_scale = c.scale;
            if f.underline_max_scale == 0.0 {
                f.underline_max_scale = f.underline_start_scale;
                f.underline_xscale = f.xscale;
            }
            f.underline_start = v3(c.bottom_left.x, f.underline_baseline, 0.0);
            f.underline_color = c.underline_color;
        }
        if f.underline_begun && self.character_count == 1 {
            self.end_underline_at(f, j);
        } else if f.underline_begun && (j == f.line.last_character_index || j >= last_visible) {
            let at = if f.is_white_space || ch == 0x200b { last_visible } else { j };
            self.end_underline_at(f, at);
        } else if f.underline_begun && !shows {
            self.end_underline_at(f, j - 1);
        } else if f.underline_begun && j < self.character_count - 1 && f.underline_color != self.chr(j + 1).underline_color {
            self.end_underline_at(f, j);
        }
    }
}
