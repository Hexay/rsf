//! VertexHelper: the streams a graphic's mesh is built in. The two stream conversions stand for
//! CanvasRenderer's native calls: a MODEL mirrored from tools/uioracle/native/Icalls.Sprite.cs
//! (docs/client/UI-PORT.md § Native model).

use rsf_unity::mathf;

use crate::graphic::Color;

pub type Vec3 = [f32; 3];
pub type Vec4 = [f32; 4];

/// `Color32`: r, g, b, a.
pub type Color32 = [u8; 4];

/// port: Color32.op_Implicit — Mathf.Round is half to even, through double.
pub fn color32(c: Color) -> Color32 {
    c.map(|v| f64::from(mathf::clamp01(v) * 255.0).round_ties_even() as f32 as u8)
}

/// port: Mathf.Lerp — plain f32 (rsf_unity's is Mono-wide).
pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * mathf::clamp01(t)
}

const DEFAULT_NORMAL: Vec3 = [0.0, 0.0, -1.0];
const DEFAULT_TANGENT: Vec4 = [1.0, 0.0, 0.0, -1.0];

/// `UIVertex`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiVertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub tangent: Vec4,
    pub color: Color32,
    pub uv0: Vec4,
    pub uv1: Vec4,
    pub uv2: Vec4,
    pub uv3: Vec4,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VertexHelper {
    pub positions: Vec<Vec3>,
    pub colors: Vec<Color32>,
    pub uv0s: Vec<Vec4>,
    pub uv1s: Vec<Vec4>,
    pub uv2s: Vec<Vec4>,
    pub uv3s: Vec<Vec4>,
    pub normals: Vec<Vec3>,
    pub tangents: Vec<Vec4>,
    pub indices: Vec<i32>,
}

impl VertexHelper {
    /// port: VertexHelper.get_currentVertCount
    pub fn current_vert_count(&self) -> i32 {
        self.positions.len() as i32
    }

    /// port: VertexHelper.Clear
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// port: VertexHelper.PopulateUIVertex
    pub fn populate_ui_vertex(&self, i: usize) -> UiVertex {
        UiVertex {
            position: self.positions[i],
            color: self.colors[i],
            uv0: self.uv0s[i],
            uv1: self.uv1s[i],
            uv2: self.uv2s[i],
            uv3: self.uv3s[i],
            normal: self.normals[i],
            tangent: self.tangents[i],
        }
    }

    /// port: VertexHelper.SetUIVertex
    pub fn set_ui_vertex(&mut self, vertex: UiVertex, i: usize) {
        self.positions[i] = vertex.position;
        self.colors[i] = vertex.color;
        self.uv0s[i] = vertex.uv0;
        self.uv1s[i] = vertex.uv1;
        self.uv2s[i] = vertex.uv2;
        self.uv3s[i] = vertex.uv3;
        self.normals[i] = vertex.normal;
        self.tangents[i] = vertex.tangent;
    }

    /// port: VertexHelper.AddVert(UIVertex)
    /// port: VertexHelper.AddVert(Vector3,Color32,Vector4,Vector4,Vector4,Vector4,Vector3,Vector4)
    pub fn add_ui_vertex(&mut self, v: UiVertex) {
        self.positions.push(v.position);
        self.colors.push(v.color);
        self.uv0s.push(v.uv0);
        self.uv1s.push(v.uv1);
        self.uv2s.push(v.uv2);
        self.uv3s.push(v.uv3);
        self.normals.push(v.normal);
        self.tangents.push(v.tangent);
    }

    /// port: VertexHelper.AddVert(Vector3,Color32,Vector4)
    /// port: VertexHelper.AddVert(Vector3,Color32,Vector4,Vector4,Vector3,Vector4)
    pub fn add_vert(&mut self, position: Vec3, color: Color32, uv0: Vec4) {
        self.add_ui_vertex(UiVertex { position, color, uv0, normal: DEFAULT_NORMAL, tangent: DEFAULT_TANGENT, ..UiVertex::default() });
    }

    /// port: VertexHelper.AddTriangle
    pub fn add_triangle(&mut self, idx0: i32, idx1: i32, idx2: i32) {
        self.indices.extend([idx0, idx1, idx2]);
    }

    /// port: VertexHelper.GetUIVertexStream — the native half: one vertex per index.
    pub fn get_ui_vertex_stream(&self) -> Vec<UiVertex> {
        self.indices.iter().map(|&i| self.populate_ui_vertex(i as usize)).collect()
    }

    /// port: VertexHelper.AddUIVertexTriangleStream — the native half: each vertex appended, indices 0, 1, 2, ….
    pub fn add_ui_vertex_triangle_stream(&mut self, verts: &[UiVertex]) {
        for &v in verts {
            self.add_ui_vertex(v);
        }
        self.indices.extend(0..verts.len() as i32);
    }
}
