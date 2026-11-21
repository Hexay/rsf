//! Unity's built-in meshes (Cube, Cylinder, …) from an install's `unity default resources`, which
//! prefabs reference as the external `Library/unity default resources`: a loose serialized file
//! without type trees, so `typed::Mesh` decodes it with the exact-consumption check as the guard.

use std::io;
use std::path::{Path, PathBuf};

use crate::serialized::CLASS_MESH;
use crate::typed::{Attribute, Cursor, Decode, Mesh};

/// The file's place in a server or client install's `*_Data` folder.
pub fn default_resources(data_dir: &Path) -> PathBuf {
    data_dir.join("Resources").join("unity default resources")
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuiltinMesh {
    pub path_id: i64,
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    /// Every submesh's triangle indices, `base_vertex` added.
    pub indices: Vec<u32>,
}

/// Every inline mesh of `unity default resources` (`data`); streamed ones are skipped.
pub fn meshes(data: &[u8]) -> io::Result<Vec<BuiltinMesh>> {
    let sf = crate::serialized::read(data)?;
    let mut out = Vec::new();
    for o in sf.objects.iter().filter(|o| o.class_id == CLASS_MESH) {
        let mut c = Cursor::new(data, o.start, o.start + o.size as usize)?;
        let m = Mesh::decode(&mut c)?;
        c.finish()?;
        if m.stream.is_streamed() {
            continue;
        }
        let layout = m.layout()?;
        let vertices = layout.bind(m.vertex_data)?;
        let positions = vertices
            .attribute(Attribute::Position)
            .ok_or_else(|| io::Error::other(format!("built-in mesh {:?} has no positions", m.name)))?
            .to_f32::<3>();
        let indices = m.submeshes.iter().flat_map(|s| m.submesh_indices(s)).collect();
        out.push(BuiltinMesh { path_id: o.path_id, name: m.name.to_string(), positions, indices });
    }
    Ok(out)
}
