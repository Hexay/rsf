//! Mesh assets decoded once each during a bake, by site.

use std::collections::HashMap;
use std::sync::Arc;

use super::walk::{Site, Sources};
use crate::mesh::TriMesh;

/// A broken mesh is remembered as `None`.
pub(super) struct MeshCache<'a> {
    pub index: &'a mut HashMap<Site, Option<u32>>,
    pub meshes: &'a mut Vec<Arc<TriMesh>>,
}

impl MeshCache<'_> {
    pub fn get(&mut self, sources: &Sources<'_>, site: Site) -> Option<u32> {
        if let Some(&i) = self.index.get(&site) {
            return i;
        }
        let mesh = sources
            .mesh(site)
            .ok()
            .and_then(|(v, i)| TriMesh::new(v, &i));
        let i = mesh.map(|m| {
            self.meshes.push(Arc::new(m));
            (self.meshes.len() - 1) as u32
        });
        self.index.insert(site, i);
        i
    }
}
