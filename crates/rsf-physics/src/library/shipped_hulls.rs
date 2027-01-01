//! The convex hulls the install ships already cooked (`Mesh.m_BakedConvexCollisionMesh`, PhysX's own stream): Unity loads
//! one in place of cooking the mesh.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use rsf_assets::serialized::CLASS_MESH;
use rsf_assets::{Library, Value};

use super::walk::Sources;
use crate::mesh::TriMesh;
use crate::mesh::bv4::mesh_hash;

/// Per `mesh_hash`, every distinct stream `install` ships for a mesh of that content; `None` among them: one that ships
/// none.
pub fn shipped_hulls(install: &Path) -> io::Result<HashMap<u64, Vec<Option<Vec<u8>>>>> {
    let lib = Library::open_dir(&install.join("Bundles"))?;
    let sources = Sources::parse_all(&lib, &[]);
    let hash = |site| sources.mesh(site).ok().and_then(|(v, i)| TriMesh::new(v, &i)).map(|m| mesh_hash(&m));
    let (mut out, mut bare) = (HashMap::<u64, Vec<Option<Vec<u8>>>>::new(), Vec::new());
    for site in sources.of_class(CLASS_MESH) {
        let Some((_, v)) = sources.read(site) else { continue };
        let Some(stream) = v.get("m_BakedConvexCollisionMesh").and_then(Value::as_bytes).filter(|b| !b.is_empty()) else {
            bare.push(site);
            continue;
        };
        let Some(streams) = hash(site).map(|h| out.entry(h).or_default()) else { continue };
        if !streams.iter().flatten().any(|s| s == stream) {
            streams.push(Some(stream.to_vec()));
        }
    }
    for site in bare {
        if let Some(streams) = hash(site).and_then(|h| out.get_mut(&h)).filter(|s| !s.contains(&None)) {
            streams.push(None);
        }
    }
    Ok(out)
}
