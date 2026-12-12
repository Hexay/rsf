//! Finishing loop: uv2 mapping, the SDF scale in uv.w, the visibility limits and the final vertex
//! positions of one character.

use crate::info::CharacterInfo;
use crate::layout::CHARACTER;
use crate::layout_finish::Finish;
use crate::state::TextState;
use crate::types::*;

/// `transform.lossyScale.y` and `canvas.scaleFactor` of the fixed ScreenSpaceOverlay canvas.
const LOSSY_SCALE_Y: f32 = 1.0;
const SCALE_FACTOR: f32 = 1.0;

fn map_horizontal(c: &mut CharacterInfo, horizontal: i32, vertical: i32, line: Extents, mesh: Extents, shift: f32, uv_offset: f32) {
    match horizontal {
        mapping::CHARACTER => {
            c.vertex_bl.uv2.x = 0.0;
            c.vertex_tl.uv2.x = 0.0;
            c.vertex_tr.uv2.x = 1.0;
            c.vertex_br.uv2.x = 1.0;
        }
        // `m_textAlignment` is `Converted` once the component has started, never `Justified`.
        mapping::LINE => {
            let u = |x: f32| (x - line.min.x) / (line.max.x - line.min.x) + uv_offset;
            c.vertex_bl.uv2.x = u(c.vertex_bl.position.x);
            c.vertex_tl.uv2.x = u(c.vertex_tl.position.x);
            c.vertex_tr.uv2.x = u(c.vertex_tr.position.x);
            c.vertex_br.uv2.x = u(c.vertex_br.position.x);
        }
        mapping::PARAGRAPH => {
            let u = |x: f32| (x + shift - mesh.min.x) / (mesh.max.x - mesh.min.x) + uv_offset;
            c.vertex_bl.uv2.x = u(c.vertex_bl.position.x);
            c.vertex_tl.uv2.x = u(c.vertex_tl.position.x);
            c.vertex_tr.uv2.x = u(c.vertex_tr.position.x);
            c.vertex_br.uv2.x = u(c.vertex_br.position.x);
        }
        mapping::MATCH_ASPECT => {
            match vertical {
                mapping::CHARACTER => {
                    c.vertex_bl.uv2.y = 0.0;
                    c.vertex_tl.uv2.y = 1.0;
                    c.vertex_tr.uv2.y = 0.0;
                    c.vertex_br.uv2.y = 1.0;
                }
                mapping::LINE => {
                    c.vertex_bl.uv2.y = (c.vertex_bl.position.y - line.min.y) / (line.max.y - line.min.y) + uv_offset;
                    c.vertex_tl.uv2.y = (c.vertex_tl.position.y - line.min.y) / (line.max.y - line.min.y) + uv_offset;
                    c.vertex_tr.uv2.y = c.vertex_bl.uv2.y;
                    c.vertex_br.uv2.y = c.vertex_tl.uv2.y;
                }
                mapping::PARAGRAPH => {
                    c.vertex_bl.uv2.y = (c.vertex_bl.position.y - mesh.min.y) / (mesh.max.y - mesh.min.y) + uv_offset;
                    c.vertex_tl.uv2.y = (c.vertex_tl.position.y - mesh.min.y) / (mesh.max.y - mesh.min.y) + uv_offset;
                    c.vertex_tr.uv2.y = c.vertex_bl.uv2.y;
                    c.vertex_br.uv2.y = c.vertex_tl.uv2.y;
                }
                _ => {}
            }
            let inset = (1.0 - (c.vertex_bl.uv2.y + c.vertex_tl.uv2.y) * c.aspect_ratio) / 2.0;
            c.vertex_bl.uv2.x = c.vertex_bl.uv2.y * c.aspect_ratio + inset + uv_offset;
            c.vertex_tl.uv2.x = c.vertex_bl.uv2.x;
            c.vertex_tr.uv2.x = c.vertex_tl.uv2.y * c.aspect_ratio + inset + uv_offset;
            c.vertex_br.uv2.x = c.vertex_tr.uv2.x;
        }
        _ => {}
    }
}

