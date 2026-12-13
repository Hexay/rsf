//! The heavy, independent halves of loading, safe to run on any thread: converting one Unity
//! mesh, decoding one texture. Each returns a [`Loaded`] message for the main thread.

use crate::assets::AssetDb;
use crate::material::TextureRef;
use crate::material::gpu::RustMaterial;
use crate::prefab::PrefabDef;
use crate::{mesh, texture};
use bevy::asset::Handle;
use bevy::image::Image;
use bevy::mesh::{Indices, Mesh};
use rsf_assets::serialized::{CLASS_CUBEMAP, CLASS_TEXTURE2D, CLASS_TEXTURE2DARRAY};
use rsf_assets::typed::{self, Texture2D};
use rsf_assets::upload::{self, max_skip};
use rsf_assets::{Located, SectionId};
use std::io;
use std::sync::Arc;

pub struct MeshJob {
    pub section: SectionId,
    pub path_id: i64,
    pub handles: Vec<Handle<Mesh>>,
    /// Drawn by a SkinnedMeshRenderer: convert with joint attributes.
    pub skinned: bool,
}

pub struct TextureJob {
    pub tex: TextureRef,
    /// Largest top-level dimension to decode; the levels above it are skipped (`u32::MAX`: all).
    pub max_dim: u32,
}

/// A material whose bind group is ready to be built once its images exist.
pub struct MaterialReady {
    pub handle: Handle<RustMaterial>,
    pub material: RustMaterial,
    /// Its images, so a replaced (re-streamed) image can re-prepare it.
    pub images: Vec<Handle<Image>>,
    pub info: std::sync::Arc<crate::material::MaterialInfo>,
    /// Set on the copy that static draws of a translated shader use.
    pub xlate: Option<std::sync::Arc<crate::mat_xlate::source::Source>>,
}

/// One decoded texture with what residency tracking needs.
pub struct ImageReady {
    pub tex: TextureRef,
    pub image: Image,
    pub bytes: u64,
    /// Top-level size of the full chain, and the number of levels left out.
    pub full: (u32, u32, u32),
    pub skip: u32,
    pub converted: bool,
}

pub enum Loaded {
    Prefab(Arc<PrefabDef>),
    PrefabMissing(String, String),
    Mesh {
        handles: Vec<Handle<Mesh>>,
        meshes: Vec<Option<Mesh>>,
    },
    Image(Box<ImageReady>),
    Material(Box<MaterialReady>),
    Failed(String),
}

fn located(db: AssetDb, section: SectionId, path_id: i64) -> io::Result<Located<'static>> {
    let object = db
        .res
        .object(section, path_id)?
        .ok_or_else(|| io::Error::other(format!("object {path_id} vanished")))?;
    Ok(Located { section, object })
}

/// Converts every submesh; a submesh that isn't drawable as triangles stays `None`.
pub fn run_mesh(db: AssetDb, job: MeshJob) -> Loaded {
    let convert = || -> io::Result<Vec<Option<Mesh>>> {
        let at = located(db, job.section, job.path_id)?;
        let m: typed::Mesh = db.res.typed(at).map_err(io::Error::other)?;
        let bytes = m.vertex_bytes(db.res.bundle(at.section))?;
        mesh::to_bevy(&m, &bytes, job.skinned)
    };
    match convert() {
        Ok(meshes) => Loaded::Mesh {
            handles: job.handles,
            meshes,
        },
        Err(e) => Loaded::Failed(format!("mesh {}: {e}", job.path_id)),
    }
}

/// Decodes a texture, leaving out the levels larger than `max_dim`.
pub fn run_texture(db: AssetDb, job: TextureJob) -> Loaded {
    let decode = || -> io::Result<ImageReady> {
        let at = located(db, job.tex.section, job.tex.path_id)?;
        let t: Texture2D = match at.object.class_id {
            CLASS_TEXTURE2D => db.res.typed(at).map_err(io::Error::other)?,
            CLASS_CUBEMAP => db.res.typed::<typed::Cubemap>(at).map_err(io::Error::other)?.texture,
            CLASS_TEXTURE2DARRAY => return array_image(db, at, &job),
            other => return Err(io::Error::other(format!("class {other}"))),
        };
        let (w, h, mips) = (t.width as u32, t.height as u32, t.mip_count.max(1) as u32);
        let skip = skip_for(w, h, mips, job.max_dim);
        let gpu = upload::texture2d_mips(&t, db.res.bundle(at.section), job.tex.role, skip)?;
        let skip = mips.saturating_sub(gpu.mips);
        Ok(ImageReady {
            bytes: gpu.data.len() as u64,
            converted: gpu.converted.is_some(),
            image: texture::to_image(gpu),
            tex: job.tex.clone(),
            full: (w, h, mips),
            skip,
        })
    };
    match decode() {
        Ok(r) => Loaded::Image(Box::new(r)),
        Err(e) => Loaded::Failed(format!("texture {}: {e}", job.tex.path_id)),
    }
}

/// A Texture2DArray whole (no level is left out: it is not streamed).
fn array_image(db: AssetDb, at: Located<'static>, job: &TextureJob) -> io::Result<ImageReady> {
    let a: typed::Texture2DArray = db.res.typed(at).map_err(io::Error::other)?;
    let gpu = upload::texture2d_array(&a, db.res.bundle(at.section))?;
    Ok(ImageReady {
        bytes: gpu.data.len() as u64,
        converted: gpu.converted.is_some(),
        full: (gpu.width, gpu.height, gpu.mips),
        image: texture::to_image(gpu),
        tex: job.tex.clone(),
        skip: 0,
    })
}

/// Levels to leave out so the top level is at most `max_dim` on its longer side.
pub fn skip_for(w: u32, h: u32, mips: u32, max_dim: u32) -> u32 {
    let mut skip = 0;
    while (w.max(h) >> skip) > max_dim.max(1) {
        skip += 1;
    }
    skip.min(max_skip(w, h, mips))
}

/// GPU bytes of a mesh: vertex buffer plus indices.
pub fn mesh_bytes(m: &Mesh) -> u64 {
    let indices = match m.indices() {
        Some(Indices::U16(v)) => v.len() * 2,
        Some(Indices::U32(v)) => v.len() * 4,
        None => 0,
    };
    (m.get_vertex_buffer_size() + indices) as u64
}

#[cfg(test)]
mod tests {
    use super::skip_for;

    #[test]
    fn skip_caps_the_top_level() {
        assert_eq!(skip_for(2048, 2048, 12, 256), 3);
        assert_eq!(skip_for(2048, 1024, 12, 256), 3);
        assert_eq!(skip_for(256, 256, 9, 256), 0);
        assert_eq!(skip_for(2048, 2048, 12, u32::MAX), 0);
        assert_eq!(skip_for(2048, 2048, 1, 256), 0, "no mips to drop");
    }
}
