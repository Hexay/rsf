//! Facepunch.Flexbox's FlexGraphicTransform: an `IMeshModifier` that moves a graphic's vertices by a matrix
//! built from its fields and its parent's. `Matrix4x4`'s managed half (`Translate`, `*`, `MultiplyPoint`) is
//! here in f32; TRS and `Quaternion.Euler` are the player's (crates/rsf-unity). The inverse it takes is only
//! ever a translation's, which is that translation negated (ours: docs/client/UI-PORT.md § Native model).
//! Its TextMeshPro path (`ModifyTextMeshPro`, the mesh copy in `SetVerticesDirty`) needs `textInfo`: not here.

use rsf_physics::v3;
use rsf_unity::unity;

use crate::effects::MeshEffect;
use crate::tree::{CompId, Kind, NodeId, Ui};
use crate::vertex_helper::VertexHelper;

/// `m[r][c]` = `m{r}{c}`.
pub type Matrix = [[f32; 4]; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct GraphicTransform {
    pub origin: [f32; 2],
    pub translate: [f32; 2],
    pub scale: [f32; 2],
    pub rotate: f32,
}

impl Default for GraphicTransform {
    fn default() -> Self {
        Self { origin: [0.5, 0.5], translate: [0.0, 0.0], scale: [1.0, 1.0], rotate: 0.0 }
    }
}

/// port: Matrix4x4.Translate
fn translate(x: f32, y: f32) -> Matrix {
    [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
}

/// port: Matrix4x4.op_Multiply(Matrix4x4,Matrix4x4)
fn mul(lhs: &Matrix, rhs: &Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| lhs[r][0] * rhs[0][c] + lhs[r][1] * rhs[1][c] + lhs[r][2] * rhs[2][c] + lhs[r][3] * rhs[3][c]))
}

/// port: Matrix4x4.MultiplyPoint
fn multiply_point(m: &Matrix, point: [f32; 3]) -> [f32; 3] {
    let row = |r: usize| m[r][0] * point[0] + m[r][1] * point[1] + m[r][2] * point[2] + m[r][3];
    let mut result = [row(0), row(1), row(2)];
    let mut num = row(3);
    num = 1.0 / num;
    result[0] *= num;
    result[1] *= num;
    result[2] *= num;
    result
}

/// The loop of `FlexGraphicTransform.ModifyMesh(VertexHelper)`.
pub(crate) fn modify_mesh(matrix: &Matrix, vh: &mut VertexHelper) {
    for i in 0..vh.positions.len() {
        let mut vertex = vh.populate_ui_vertex(i);
        vertex.position = multiply_point(matrix, vertex.position);
        vh.set_ui_vertex(vertex, i);
    }
}

impl Ui {
    fn graphic_transform_on(&self, node: NodeId) -> Option<CompId> {
        self.components_where(node, |k| matches!(k, Kind::MeshEffect(MeshEffect::GraphicTransform(_)))).first().copied()
    }

    /// port: FlexGraphicTransform.get_transformationMatrix — `_parent` is the parent's as `UpdateParent` finds it.
    pub fn graphic_transformation_matrix(&self, node: NodeId) -> Option<Matrix> {
        let c = self.graphic_transform_on(node)?;
        let Kind::MeshEffect(MeshEffect::GraphicTransform(t)) = &self.comp(c).kind else { unreachable!() };
        let (pivot, rect) = (self.nodes[node].rt.pivot, self.rect(node));
        let vector = [(t.origin[0] - pivot[0]) * rect.width, (t.origin[1] - pivot[1]) * rect.height];
        let matrix4x = translate(vector[0], vector[1]);
        let matrix4x2 = unity::matrix::trs(v3(t.translate[0], t.translate[1], 0.0), unity::euler(v3(0.0, 0.0, t.rotate)), v3(t.scale[0], t.scale[1], 1.0));
        let inverse = translate(-vector[0], -vector[1]);
        let matrix4x3 = mul(&mul(&matrix4x, &matrix4x2), &inverse);
        match self.nodes[node].parent.and_then(|parent| self.graphic_transformation_matrix(parent)) {
            Some(parent) => Some(mul(&parent, &matrix4x3)),
            None => Some(matrix4x3),
        }
    }

    /// port: FlexGraphicTransform.SetVerticesDirty — also its OnEnable and OnDisable.
    pub fn graphic_transform_set_vertices_dirty(&mut self, c: CompId) {
        if let Some(graphic) = self.first_graphic_behaviour(c.node) {
            self.graphic_set_vertices_dirty(graphic);
        }
        for child in self.nodes[c.node].children.clone() {
            if let Some(component) = self.graphic_transform_on(child).filter(|&t| self.is_active_and_enabled(t)) {
                self.graphic_transform_set_vertices_dirty(component);
            }
        }
    }

    /// `GetComponent<Graphic>()` when it is one with a mesh here; a text ahead of it hides it.
    fn first_graphic_behaviour(&self, node: NodeId) -> Option<CompId> {
        let first = self.components_where(node, |k| matches!(k, Kind::Graphic(_) | Kind::Text(_))).first().copied()?;
        matches!(self.comp(first).kind, Kind::Graphic(_)).then_some(first)
    }
}
