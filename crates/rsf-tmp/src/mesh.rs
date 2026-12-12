//! Glyph quads and decoration geometry.
//!
//! No vertex gradient, no gamma conversion. In `draw_underline_mesh` and `draw_text_highlight` the
//! unary minus sites are the IL's `neg`; the one `0.0 - x` is a subtraction there too.

use crate::info::MeshInfo;
use crate::state::TextState;
use crate::types::{min, v2, v3, Color32, V2, V3, V4};

const MAX_QUADS: i32 = 16383;
const COLOR_GLYPHS: i32 = 0x1_0000;

/// port: TMP_MeshInfo..ctor(Mesh, int)
pub fn new_mesh_info(size: i32) -> MeshInfo {
    let mut mesh = MeshInfo::with_quads(size.clamp(0, MAX_QUADS) as usize);
    mesh.colors32.fill(Color32::WHITE);
    mesh
}

/// port: TMP_MeshInfo.ResizeMeshInfo(int)
pub fn resize_mesh_info(mesh: &mut MeshInfo, size: i32) {
    mesh.resize_quads(size.clamp(0, MAX_QUADS) as usize);
}

fn uv(x: f32, y: f32, w: f32) -> V4 {
    V4 { x, y, z: 0.0, w }
}

impl TextState {
    /// port: TMP_Text.SaveGlyphVertexInfo
    pub fn save_glyph_vertex_info(&mut self, padding: f32, style_padding: f32, vertex_color: Color32) {
        let font = &self.fonts.assets[self.flow.current_font_asset].source;
        let (atlas_width, atlas_height) = (font.atlas_width as f32, font.atlas_height as f32);
        let color_glyphs = (font.atlas_render_mode & COLOR_GLYPHS) == COLOR_GLYPHS;
        let style_padding = if self.is_sdf_shader { style_padding } else { 0.0 };
        let rect = self.cached_text_element.unwrap_or_default().glyph.rect;
        let mut color = vertex_color;
        color.a = if self.font_color32.a < color.a { self.font_color32.a } else { color.a };
        if color_glyphs {
            color = Color32::new(255, 255, 255, color.a);
        }

        let bl = v2((rect.x as f32 - padding - style_padding) / atlas_width, (rect.y as f32 - padding - style_padding) / atlas_height);
        let tl = v2(bl.x, (rect.y as f32 + padding + style_padding + rect.height as f32) / atlas_height);
        let tr = v2((rect.x as f32 + padding + style_padding + rect.width as f32) / atlas_width, tl.y);
        let br = v2(tr.x, bl.y);

        let c = &mut self.text_info.character_info[self.character_count as usize];
        c.vertex_bl.position = c.bottom_left;
        c.vertex_tl.position = c.top_left;
        c.vertex_tr.position = c.top_right;
        c.vertex_br.position = c.bottom_right;
        c.vertex_bl.color = color;
        c.vertex_tl.color = color;
        c.vertex_tr.color = color;
        c.vertex_br.color = color;
        c.vertex_bl.uv = uv(bl.x, bl.y, 0.0);
        c.vertex_tl.uv = uv(tl.x, tl.y, 0.0);
        c.vertex_tr.uv = uv(tr.x, tr.y, 0.0);
        c.vertex_br.uv = uv(br.x, br.y, 0.0);
    }

    /// port: TMP_Text.FillCharacterVertexBuffers
    pub fn fill_character_vertex_buffers(&mut self, i: i32) {
        let c = &mut self.text_info.character_info[i as usize];
        let mesh = &mut self.text_info.mesh_info[c.material_reference_index as usize];
        let vertex_count = mesh.vertex_count;
        if vertex_count as usize >= mesh.vertices.len() {
            resize_mesh_info(mesh, crate::parse::next_power_of_two((vertex_count + 4) / 4));
        }
        c.vertex_index = vertex_count;
        let at = vertex_count as usize;
        for (k, vertex) in [c.vertex_bl, c.vertex_tl, c.vertex_tr, c.vertex_br].into_iter().enumerate() {
            mesh.vertices[at + k] = vertex.position;
            mesh.uvs0[at + k] = vertex.uv;
            mesh.uvs2[at + k] = vertex.uv2;
            mesh.colors32[at + k] = vertex.color;
        }
        mesh.vertex_count = vertex_count + 4;
    }

