//! Per-object checks and the counters they feed.

use rsf_assets::serialized::{CLASS_MESH, Object};
use rsf_assets::{Bundle, Section, mesh};
use std::collections::BTreeMap;

/// One mesh in this many gets decoded and checked against its stored AABB.
const MESH_SAMPLE: usize = 20;

#[derive(Default)]
pub struct Stats {
    pub objects: BTreeMap<i32, u64>,
    pub failures: BTreeMap<i32, u64>,
    /// First error message seen per class.
    pub first_error: BTreeMap<i32, String>,
    pub meshes_checked: u64,
    pub meshes_streamed: u64,
    pub meshes_matched: u64,
}

impl Stats {
    pub fn merge(&mut self, other: &Stats) {
        for (k, v) in &other.objects {
            *self.objects.entry(*k).or_default() += v;
        }
        for (k, v) in &other.failures {
            *self.failures.entry(*k).or_default() += v;
        }
        for (k, v) in &other.first_error {
            self.first_error.entry(*k).or_insert_with(|| v.clone());
        }
        self.meshes_checked += other.meshes_checked;
        self.meshes_streamed += other.meshes_streamed;
        self.meshes_matched += other.meshes_matched;
    }

    pub fn total_objects(&self) -> u64 {
        self.objects.values().sum()
    }

    pub fn total_failures(&self) -> u64 {
        self.failures.values().sum()
    }

    /// Counts `o`; with `parse`, reads it through its type tree and samples mesh decodes.
    pub fn visit(
        &mut self,
        bundle: &Bundle,
        s: &Section<'_>,
        index: usize,
        o: &Object,
        parse: bool,
    ) {
        *self.objects.entry(o.class_id).or_default() += 1;
        if !parse {
            return;
        }
        match s.read(o) {
            Ok(v) if o.class_id == CLASS_MESH && index.is_multiple_of(MESH_SAMPLE) => {
                self.meshes_checked += 1;
                self.meshes_streamed += mesh::stream_ref(&v).is_some() as u64;
                self.meshes_matched += mesh_matches(bundle, &v) as u64;
            }
            Ok(_) => {}
            Err(e) => {
                *self.failures.entry(o.class_id).or_default() += 1;
                self.first_error
                    .entry(o.class_id)
                    .or_insert_with(|| format!("{} path {}: {e}", s.name, o.path_id));
            }
        }
    }
}

/// Decoded positions reproduce `m_LocalAABB`; a wrong `.resS` offset decodes to garbage.
fn mesh_matches(bundle: &Bundle, v: &rsf_assets::Value<'_>) -> bool {
    let Ok(bytes) = mesh::vertex_bytes(bundle, v) else {
        return false;
    };
    let Ok(m) = mesh::parse(v, &bytes) else {
        return false;
    };
    let Some((centre, extent)) = m.bounds() else {
        return m.positions.is_empty();
    };
    (0..3).all(|a| {
        // Loose enough for f16/snorm positions; garbage misses by orders of magnitude.
        let tol = 0.02 * m.extent[a].abs().max(m.centre[a].abs()).max(0.05);
        (centre[a] - m.centre[a]).abs() <= tol && (extent[a] - m.extent[a]).abs() <= tol
    })
}
