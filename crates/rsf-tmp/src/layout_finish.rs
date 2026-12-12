//! `GenerateTextMesh` after the layout loop: the anchor from the vertical alignment, the finishing
//! loop's driver and per-line horizontal offset, and the closing counts.

use crate::chars;
use crate::info::LineInfo;
use crate::layout::Locals;
use crate::layout_util::{clear_mesh, clear_unused_vertices, sort_geometry_reverse};
use crate::state::TextState;
use crate::types::*;

/// The finishing loop's locals; `num74`-style names are the decompiled ones.
pub(crate) struct Finish {
    pub page_to_display: i32,
    pub vertex_index: i32,
    pub anchor: V3,
    pub justification_offset: V3,
    pub offset: V3,
    pub word_count: i32,
    pub line_count: i32,
    pub last_line: i32,
    pub is_first_separator: bool,
    pub is_start_of_word: bool,
    pub word_first_char: i32,
    pub word_last_char: i32,
    /// num74: the SDF scale written to uv.w, kept from the last showing character.
    pub xscale: f32,
    pub underline_begun: bool,
    pub underline_start: V3,
    pub underline_end: V3,
    pub underline_color: Color32,
    pub underline_xscale: f32,
    pub underline_start_scale: f32,
    pub underline_end_scale: f32,
    pub underline_max_scale: f32,
    pub underline_baseline: f32,
    pub underline_page: i32,
    pub strikethrough_begun: bool,
    pub strikethrough_start: V3,
    pub strikethrough_end: V3,
    pub strikethrough_color: Color32,
    pub strikethrough_point_size: f32,
    pub strikethrough_scale: f32,
    pub strikethrough_baseline: f32,
    pub highlight_begun: bool,
    pub highlight_start: V3,
    pub highlight_end: V3,
    pub highlight_state: HighlightState,
    // Declared inside the loop body.
    pub j: i32,
    pub font: usize,
    pub character: u16,
    pub is_white_space: bool,
    pub line_number: i32,
    /// A copy taken at the top of the iteration: later writes to the line do not show in it.
    pub line: LineInfo,
}

impl TextState {
    fn anchor(&self, l: &Locals) -> V3 {
        let corners = &self.rect_transform_corners;
        let m = l.margins;
        let paged = self.overflow_mode == overflow::PAGE;
        let page = self.text_info.page_info[l.page_to_display as usize];
        let middle = (corners[0] + corners[1]) / 2.0;
        match self.vertical_alignment {
            align::TOP => corners[1] + v3(0.0 + m.x, 0.0 - (if paged { page.ascender } else { self.flow.max_text_ascender }) - m.y, 0.0),
            align::MIDDLE => {
                let (ascender, descender) = if paged { (page.ascender, page.descender) } else { (self.flow.max_text_ascender, l.max_visible_descender) };
                middle + v3(0.0 + m.x, 0.0 - (ascender + m.y + descender - m.w) / 2.0, 0.0)
            }
            align::BOTTOM => corners[0] + v3(0.0 + m.x, 0.0 - (if paged { page.descender } else { l.max_visible_descender }) + m.w, 0.0),
            align::BASELINE => middle + v3(0.0 + m.x, 0.0, 0.0),
            align::V_GEOMETRY => middle + v3(0.0 + m.x, 0.0 - (self.flow.mesh_extents.max.y + m.y + self.flow.mesh_extents.min.y - m.w) / 2.0, 0.0),
            align::CAPLINE => middle + v3(0.0 + m.x, 0.0 - (self.flow.max_cap_height - m.y - m.w) / 2.0, 0.0),
            _ => V3::default(),
        }
    }