    /// port: TMP_Text.DrawUnderlineMesh
    #[allow(clippy::too_many_arguments)]
    pub fn draw_underline_mesh(&mut self, start: V3, end: V3, index: &mut i32, start_scale: f32, end_scale: f32, max_scale: f32, sdf_scale: f32, underline_color: Color32) {
        self.get_underline_special_character(self.font_asset);
        let Some(character) = self.underline.character else {
            return;
        };
        let (mut start, mut end) = (start, end);
        let font = &self.fonts.assets[self.underline.font];
        let mesh = &mut self.text_info.mesh_info[self.underline.material_index as usize];
        let needed = *index + 12;
        if needed as usize > mesh.vertices.len() {
            resize_mesh_info(mesh, needed / 4);
        }
        start.y = min(start.y, end.y);
        end.y = min(start.y, end.y);
        let metrics = character.glyph.metrics;
        let rect = character.glyph.rect;
        let padding = self.padding;
        let mut segment_width = metrics.width / 2.0 * max_scale;
        if end.x - start.x < metrics.width * max_scale {
            segment_width = (end.x - start.x) / 2.0;
        }
        let start_padding = padding * start_scale / max_scale;
        let end_padding = padding * end_scale / max_scale;
        let thickness = font.face.underline_thickness;

        let at = *index as usize;
        let v = &mut mesh.vertices;
        v[at] = start + v3(0.0, 0.0 - (thickness + padding) * max_scale, 0.0);
        v[at + 1] = start + v3(0.0, padding * max_scale, 0.0);
        v[at + 2] = v[at + 1] + v3(segment_width, 0.0, 0.0);
        v[at + 3] = v[at] + v3(segment_width, 0.0, 0.0);
        v[at + 4] = v[at + 3];
        v[at + 5] = v[at + 2];
        v[at + 6] = end + v3(-segment_width, padding * max_scale, 0.0);
        v[at + 7] = end + v3(-segment_width, -(thickness + padding) * max_scale, 0.0);
        v[at + 8] = v[at + 7];
        v[at + 9] = v[at + 6];
        v[at + 10] = end + v3(0.0, padding * max_scale, 0.0);
        v[at + 11] = end + v3(0.0, -(thickness + padding) * max_scale, 0.0);

        let atlas_width = font.source.atlas_width as f32;
        let atlas_height = font.source.atlas_height as f32;
        let w = sdf_scale.abs();
        let uv0 = uv((rect.x as f32 - start_padding) / atlas_width, (rect.y as f32 - padding) / atlas_height, w);
        let uv1 = uv(uv0.x, ((rect.y + rect.height) as f32 + padding) / atlas_height, w);
        let uv2 = uv((rect.x as f32 - start_padding + rect.width as f32 / 2.0) / atlas_width, uv1.y, w);
        let uv3 = uv(uv2.x, uv0.y, w);
        let uv4 = uv((rect.x as f32 + end_padding + rect.width as f32 / 2.0) / atlas_width, uv1.y, w);
        let uv5 = uv(uv4.x, uv0.y, w);
        let uv6 = uv((rect.x as f32 + end_padding + rect.width as f32) / atlas_width, uv1.y, w);
        let uv7 = uv(uv6.x, uv0.y, w);
        let uvs = &mut mesh.uvs0;
        uvs[at] = uv0;
        uvs[at + 1] = uv1;
        uvs[at + 2] = uv2;
        uvs[at + 3] = uv3;
        uvs[at + 4] = uv(uv2.x - uv2.x * 0.001, uv0.y, w);
        uvs[at + 5] = uv(uv2.x - uv2.x * 0.001, uv1.y, w);
        uvs[at + 6] = uv(uv2.x + uv2.x * 0.001, uv1.y, w);
        uvs[at + 7] = uv(uv2.x + uv2.x * 0.001, uv0.y, w);
        uvs[at + 8] = uv5;
        uvs[at + 9] = uv4;
        uvs[at + 10] = uv6;
        uvs[at + 11] = uv7;

        let v = &mesh.vertices;
        let span = |x: f32| (x - start.x) / (end.x - start.x);
        let uvs2 = &mut mesh.uvs2;
        let mut x = span(v[at + 2].x);
        uvs2[at] = v2(0.0, 0.0);
        uvs2[at + 1] = v2(0.0, 1.0);
        uvs2[at + 2] = v2(x, 1.0);
        uvs2[at + 3] = v2(x, 0.0);
        let mut x0 = span(v[at + 4].x);
        x = span(v[at + 6].x);
        uvs2[at + 4] = v2(x0, 0.0);
        uvs2[at + 5] = v2(x0, 1.0);
        uvs2[at + 6] = v2(x, 1.0);
        uvs2[at + 7] = v2(x, 0.0);
        x0 = span(v[at + 8].x);
        uvs2[at + 8] = v2(x0, 0.0);
        uvs2[at + 9] = v2(x0, 1.0);
        uvs2[at + 10] = v2(1.0, 1.0);
        uvs2[at + 11] = v2(1.0, 0.0);

        let mut color = underline_color;
        color.a = if self.font_color32.a < color.a { self.font_color32.a } else { color.a };
        mesh.colors32[at..at + 12].fill(color);
        *index += 12;
    }

    /// port: TMP_Text.DrawTextHighlight
    pub fn draw_text_highlight(&mut self, start: V3, end: V3, index: &mut i32, highlight_color: Color32) {
        if self.underline.character.is_none() {
            self.get_underline_special_character(self.font_asset);
        }
        let Some(character) = self.underline.character else {
            return;
        };
        let font = &self.fonts.assets[self.underline.font].source;
        let mesh = &mut self.text_info.mesh_info[self.underline.material_index as usize];
        let needed = *index + 4;
        if needed as usize > mesh.vertices.len() {
            resize_mesh_info(mesh, needed / 4);
        }
        let at = *index as usize;
        mesh.vertices[at] = start;
        mesh.vertices[at + 1] = v3(start.x, end.y, 0.0);
        mesh.vertices[at + 2] = end;
        mesh.vertices[at + 3] = v3(end.x, start.y, 0.0);

        let atlas_width = font.atlas_width as f32;
        let atlas_height = font.atlas_height as f32;
        let rect = character.glyph.rect;
        let center = v2((rect.x as f32 + rect.width as f32 / 2.0) / atlas_width, (rect.y as f32 + rect.height as f32 / 2.0) / atlas_height);
        let texel = v2(1.0 / atlas_width, 1.0 / atlas_height);
        let add = |a: V2, b: V2| uv(a.x + b.x, a.y + b.y, 0.0);
        mesh.uvs0[at] = uv(center.x - texel.x, center.y - texel.y, 0.0);
        mesh.uvs0[at + 1] = add(center, v2(-texel.x, texel.y));
        mesh.uvs0[at + 2] = add(center, texel);
        mesh.uvs0[at + 3] = add(center, v2(texel.x, -texel.y));
        mesh.uvs2[at..at + 4].fill(v2(0.0, 1.0));

        let mut color = highlight_color;
        color.a = if self.font_color32.a < color.a { self.font_color32.a } else { color.a };
        mesh.colors32[at..at + 4].fill(color);
        *index += 4;
    }
}
