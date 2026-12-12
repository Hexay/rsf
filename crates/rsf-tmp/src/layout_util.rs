//! Small helpers of the layout: record access, array growth, resets, and the UnityEngine math the
//! glyph rotation uses.

use crate::info::{CharacterInfo, LineInfo, MeshInfo, PageInfo, WordInfo};
use crate::preferred_util::next_power_of_two;
use crate::state::TextState;
use crate::types::*;

/// port: Color.op_Implicit(Color) -> Color32
pub(crate) fn color_to_color32(c: [f32; 4]) -> Color32 {
    let channel = |v: f32| ((clamp(v, 0.0, 1.0) * 255.0) as f64).round_ties_even() as f32 as u8;
    Color32::new(channel(c[0]), channel(c[1]), channel(c[2]), channel(c[3]))
}

/// port: Quaternion.op_Equality (against `Quaternion.identity`)
pub(crate) fn is_identity_rotation(q: [f32; 4]) -> bool {
    let dot = q[0] * 0.0 + q[1] * 0.0 + q[2] * 0.0 + q[3] * 1.0;
    dot > 1.0f32 - 0.000001f32
}

/// port: Matrix4x4.Rotate
///
/// Rows of the upper 3x3; the translation column is zero.
pub(crate) fn rotation_matrix(q: [f32; 4]) -> [[f32; 3]; 3] {
    let [qx, qy, qz, qw] = q;
    let x = qx * 2.0;
    let y = qy * 2.0;
    let z = qz * 2.0;
    let xx = qx * x;
    let yy = qy * y;
    let zz = qz * z;
    let xy = qx * y;
    let xz = qx * z;
    let yz = qy * z;
    let wx = qw * x;
    let wy = qw * y;
    let wz = qw * z;
    [[1.0 - (yy + zz), xy - wz, xz + wy], [xy + wz, 1.0 - (xx + zz), yz - wx], [xz - wy, yz + wx, 1.0 - (xx + yy)]]
}

/// port: Matrix4x4.MultiplyPoint3x4
pub(crate) fn multiply_point_3x4(m: &[[f32; 3]; 3], p: V3) -> V3 {
    v3(m[0][0] * p.x + m[0][1] * p.y + m[0][2] * p.z + 0.0, m[1][0] * p.x + m[1][1] * p.y + m[1][2] * p.z + 0.0, m[2][0] * p.x + m[2][1] * p.y + m[2][2] * p.z + 0.0)
}

fn block_size(size: i32) -> i32 {
    if size > 1024 { size + 256 } else { next_power_of_two(size) }
}

/// port: TMP_MeshInfo.Clear(bool)
pub(crate) fn clear_mesh(mesh: &mut MeshInfo) {
    mesh.vertices.fill(V3::default());
    mesh.vertex_count = 0;
}

/// port: TMP_MeshInfo.ClearUnusedVertices()
pub(crate) fn clear_unused_vertices(mesh: &mut MeshInfo) {
    let from = mesh.vertex_count.max(0) as usize;
    if from < mesh.vertices.len() {
        mesh.vertices[from..].fill(V3::default());
    }
}

/// port: TMP_MeshInfo.SortGeometry(VertexSortingOrder) with `VertexSortingOrder.Reverse`
pub(crate) fn sort_geometry_reverse(mesh: &mut MeshInfo) {
    let quads = mesh.vertex_count / 4;
    for i in 0..quads {
        let src = i * 4;
        let dst = (quads - i - 1) * 4;
        if src < dst {
            swap_vertex_data(mesh, src as usize, dst as usize);
        }
    }
}

/// port: TMP_MeshInfo.SwapVertexData
fn swap_vertex_data(mesh: &mut MeshInfo, src: usize, dst: usize) {
    for k in 0..4 {
        mesh.vertices.swap(dst + k, src + k);
        mesh.uvs0.swap(dst + k, src + k);
        mesh.uvs2.swap(dst + k, src + k);
        mesh.colors32.swap(dst + k, src + k);
    }
}

impl TextState {
    /// `m_textInfo.characterInfo[m_characterCount]`
    pub(crate) fn cur(&mut self) -> &mut CharacterInfo {
        let at = self.character_count as usize;
        &mut self.text_info.character_info[at]
    }

    pub(crate) fn chr(&self, at: i32) -> &CharacterInfo {
        &self.text_info.character_info[at as usize]
    }

    /// `m_textInfo.lineInfo[m_lineNumber]`
    pub(crate) fn cur_line(&mut self) -> &mut LineInfo {
        let at = self.flow.line_number as usize;
        &mut self.text_info.line_info[at]
    }

    /// port: TMP_TextInfo.ClearPageInfo
    pub(crate) fn clear_page_info(&mut self) {
        for page in &mut self.text_info.page_info {
            *page = PageInfo { first_character_index: 0, last_character_index: 0, ascender: -32767.0, base_line: 0.0, descender: 32767.0 };
        }
    }

    /// port: TMP_TextInfo.ClearLineInfo
    pub(crate) fn clear_line_info(&mut self) {
        for line in &mut self.text_info.line_info {
            line.character_count = 0;
            line.space_count = 0;
            line.word_count = 0;
            line.control_character_count = 0;
            line.visible_character_count = 0;
            line.visible_space_count = 0;
            line.ascender = -32767.0;
            line.baseline = 0.0;
            line.descender = 32767.0;
            line.max_advance = 0.0;
            line.margin_left = 0.0;
            line.margin_right = 0.0;
            line.line_extents.min = v2(32767.0, 32767.0);
            line.line_extents.max = v2(-32767.0, -32767.0);
            line.width = 0.0;
        }
    }

    /// port: TMP_TextInfo.Resize(ref T[], int, bool) on `pageInfo`, block allocated
    pub(crate) fn resize_page_info(&mut self, size: i32) {
        let size = block_size(size).max(0) as usize;
        if size != self.text_info.page_info.len() {
            self.text_info.page_info.resize(size, PageInfo::default());
        }
    }

    /// port: TMP_TextInfo.Resize(ref T[], int) on `wordInfo`
    pub(crate) fn resize_word_info(&mut self, size: i32) {
        self.text_info.word_info.resize(block_size(size).max(0) as usize, WordInfo::default());
    }

    /// port: TMP_Text.ResizeLineExtents
    pub(crate) fn resize_line_extents(&mut self, size: i32) {
        let size = if size > 1024 { size + 256 } else { next_power_of_two(size + 1) };
        let fresh = LineInfo { line_extents: Extents { min: LARGE_POSITIVE_V2, max: LARGE_NEGATIVE_V2 }, ascender: LARGE_NEGATIVE_FLOAT, descender: LARGE_POSITIVE_FLOAT, ..LineInfo::default() };
        self.text_info.line_info.resize(size.max(0) as usize, fresh);
    }

    /// port: TMP_Text.AdjustLineOffset
    pub(crate) fn adjust_line_offset(&mut self, start_index: i32, end_index: i32, offset: f32) {
        let shift = v3(0.0, offset, 0.0);
        for i in start_index..=end_index {
            let c = &mut self.text_info.character_info[i as usize];
            c.bottom_left -= shift;
            c.top_left -= shift;
            c.top_right -= shift;
            c.bottom_right -= shift;
            c.ascender -= shift.y;
            c.base_line -= shift.y;
            c.descender -= shift.y;
            if c.is_visible {
                c.vertex_bl.position -= shift;
                c.vertex_tl.position -= shift;
                c.vertex_tr.position -= shift;
                c.vertex_br.position -= shift;
            }
        }
    }
}
