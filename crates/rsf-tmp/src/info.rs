//! `TMP_TextInfo` and its records. Field order follows the original structs.

use crate::font::Character;
use crate::types::{Color32, Extents, HighlightState, V2, V3, V4};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: V3,
    pub uv: V4,
    pub uv2: V2,
    pub color: Color32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CharacterInfo {
    pub element_type: i32,
    pub character: u16,
    pub index: i32,
    pub string_length: i32,
    pub text_element: Option<Character>,
    /// Font arena index (`Fonts::assets`).
    pub font: usize,
    pub material_reference_index: i32,
    pub is_using_alternate_typeface: bool,
    pub point_size: f32,
    pub line_number: i32,
    pub page_number: i32,
    pub vertex_index: i32,
    pub vertex_bl: Vertex,
    pub vertex_tl: Vertex,
    pub vertex_tr: Vertex,
    pub vertex_br: Vertex,
    pub top_left: V3,
    pub bottom_left: V3,
    pub top_right: V3,
    pub bottom_right: V3,
    pub origin: f32,
    pub x_advance: f32,
    pub ascender: f32,
    pub base_line: f32,
    pub descender: f32,
    pub adjusted_ascender: f32,
    pub adjusted_descender: f32,
    pub adjusted_horizontal_advance: f32,
    pub aspect_ratio: f32,
    pub scale: f32,
    pub color: Color32,
    pub underline_color: Color32,
    pub underline_vertex_index: i32,
    pub strikethrough_color: Color32,
    pub strikethrough_vertex_index: i32,
    pub highlight_color: Color32,
    pub highlight_state: HighlightState,
    pub style: i32,
    pub is_visible: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LineInfo {
    pub control_character_count: i32,
    pub character_count: i32,
    pub visible_character_count: i32,
    pub space_count: i32,
    pub visible_space_count: i32,
    pub word_count: i32,
    pub first_character_index: i32,
    pub first_visible_character_index: i32,
    pub last_character_index: i32,
    pub last_visible_character_index: i32,
    pub length: f32,
    pub line_height: f32,
    pub ascender: f32,
    pub baseline: f32,
    pub descender: f32,
    pub max_advance: f32,
    pub width: f32,
    pub margin_left: f32,
    pub margin_right: f32,
    pub alignment: i32,
    pub line_extents: Extents,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WordInfo {
    pub first_character_index: i32,
    pub last_character_index: i32,
    pub character_count: i32,
}

#[derive(Clone, Debug, Default)]
pub struct LinkInfo {
    pub hash_code: i32,
    pub link_id_first_character_index: i32,
    pub link_id_length: i32,
    pub link_text_first_character_index: i32,
    pub link_text_length: i32,
    pub link_id: Vec<u16>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PageInfo {
    pub first_character_index: i32,
    pub last_character_index: i32,
    pub ascender: f32,
    pub base_line: f32,
    pub descender: f32,
}

/// `TMP_MeshInfo`'s vertex streams; one per material reference.
#[derive(Clone, Debug, Default)]
pub struct MeshInfo {
    pub vertex_count: i32,
    pub vertices: Vec<V3>,
    pub uvs0: Vec<V4>,
    pub uvs2: Vec<V2>,
    pub colors32: Vec<Color32>,
}

impl MeshInfo {
    /// Sized as the original's arrays are (4 vertices a quad), zero-filled.
    pub fn with_quads(quads: usize) -> Self {
        let n = quads * 4;
        Self { vertex_count: 0, vertices: vec![V3::default(); n], uvs0: vec![V4::default(); n], uvs2: vec![V2::default(); n], colors32: vec![Color32::default(); n] }
    }

    pub fn resize_quads(&mut self, quads: usize) {
        let n = quads * 4;
        self.vertices.resize(n, V3::default());
        self.uvs0.resize(n, V4::default());
        self.uvs2.resize(n, V2::default());
        self.colors32.resize(n, Color32::default());
    }
}

/// The record arrays keep the original's lengths: the layout reads `lineInfo.Length` and friends.
#[derive(Clone, Debug)]
pub struct TextInfo {
    pub character_count: i32,
    pub space_count: i32,
    pub word_count: i32,
    pub link_count: i32,
    pub line_count: i32,
    pub page_count: i32,
    pub material_count: i32,
    pub character_info: Vec<CharacterInfo>,
    pub word_info: Vec<WordInfo>,
    pub link_info: Vec<LinkInfo>,
    pub line_info: Vec<LineInfo>,
    pub page_info: Vec<PageInfo>,
    pub mesh_info: Vec<MeshInfo>,
}

impl Default for TextInfo {
    /// port: TMP_TextInfo..ctor(TMP_Text)
    fn default() -> Self {
        Self {
            character_count: 0,
            space_count: 0,
            word_count: 0,
            link_count: 0,
            line_count: 0,
            page_count: 0,
            material_count: 1,
            character_info: vec![CharacterInfo::default(); 8],
            word_info: vec![WordInfo::default(); 4],
            link_info: Vec::new(),
            line_info: vec![LineInfo::default(); 2],
            page_info: vec![PageInfo::default(); 4],
            mesh_info: vec![MeshInfo::default()],
        }
    }
}

impl TextInfo {
    /// port: TMP_TextInfo.Clear
    pub fn clear(&mut self) {
        self.character_count = 0;
        self.space_count = 0;
        self.word_count = 0;
        self.link_count = 0;
        self.line_count = 0;
        self.page_count = 0;
        for mesh in &mut self.mesh_info {
            mesh.vertex_count = 0;
        }
    }
}
