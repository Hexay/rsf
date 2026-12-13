//! Install meshes in Unity space as the oracle's `Vertex` (missing channels: tangent +x, UVs 0,
//! colour white), one index list per submesh, cached per mesh.

use crate::assets::Res;
use crate::scene::Vertex;
use fidelity::drawlist::AssetKey;
use rsf_assets::{Located, Resolver};
use rsf_assets::typed::{self, Attribute};
use std::collections::HashMap;
use std::sync::Arc;

/// Unity `MeshTopology::Triangles`.
const TRIANGLES: i32 = 0;

pub struct MeshData {
    pub vertices: Vec<Vertex>,
    /// Per submesh; empty when it is not a triangle list.
    pub submeshes: Vec<Vec<u32>>,
}

#[derive(Default)]
pub struct Meshes(HashMap<AssetKey, Option<Arc<MeshData>>>);

impl Meshes {
    pub fn get(&mut self, res: &Resolver<'_>, key: &AssetKey) -> Option<Arc<MeshData>> {
        self.0
            .entry(key.clone())
            .or_insert_with(|| match load(res, key) {
                Ok(m) => Some(Arc::new(m)),
                Err(e) => {
                    eprintln!("reference: mesh {}:{}: {e}", key.cab, key.path_id);
                    None
                }
            })
            .clone()
    }
}

fn load(res: &Resolver<'_>, key: &AssetKey) -> Res<MeshData> {
    let id = res.cab(&key.cab).ok_or("section not in the install")?;
    let object = res.object(id, key.path_id)?.ok_or("object not found")?;
    load_at(res, Located { section: id, object })
}

pub fn load_at(res: &Resolver<'_>, at: Located<'_>) -> Res<MeshData> {
    let m: typed::Mesh = res.typed(at)?;
    let bytes = m.vertex_bytes(res.bundle(at.section))?;
    let layout = m.layout()?;
    let v = layout.bind(&bytes)?;
    let pos = v
        .attribute(Attribute::Position)
        .ok_or("no positions")?
        .to_f32::<3>();
    let n = pos.len();
    let ch3 = |a| v.attribute(a).map(|x| x.to_f32::<3>());
    let ch4 = |a| v.attribute(a).map(|x| x.to_f32::<4>());
    let normals = ch3(Attribute::Normal);
    let tangents = ch4(Attribute::Tangent);
    let colors = ch4(Attribute::Color);
    let uvs: Vec<Option<Vec<[f32; 2]>>> = (0..4)
        .map(|s| v.attribute(Attribute::TexCoord(s)).map(|x| x.to_f32::<2>()))
        .collect();
    let vertices = (0..n)
        .map(|i| Vertex {
            pos: pos[i],
            normal: normals.as_ref().map_or([0.0, 1.0, 0.0], |c| c[i]),
            tangent: tangents.as_ref().map_or([1.0, 0.0, 0.0, 1.0], |c| c[i]),
            uv: std::array::from_fn(|s| {
                uvs[s]
                    .as_ref()
                    .map_or([0.0; 4], |c| [c[i][0], c[i][1], 0.0, 0.0])
            }),
            color: colors.as_ref().map_or([1.0; 4], |c| c[i]),
        })
        .collect();
    let submeshes = m
        .submeshes
        .iter()
        .map(|sub| {
            if sub.topology != TRIANGLES {
                return Vec::new();
            }
            let mut idx = m.submesh_indices(sub);
            if idx.iter().any(|&i| i as usize >= n) {
                return Vec::new();
            }
            idx.truncate(idx.len() / 3 * 3);
            idx
        })
        .collect();
    Ok(MeshData {
        vertices,
        submeshes,
    })
}
