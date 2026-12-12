//! The oracle's `post` records (TmpKind.cs: Char / Line / Word / Link / Page / State lists), same fields, same order.

use rsf_tmp::TextState;
use rsf_tmp::info::*;
use rsf_tmp::types::{Color32, V2, V3};

pub const CHAR: [&str; 51] = [
    "elementType", "character", "index", "stringLength", "materialReferenceIndex", "isUsingAlternateTypeface", "pointSize", "lineNumber", "pageNumber", "vertexIndex",
    "topLeft.x", "topLeft.y", "topLeft.z", "bottomLeft.x", "bottomLeft.y", "bottomLeft.z", "topRight.x", "topRight.y", "topRight.z", "bottomRight.x", "bottomRight.y", "bottomRight.z",
    "origin", "xAdvance", "ascender", "baseLine", "descender", "adjustedAscender", "adjustedDescender", "adjustedHorizontalAdvance", "aspectRatio", "scale",
    "color", "underlineColor", "underlineVertexIndex", "strikethroughColor", "strikethroughVertexIndex", "highlightColor",
    "highlightState.color", "highlightState.padding.left", "highlightState.padding.right", "highlightState.padding.top", "highlightState.padding.bottom",
    "style", "isVisible", "glyph", "font", "", "", "", "",
];

pub const LINE: [&str; 24] = [
    "controlCharacterCount", "characterCount", "visibleCharacterCount", "spaceCount", "visibleSpaceCount", "wordCount", "firstCharacterIndex", "firstVisibleCharacterIndex",
    "lastCharacterIndex", "lastVisibleCharacterIndex", "length", "lineHeight", "ascender", "baseline", "descender", "maxAdvance", "width", "marginLeft", "marginRight",
    "alignment", "lineExtents.min.x", "lineExtents.min.y", "lineExtents.max.x", "lineExtents.max.y",
];

pub const STATE: [&str; 7] = ["m_fontSize", "m_isTextTruncated", "m_firstOverflowCharacterIndex", "m_padding", "m_marginWidth", "m_marginHeight", "m_isUsingBold"];
pub const VERTEX: [&str; 10] = ["position.x", "position.y", "position.z", "uv0.x", "uv0.y", "uv0.z", "uv0.w", "uv2.x", "uv2.y", "color"];

#[derive(Default)]
struct Hex(String);

impl Hex {
    fn f(mut self, v: f32) -> Self {
        self.0 += &format!("{:08x}", v.to_bits());
        self
    }

    fn i(mut self, v: i32) -> Self {
        self.0 += &format!("{v:08x}");
        self
    }

    fn b(self, v: bool) -> Self {
        self.i(v as i32)
    }

    fn c(mut self, c: Color32) -> Self {
        self.0 += &format!("{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a);
        self
    }

    fn v3(self, v: V3) -> Self {
        self.f(v.x).f(v.y).f(v.z)
    }

    fn v2(self, v: V2) -> Self {
        self.f(v.x).f(v.y)
    }
}

fn character(s: &TextState, c: &CharacterInfo) -> String {
    let h = Hex::default().i(c.element_type).i(c.character as i32).i(c.index).i(c.string_length).i(c.material_reference_index).b(c.is_using_alternate_typeface);
    let h = h.f(c.point_size).i(c.line_number).i(c.page_number).i(c.vertex_index).v3(c.top_left).v3(c.bottom_left).v3(c.top_right).v3(c.bottom_right);
    let h = h.f(c.origin).f(c.x_advance).f(c.ascender).f(c.base_line).f(c.descender).f(c.adjusted_ascender).f(c.adjusted_descender).f(c.adjusted_horizontal_advance);
    let h = h.f(c.aspect_ratio).f(c.scale).c(c.color).c(c.underline_color).i(c.underline_vertex_index).c(c.strikethrough_color).i(c.strikethrough_vertex_index).c(c.highlight_color);
    let p = c.highlight_state.padding;
    let h = h.c(c.highlight_state.color).f(p.left).f(p.right).f(p.top).f(p.bottom).i(c.style).b(c.is_visible);
    match c.text_element {
        Some(e) => h.i(e.glyph_index as i32).i(s.fonts.assets[c.font].hash_code).0,
        None => h.i(0).i(0).0,
    }
}

fn line(l: &LineInfo) -> String {
    let h = Hex::default().i(l.control_character_count).i(l.character_count).i(l.visible_character_count).i(l.space_count).i(l.visible_space_count).i(l.word_count);
    let h = h.i(l.first_character_index).i(l.first_visible_character_index).i(l.last_character_index).i(l.last_visible_character_index).f(l.length).f(l.line_height);
    h.f(l.ascender).f(l.baseline).f(l.descender).f(l.max_advance).f(l.width).f(l.margin_left).f(l.margin_right).i(l.alignment).v2(l.line_extents.min).v2(l.line_extents.max).0
}

fn mesh(m: &MeshInfo) -> String {
    // `Vector3 ==` of the oracle's trim: a squared distance under 1e-10 is equal.
    let zero = |v: &V3| v.x * v.x + v.y * v.y + v.z * v.z < 9.999_999_44e-11;
    let mut n = m.vertices.len();
    while n > 0 && zero(&m.vertices[n - 1]) {
        n -= 1;
    }
    n = n.div_ceil(4) * 4;
    (0..n).map(|i| Hex::default().v3(m.vertices[i]).f(m.uvs0[i].x).f(m.uvs0[i].y).f(m.uvs0[i].z).f(m.uvs0[i].w).v2(m.uvs2[i]).c(m.colors32[i]).0).collect()
}

pub struct Post {
    pub n: Vec<i32>,
    pub state: String,
    pub chars: Vec<String>,
    pub lines: Vec<String>,
    pub words: Vec<String>,
    pub links: Vec<String>,
    pub pages: Vec<String>,
    pub mesh: Vec<String>,
}

pub fn post(s: &TextState) -> Post {
    let t = &s.text_info;
    let state = Hex::default().f(s.font_size).b(s.is_text_truncated).i(s.first_overflow_character_index).f(s.padding).f(s.margin_width).f(s.margin_height).b(s.is_using_bold).0;
    Post {
        n: vec![t.character_count, t.space_count, t.word_count, t.link_count, t.line_count, t.page_count, t.material_count],
        state,
        chars: t.character_info.iter().take(t.character_count as usize).map(|c| character(s, c)).collect(),
        lines: t.line_info.iter().take(t.line_count as usize).map(line).collect(),
        words: t.word_info.iter().take(t.word_count as usize).map(|w| Hex::default().i(w.first_character_index).i(w.last_character_index).i(w.character_count).0).collect(),
        links: t
            .link_info
            .iter()
            .take(t.link_count as usize)
            .map(|l| Hex::default().i(l.hash_code).i(l.link_id_first_character_index).i(l.link_id_length).i(l.link_text_first_character_index).i(l.link_text_length).0)
            .collect(),
        pages: t.page_info.iter().take(t.page_count as usize).map(|p| Hex::default().i(p.first_character_index).i(p.last_character_index).f(p.ascender).f(p.base_line).f(p.descender).0).collect(),
        mesh: t.mesh_info.iter().take(t.material_count as usize).map(mesh).collect(),
    }
}

pub fn pair(v: V2) -> String {
    Hex::default().v2(v).0
}