    pub(crate) fn finish_text_mesh(&mut self, l: &Locals) {
        let vertex_index = self.material_references[self.underline.material_index as usize].reference_count * 4;
        clear_mesh(&mut self.text_info.mesh_info[0]);
        let mut f = Finish {
            page_to_display: l.page_to_display,
            vertex_index,
            anchor: self.anchor(l),
            justification_offset: V3::default(),
            offset: V3::default(),
            word_count: 0,
            line_count: 0,
            last_line: 0,
            is_first_separator: false,
            is_start_of_word: false,
            word_first_char: 0,
            word_last_char: 0,
            xscale: 0.0,
            underline_begun: false,
            underline_start: V3::default(),
            underline_end: V3::default(),
            underline_color: Color32::WHITE,
            underline_xscale: 0.0,
            underline_start_scale: 0.0,
            underline_end_scale: 0.0,
            underline_max_scale: 0.0,
            underline_baseline: LARGE_POSITIVE_FLOAT,
            underline_page: 0,
            strikethrough_begun: false,
            strikethrough_start: V3::default(),
            strikethrough_end: V3::default(),
            strikethrough_color: Color32::WHITE,
            strikethrough_point_size: 0.0,
            strikethrough_scale: 0.0,
            strikethrough_baseline: 0.0,
            highlight_begun: false,
            highlight_start: V3::default(),
            highlight_end: V3::default(),
            highlight_state: HighlightState { color: Color32::new(255, 255, 0, 64), padding: Offset::default() },
            j: 0,
            font: 0,
            character: 0,
            is_white_space: false,
            line_number: 0,
            line: LineInfo::default(),
        };
        while f.j < self.character_count {
            let c = *self.chr(f.j);
            f.font = c.font;
            f.character = c.character;
            f.is_white_space = chars::is_white_space(c.character);
            f.line_number = c.line_number;
            f.line = self.text_info.line_info[c.line_number as usize];
            f.line_count = c.line_number + 1;
            self.finish_alignment(&mut f);
            f.offset = f.anchor + f.justification_offset;
            self.finish_vertices(&mut f);
            self.finish_records(&mut f);
            self.finish_words(&mut f);
            self.finish_underline(&mut f);
            self.finish_strikethrough(&mut f);
            self.finish_highlight(&mut f);
            f.last_line = f.line_number;
            f.j += 1;
        }
        self.text_info.mesh_info[self.underline.material_index as usize].vertex_count = f.vertex_index;
        self.text_info.character_count = self.character_count;
        self.text_info.line_count = f.line_count;
        self.text_info.word_count = if f.word_count == 0 || self.character_count <= 0 { 1 } else { f.word_count };
        self.text_info.page_count = self.page_number + 1;
        let reverse = self.geometry_sorting_order != 0;
        if reverse {
            sort_geometry_reverse(&mut self.text_info.mesh_info[0]);
        }
        let materials = (self.text_info.material_count.max(0) as usize).min(self.text_info.mesh_info.len());
        for mesh in self.text_info.mesh_info.iter_mut().take(materials).skip(1) {
            clear_unused_vertices(mesh);
            if reverse {
                sort_geometry_reverse(mesh);
            }
        }
    }

    /// The line's horizontal offset for this character (`vector10`); a line of another alignment value keeps the last one.
    fn finish_alignment(&mut self, f: &mut Finish) {
        let line = &f.line;
        let rtl = self.is_right_to_left;
        let ch = f.character;
        match line.alignment {
            align::LEFT => f.justification_offset = if rtl { v3(0.0 - line.max_advance, 0.0, 0.0) } else { v3(0.0 + line.margin_left, 0.0, 0.0) },
            align::CENTER => f.justification_offset = v3(line.margin_left + line.width / 2.0 - line.max_advance / 2.0, 0.0, 0.0),
            align::GEOMETRY => f.justification_offset = v3(line.margin_left + line.width / 2.0 - (line.line_extents.min.x + line.line_extents.max.x) / 2.0, 0.0, 0.0),
            align::RIGHT => f.justification_offset = if rtl { v3(line.margin_left + line.width, 0.0, 0.0) } else { v3(line.margin_left + line.width - line.max_advance, 0.0, 0.0) },
            align::JUSTIFIED | align::FLUSH => {
                if f.j > line.last_visible_character_index || ch == 10 || ch == 0xad || ch == 0x200b || ch == 0x2060 || ch == 3 {
                    return;
                }
                let line_start = if rtl { v3(line.margin_left + line.width, 0.0, 0.0) } else { v3(line.margin_left, 0.0, 0.0) };
                let last_character = self.chr(line.last_character_index).character;
                let is_flush = (line.alignment & align::FLUSH) == align::FLUSH;
                if !((!chars::is_control(last_character) && f.line_number < self.flow.line_number) || is_flush || line.max_advance > line.width) {
                    f.justification_offset = line_start;
                    return;
                }
                if f.line_number != f.last_line || f.j == 0 || f.j == self.first_visible_character {
                    f.justification_offset = line_start;
                    f.is_first_separator = chars::is_separator(ch);
                    return;
                }
                let gap = if !rtl { line.width - line.max_advance } else { line.width + line.max_advance };
                let mut visible_count = line.visible_character_count - 1 + line.control_character_count;
                let mut space_count = line.visible_space_count - line.control_character_count;
                if f.is_first_separator {
                    space_count -= 1;
                    visible_count += 1;
                }
                let ratio = if space_count > 0 { self.word_wrapping_ratios } else { 1.0 };
                if space_count < 1 {
                    space_count = 1;
                }
                let step = if ch != 0xa0 && (ch == 9 || chars::is_separator(ch)) { v3(gap * (1.0 - ratio) / space_count as f32, 0.0, 0.0) } else { v3(gap * ratio / visible_count as f32, 0.0, 0.0) };
                if !rtl {
                    f.justification_offset += step;
                } else {
                    f.justification_offset -= step;
                }
            }
            _ => {}
        }
    }
}
