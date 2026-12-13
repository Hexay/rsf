//! The renderer-facing output of an instantiated prefab: what each CanvasRenderer holds after a frame, as an
//! ordered list. Engine-free; a renderer resolves `TextureRef` through `Prefab::handles` and uploads the
//! meshes. Contract and what is ours in it: the crate README § Draw list.

use rsf_ugui::{Color, GraphicSource, Kind, Material, Rect, Ui, VertexHelper};

use crate::model::Prefab;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureRef {
    /// `Graphic.s_WhiteTexture`
    White,
    /// `Prefab::handles.textures[i]`
    Texture(usize),
    /// `Prefab::handles.sprites[i]`: its texture, or the atlas it is packed into.
    Sprite(usize),
}

/// RectMask2D clipping as the renderer was handed it (`EnableRectClipping`): canvas space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    pub rect: Rect,
    pub softness: [f32; 2],
}

#[derive(Clone, Debug)]
pub struct Draw {
    pub node: usize,
    /// The node's graphic, as an index into its `Ui` components.
    pub component: usize,
    /// The nearest Canvas on or above the node.
    pub canvas: usize,
    /// The sorting order the draw sorts by: that of the nearest Canvas with `overrideSorting`, else the root's.
    pub sort_order: i32,
    /// `Transform.localToWorldMatrix` (column-major): mesh positions are local to the node.
    pub local_to_world: [f32; 16],
    pub mesh: VertexHelper,
    /// `CanvasRenderer.GetColor()`: multiplies the vertex colours.
    pub color: Color,
    pub texture: TextureRef,
    /// The graphic's own material or a stencil copy of it (Mask).
    pub material: Material,
    pub clip: Option<Clip>,
}

/// Every Canvas's sorting as the file holds it; call before `settle` cuts the fields.
pub fn canvas_sorting(prefab: &Prefab) -> Vec<(usize, bool, i32)> {
    let canvases = prefab.nodes.iter().enumerate().flat_map(|(n, node)| node.comps.iter().filter(|c| c.class == "Canvas").map(move |c| (n, c)));
    canvases.map(|(n, c)| (n, c.fields.get("m_OverrideSorting").and_then(serde_json::Value::as_i64).unwrap_or(0) != 0, c.fields.get("m_SortingOrder").and_then(serde_json::Value::as_i64).unwrap_or(0) as i32)).collect()
}

/// (overrideSorting, sortingOrder) of the Canvas on `node`.
fn sorting(prefab: &Prefab, node: usize) -> Option<(bool, i32)> {
    prefab.canvas_sorting.iter().find(|s| s.0 == node).map(|s| (s.1, s.2))
}

fn texture(source: &GraphicSource) -> TextureRef {
    match source {
        GraphicSource::Image(image) => image.active_sprite().map_or(TextureRef::White, |s| TextureRef::Sprite(s.id as usize)),
        GraphicSource::RawImage(raw) => raw.texture.map_or(TextureRef::White, |t| TextureRef::Texture(t.id as usize)),
    }
}

/// Every renderer that holds a mesh and is not culled, after the frames the caller ran: by sorting order,
/// then in hierarchy order (depth first), which is the order a canvas draws its graphics in.
pub fn draw_list(ui: &Ui, prefab: &Prefab) -> Vec<Draw> {
    let mut draws = Vec::new();
    let root_order = sorting(prefab, 0).map_or(0, |s| s.1);
    let mut stack = vec![(0, 0, root_order)];
    while let Some((node, mut canvas, mut sort_order)) = stack.pop() {
        if ui.nodes[node].components.iter().any(|c| matches!(c.kind, Kind::Canvas(_))) {
            canvas = node;
            if let Some((true, order)) = sorting(prefab, node) {
                sort_order = order;
            }
        }
        for (component, c) in ui.nodes[node].components.iter().enumerate() {
            let Kind::Graphic(g) = &c.kind else { continue };
            let Some(mesh) = g.rendered.mesh.clone().filter(|_| !ui.clip.is_culled(node)) else { continue };
            let clip = ui.clip.graphics.get(&node).and_then(|c| Some(Clip { rect: c.clip_rect?, softness: c.clip_softness }));
            let material = g.rendered.material.unwrap_or_default();
            draws.push(Draw { node, component, canvas, sort_order, local_to_world: ui.local_to_world_matrix(node), mesh, color: g.renderer_color, texture: texture(&g.source), material, clip });
        }
        stack.extend(ui.nodes[node].children.iter().rev().map(|&child| (child, canvas, sort_order)));
    }
    draws.sort_by_key(|d| d.sort_order);
    draws
}
