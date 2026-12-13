//! Loader side of the skinning pre-pass: a skinned mesh's submeshes packed on first use by a
//! translated draw. Kept for the session: every instance's buffers start from them.

use super::streams::{self, SkinStreams};
use crate::mesh::channels::Channels;
use rsf_assets::typed;
use rsf_assets::{Located, Resolver, SectionId};
use std::collections::HashMap;
use std::sync::Arc;

type Submeshes = Vec<Option<Arc<SkinStreams>>>;

#[derive(Default)]
pub struct SkinLoads(HashMap<(SectionId, i64), Arc<Submeshes>>);

fn pack(res: &Resolver<'_>, at: Located<'_>) -> Option<Submeshes> {
    let mesh: typed::Mesh = res.typed(at).ok()?;
    let bytes = mesh.vertex_bytes(res.bundle(at.section)).ok()?;
    let ch = Channels::read(&mesh, &bytes, true).ok()?;
    let submesh = |sub| Some(Arc::new(streams::pack(&ch, ch.submesh(&mesh, sub)?.0)?));
    Some(mesh.submeshes.iter().map(submesh).collect())
}

impl SkinLoads {
    /// None: the mesh has no joints or normals, or the submesh is not triangles.
    pub fn streams(&mut self, res: &Resolver<'_>, at: Located<'_>, submesh: usize) -> Option<Arc<SkinStreams>> {
        let all = self.0.entry((at.section, at.object.path_id)).or_insert_with(|| Arc::new(pack(res, at).unwrap_or_default()));
        all.get(submesh).cloned().flatten()
    }
}
