//! Loader side of the skinning pre-pass: a skinned mesh's submeshes packed on first use by a
//! translated draw. Kept for the session: every instance's buffers start from them.

use super::streams::{self, SkinStreams};
use crate::assets::{AssetDb, MeshAt};
use crate::mesh::channels::Channels;
use std::collections::HashMap;
use std::sync::Arc;

type Submeshes = Vec<Option<Arc<SkinStreams>>>;

#[derive(Default)]
pub struct SkinLoads(HashMap<MeshAt, Arc<Submeshes>>);

fn pack(db: AssetDb, at: MeshAt) -> Option<Submeshes> {
    let packed = db.with_mesh(at, |mesh, bytes| {
        let ch = Channels::read(mesh, bytes, true)?;
        let submesh = |sub| Some(Arc::new(streams::pack(&ch, ch.submesh(mesh, sub)?.0)?));
        Ok(mesh.submeshes.iter().map(submesh).collect())
    });
    packed.ok()
}

impl SkinLoads {
    /// None: the mesh has no joints or normals, or the submesh is not triangles.
    pub fn streams(&mut self, db: AssetDb, at: MeshAt, submesh: usize) -> Option<Arc<SkinStreams>> {
        let all = self.0.entry(at).or_insert_with(|| Arc::new(pack(db, at).unwrap_or_default()));
        all.get(submesh).cloned().flatten()
    }
}
