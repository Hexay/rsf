//! Finishing loop: strikethrough and highlight segments.

use crate::chars;
use crate::layout_finish::Finish;
use crate::preferred_util::approximately;
use crate::state::TextState;
use crate::types::*;

impl TextState {
    fn end_strikethrough_at(&mut self, f: &mut Finish, at: i32, offset: f32) {
        f.strikethrough_begun = false;
        let c = self.chr(at);
        let scale = f.strikethrough_scale;
        f.strikethrough_end = v3(c.top_right.x, c.base_line + offset * scale, 0.0);
        self.draw_underline_mesh(f.strikethrough_start, f.strikethrough_end, &mut f.vertex_index, scale, scale, scale, f.xscale, f.strikethrough_color);
    }

    pub(crate) fn finish_strikethrough(&mut self, f: &mut Finish) {
        let j = f.j;
        let ch = f.character;
        let c = *self.chr(j);
        let offset = self.fonts.assets[f.font].face.strikethrough_offset;
        if (c.style & style::STRIKETHROUGH) != style::STRIKETHROUGH {
            if f.strikethrough_begun {
                self.end_strikethrough_at(f, j - 1, offset);
            }
            return;
        }
        let mut shows = true;
        self.text_info.character_info[j as usize].strikethrough_vertex_index = f.vertex_index;
        if j > self.max_visible_characters || f.line_number > self.max_visible_lines || (self.overflow_mode == overflow::PAGE && c.page_number + 1 != self.page_to_display) {
            shows = false;
        }
        let last_visible = f.line.last_visible_character_index;
        if !f.strikethrough_begun && shows && j <= last_visible && ch != 10 && ch != 11 && ch != 13 && (j != last_visible || !chars::is_separator(ch)) {
            f.strikethrough_begun = true;
            f.strikethrough_point_size = c.point_size;
            f.strikethrough_scale = c.scale;
            f.strikethrough_start = v3(c.bottom_left.x, c.base_line + offset * f.strikethrough_scale, 0.0);
            f.strikethrough_color = c.strikethrough_color;
            f.strikethrough_baseline = c.base_line;
        }
        if f.strikethrough_begun && self.character_count == 1 {
            self.end_strikethrough_at(f, j, offset);
        } else if f.strikethrough_begun && j == f.line.last_character_index {
            let at = if f.is_white_space || ch == 0x200b { last_visible } else { j };
            self.end_strikethrough_at(f, at, offset);
        } else if f.strikethrough_begun && j < self.character_count && (self.chr(j + 1).point_size != f.strikethrough_point_size || !approximately(self.chr(j + 1).base_line + f.offset.y, f.strikethrough_baseline)) {
            let at = if j <= last_visible { j } else { last_visible };
            self.end_strikethrough_at(f, at, offset);
        } else if f.strikethrough_begun && j < self.character_count && f.font != self.chr(j + 1).font {
            self.end_strikethrough_at(f, j, offset);
        } else if f.strikethrough_begun && !shows {
            self.end_strikethrough_at(f, j - 1, offset);
        }
    }

    fn draw_highlight(&mut self, f: &mut Finish) {
        self.draw_text_highlight(f.highlight_start, f.highlight_end, &mut f.vertex_index, f.highlight_state.color);
    }

    pub(crate) fn finish_highlight(&mut self, f: &mut Finish) {
        let j = f.j;
        let ch = f.character;
        let c = *self.chr(j);
        if (c.style & style::HIGHLIGHT) != style::HIGHLIGHT {
            if f.highlight_begun {
                f.highlight_begun = false;
                self.draw_highlight(f);
            }
            return;
        }
        let mut shows = true;
        if j > self.max_visible_characters || f.line_number > self.max_visible_lines || (self.overflow_mode == overflow::PAGE && c.page_number + 1 != self.page_to_display) {
            shows = false;
        }
        let last_visible = f.line.last_visible_character_index;
        if !f.highlight_begun && shows && j <= last_visible && ch != 10 && ch != 11 && ch != 13 && (j != last_visible || !chars::is_separator(ch)) {
            f.highlight_begun = true;
            f.highlight_start = v3(LARGE_POSITIVE_V2.x, LARGE_POSITIVE_V2.y, 0.0);
            f.highlight_end = v3(LARGE_NEGATIVE_V2.x, LARGE_NEGATIVE_V2.y, 0.0);
            f.highlight_state = c.highlight_state;
        }
        if f.highlight_begun {
            let state = c.highlight_state;
            let previous = f.highlight_state;
            if previous != state {
                if f.is_white_space {
                    f.highlight_end.x = (f.highlight_end.x - previous.padding.right + c.origin) / 2.0;
                } else {
                    f.highlight_end.x = (f.highlight_end.x - previous.padding.right + c.bottom_left.x) / 2.0;
                }
                f.highlight_start.y = min(f.highlight_start.y, c.descender);
                f.highlight_end.y = max(f.highlight_end.y, c.ascender);
                self.draw_highlight(f);
                f.highlight_begun = true;
                f.highlight_start = v3(f.highlight_end.x, c.descender - state.padding.bottom, 0.0);
                f.highlight_end = if !f.is_white_space { v3(c.top_right.x + state.padding.right, c.ascender + state.padding.top, 0.0) } else { v3(c.x_advance + state.padding.right, c.ascender + state.padding.top, 0.0) };
                f.highlight_state = state;
            } else {
                if f.is_white_space {
                    f.highlight_start.x = min(f.highlight_start.x, c.origin - previous.padding.left);
                    f.highlight_end.x = max(f.highlight_end.x, c.x_advance + previous.padding.right);
                } else {
                    f.highlight_start.x = min(f.highlight_start.x, c.bottom_left.x - previous.padding.left);
                    f.highlight_end.x = max(f.highlight_end.x, c.top_right.x + previous.padding.right);
                }
                f.highlight_start.y = min(f.highlight_start.y, c.descender - previous.padding.bottom);
                f.highlight_end.y = max(f.highlight_end.y, c.ascender + previous.padding.top);
            }
        }
        if f.highlight_begun && (self.character_count == 1 || j == f.line.last_character_index || j >= last_visible || !shows) {
            f.highlight_begun = false;
            self.draw_highlight(f);
        }
    }
}
