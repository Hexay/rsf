//! Mesh vertex cross-check: the typed layout + `.resS` resolution against the older
//! `Value`-driven `mesh::parse`, bitwise, plus a census of every attribute's format.

use rsf_assets::serialized::Object;
use rsf_assets::typed::{Attribute, Mesh, VertexFormat};
use rsf_assets::{Bundle, Section, mesh};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct VertexStats {
    pub meshes: u64,
    pub streamed: u64,
    /// `m_MeshCompression != 0`: fields verified, vertex comparison skipped.
    pub compressed: u64,
    pub mismatches: u64,
    pub first_mismatch: Option<String>,
    /// (attribute index, format, components) -> meshes.
    pub formats: BTreeMap<(usize, u8, usize), u64>,
}

impl VertexStats {
    pub fn merge(&mut self, o: VertexStats) {
        self.meshes += o.meshes;
        self.streamed += o.streamed;
        self.compressed += o.compressed;
        self.mismatches += o.mismatches;
        if self.first_mismatch.is_none() {
            self.first_mismatch = o.first_mismatch;
        }
        for (k, v) in o.formats {
            *self.formats.entry(k).or_default() += v;
        }
    }

    pub fn check(&mut self, bundle: &Bundle, s: &Section<'_>, o: &Object) {
        self.meshes += 1;
        if let Err(e) = self.compare(bundle, s, o) {
            self.mismatches += 1;
            self.first_mismatch
                .get_or_insert_with(|| format!("{} path {}: {e}", s.name, o.path_id));
        }
    }

    fn compare(&mut self, bundle: &Bundle, s: &Section<'_>, o: &Object) -> Result<(), String> {
        let m: Mesh<'_> = s.typed(o).map_err(|e| e.to_string())?;
        let v = s.read(o).map_err(|e| e.to_string())?;
        self.streamed += m.stream.is_streamed() as u64;
        let typed_bytes = m.vertex_bytes(bundle).map_err(|e| e.to_string())?;
        let generic_bytes = mesh::vertex_bytes(bundle, &v).map_err(|e| e.to_string())?;
        if *typed_bytes != *generic_bytes {
            return Err("vertex bytes differ".into());
        }
        let layout = m.layout().map_err(|e| e.to_string())?;
        let verts = layout.bind(&typed_bytes).map_err(|e| e.to_string())?;
        for (i, c) in m.channels.iter().enumerate() {
            if let Some(attr) = Attribute::from_index(i).filter(|a| layout.has(*a)) {
                *self
                    .formats
                    .entry((attr.index(), c.format, c.components()))
                    .or_default() += 1;
                let view = verts
                    .attribute(attr)
                    .ok_or("present attribute has no view")?;
                // Decode every component once so a bad stride or format would panic here.
                let sum: f64 = (0..view.len()).map(|n| view.f32::<4>(n)[0] as f64).sum();
                std::hint::black_box(sum);
            }
        }
        if m.mesh_compression != 0 {
            // mesh::parse refuses m_CompressedMesh; neither path decodes it yet.
            self.compressed += 1;
            return Ok(());
        }
        let old = mesh::parse(&v, &generic_bytes).map_err(|e| e.to_string())?;
        let attr3 = |a: Attribute, min: usize| -> Vec<[f32; 3]> {
            verts
                .attribute(a)
                .filter(|v| v.components() >= min)
                .map(|v| v.to_f32::<3>())
                .unwrap_or_default()
        };
        let uv: Vec<[f32; 2]> = verts
            .attribute(Attribute::TexCoord(0))
            .filter(|v| v.components() >= 2)
            .map(|v| v.to_f32::<2>())
            .unwrap_or_default();
        same("positions", &attr3(Attribute::Position, 3), &old.positions)?;
        same("normals", &attr3(Attribute::Normal, 3), &old.normals)?;
        same("uv0", &uv, &old.uvs)?;
        for sub in m.submeshes.iter().zip(&old.submeshes) {
            if sub.0.topology == 0 && m.submesh_indices(sub.0) != old.triangles(sub.1) {
                return Err("submesh indices differ".into());
            }
        }
        Ok(())
    }
}

fn same<const N: usize>(what: &str, a: &[[f32; N]], b: &[[f32; N]]) -> Result<(), String> {
    if a.len() != b.len() {
        return Err(format!("{what}: {} vs {} vertices", a.len(), b.len()));
    }
    let bits = |v: &[f32; N]| v.map(f32::to_bits);
    match a.iter().zip(b).position(|(x, y)| bits(x) != bits(y)) {
        Some(i) => Err(format!("{what}[{i}]: {:?} vs {:?}", a[i], b[i])),
        None => Ok(()),
    }
}

pub fn attribute_name(i: usize) -> String {
    match Attribute::from_index(i) {
        Some(Attribute::TexCoord(n)) => format!("UV{n}"),
        Some(a) => format!("{a:?}"),
        None => format!("attr{i}"),
    }
}

pub fn format_name(f: u8) -> String {
    VertexFormat::from_u8(f).map_or_else(|| format!("format{f}"), |v| format!("{v:?}"))
}
