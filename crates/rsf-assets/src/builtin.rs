//! Unity's built-in meshes (Cube, Cylinder, …) from an install's `unity default resources`, which
//! prefabs reference as the external `Library/unity default resources`: a loose serialized file
//! without type trees, so `typed::Mesh` decodes it with the exact-consumption check as the guard.

use std::io;
use std::path::{Path, PathBuf};

use crate::serialized::{CLASS_MESH, SerializedFile};
use crate::typed::{Attribute, Cursor, Decode, Mesh};

/// The external a prefab names the file by.
pub const EXTERNAL: &str = "library/unity default resources";
/// The file's name as a draw's source.
pub const NAME: &str = "unity default resources";

/// The file's place in a server or client install's `*_Data` folder.
pub fn default_resources(data_dir: &Path) -> PathBuf {
    data_dir.join("Resources").join("unity default resources")
}

/// `unity default resources` read whole, for whole meshes by path id.
pub struct File {
    data: Vec<u8>,
    sf: SerializedFile,
}

impl File {
    pub fn open(data_dir: &Path) -> io::Result<Self> {
        let path = default_resources(data_dir);
        let data = std::fs::read(&path).map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?;
        let sf = crate::serialized::read(&data)?;
        Ok(Self { data, sf })
    }

    /// The inline mesh at `path_id`: its vertex buffer is `vertex_data`.
    pub fn mesh(&self, path_id: i64) -> io::Result<Mesh<'_>> {
        let o = self.sf.objects.iter().find(|o| o.path_id == path_id && o.class_id == CLASS_MESH);
        let o = o.ok_or_else(|| io::Error::other(format!("no built-in mesh {path_id}")))?;
        let mut c = Cursor::new(&self.data, o.start, o.start + o.size as usize)?;
        let m = Mesh::decode(&mut c)?;
        c.finish()?;
        if m.stream.is_streamed() {
            return Err(io::Error::other(format!("built-in mesh {:?} is streamed", m.name)));
        }
        Ok(m)
    }

    pub fn mesh_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.sf.objects.iter().filter(|o| o.class_id == CLASS_MESH).map(|o| o.path_id)
    }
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

#[cfg(test)]
mod tests {
    use super::File;
    use crate::install;

    #[test]
    #[ignore = "needs the Rust client install"]
    fn client_primitives_decode() -> Result<(), Box<dyn std::error::Error>> {
        let Some(bundles) = install::client_bundles() else {
            eprintln!("skipped: no client install");
            return Ok(());
        };
        let file = File::open(&bundles.parent().ok_or("no parent")?.join("RustClient_Data"))?;
        let mut names = Vec::new();
        for id in file.mesh_ids() {
            let m = file.mesh(id)?;
            let layout = m.layout()?;
            assert!(layout.bind(m.vertex_data).is_ok(), "{}", m.name);
            names.push(format!("{}={id}", m.name));
        }
        eprintln!("{names:?}");
        for want in ["Quad", "Cube", "Sphere", "Plane", "Capsule", "Cylinder"] {
            assert!(names.iter().any(|n| n.starts_with(&format!("{want}="))), "{want} missing from {names:?}");
        }
        Ok(())
    }
}