fn map_vertical(c: &mut CharacterInfo, vertical: i32, descender: f32, ascender: f32, mesh: Extents) {
    match vertical {
        mapping::CHARACTER => {
            c.vertex_bl.uv2.y = 0.0;
            c.vertex_tl.uv2.y = 1.0;
            c.vertex_tr.uv2.y = 1.0;
            c.vertex_br.uv2.y = 0.0;
        }
        mapping::LINE => {
            c.vertex_bl.uv2.y = (c.vertex_bl.position.y - descender) / (ascender - descender);
            c.vertex_tl.uv2.y = (c.vertex_tl.position.y - descender) / (ascender - descender);
            c.vertex_tr.uv2.y = c.vertex_tl.uv2.y;
            c.vertex_br.uv2.y = c.vertex_bl.uv2.y;
        }
        mapping::PARAGRAPH => {
            c.vertex_bl.uv2.y = (c.vertex_bl.position.y - mesh.min.y) / (mesh.max.y - mesh.min.y);
            c.vertex_tl.uv2.y = (c.vertex_tl.position.y - mesh.min.y) / (mesh.max.y - mesh.min.y);
            c.vertex_tr.uv2.y = c.vertex_tl.uv2.y;
            c.vertex_br.uv2.y = c.vertex_bl.uv2.y;
        }
        mapping::MATCH_ASPECT => {
            let inset = (1.0 - (c.vertex_bl.uv2.x + c.vertex_tr.uv2.x) / c.aspect_ratio) / 2.0;
            c.vertex_bl.uv2.y = inset + c.vertex_bl.uv2.x / c.aspect_ratio;
            c.vertex_tl.uv2.y = inset + c.vertex_tr.uv2.x / c.aspect_ratio;
            c.vertex_br.uv2.y = c.vertex_bl.uv2.y;
            c.vertex_tr.uv2.y = c.vertex_tl.uv2.y;
        }
        _ => {}
    }
}

impl TextState {
    pub(crate) fn finish_vertices(&mut self, f: &mut Finish) {
        let j = f.j;
        let mesh = self.flow.mesh_extents;
        let c = &mut self.text_info.character_info[j as usize];
        if !c.is_visible {
            return;
        }
        let element_type = c.element_type;
        if element_type == CHARACTER {
            let uv_offset = self.uv_line_offset * f.line_number as f32 % 1.0;
            map_horizontal(c, self.horizontal_mapping, self.vertical_mapping, f.line.line_extents, mesh, f.justification_offset.x, uv_offset);
            map_vertical(c, self.vertical_mapping, f.line.descender, f.line.ascender, mesh);
            f.xscale = c.scale * (1.0 - self.char_width_adj_delta) * self.character_horizontal_scale;
            if !c.is_using_alternate_typeface && (c.style & style::BOLD) == style::BOLD {
                f.xscale *= -1.0;
            }
            f.xscale *= f32::abs(LOSSY_SCALE_Y) / SCALE_FACTOR;
            c.vertex_bl.uv.w = f.xscale;
            c.vertex_tl.uv.w = f.xscale;
            c.vertex_tr.uv.w = f.xscale;
            c.vertex_br.uv.w = f.xscale;
        }
        let within = j < self.max_visible_characters && f.word_count < self.max_visible_words && f.line_number < self.max_visible_lines;
        if within && (self.overflow_mode != overflow::PAGE || c.page_number == f.page_to_display) {
            c.vertex_bl.position += f.offset;
            c.vertex_tl.position += f.offset;
            c.vertex_tr.position += f.offset;
            c.vertex_br.position += f.offset;
        } else {
            c.vertex_bl.position = V3::default();
            c.vertex_tl.position = V3::default();
            c.vertex_tr.position = V3::default();
            c.vertex_br.position = V3::default();
            c.is_visible = false;
        }
        if element_type == CHARACTER {
            self.fill_character_vertex_buffers(j);
        }
    }

    /// The character's record moves with its quad; a finished line's record follows.
    pub(crate) fn finish_records(&mut self, f: &mut Finish) {
        let offset = f.offset;
        let c = &mut self.text_info.character_info[f.j as usize];
        c.bottom_left += offset;
        c.top_left += offset;
        c.top_right += offset;
        c.bottom_right += offset;
        c.origin += offset.x;
        c.x_advance += offset.x;
        c.ascender += offset.y;
        c.descender += offset.y;
        c.base_line += offset.y;
        if f.line_number != f.last_line || f.j == self.character_count - 1 {
            if f.line_number != f.last_line {
                self.move_line(f.last_line, offset);
            }
            if f.j == self.character_count - 1 {
                self.move_line(f.line_number, offset);
            }
        }
    }

    fn move_line(&mut self, line_number: i32, offset: V3) {
        let info = &mut self.text_info;
        let line = &mut info.line_info[line_number as usize];
        line.baseline += offset.y;
        line.ascender += offset.y;
        line.descender += offset.y;
        line.max_advance += offset.x;
        line.line_extents.min = v2(info.character_info[line.first_character_index as usize].bottom_left.x, line.descender);
        line.line_extents.max = v2(info.character_info[line.last_visible_character_index as usize].top_right.x, line.ascender);
    }
}
