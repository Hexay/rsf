//! The player's client install, mapped once for the life of the process. The library, resolver
//! and catalog are leaked on purpose: they live until exit anyway, and `'static` borrows let
//! loader threads read the mmap'd bundles without owning or copying them.

use bevy::prelude::Resource;
use fidelity::drawlist::AssetKey;
use rsf_assets::catalog::{self, Catalog};
use rsf_assets::{AssetRef, Library, Resolver, SectionId, builtin, typed};
use std::io;
use std::path::Path;

#[derive(Resource, Clone, Copy)]
pub struct AssetDb {
    pub res: &'static Resolver<'static>,
    pub catalog: &'static Catalog<'static>,
    /// Unity's built-in meshes (Quad, Cube, Sphere, …); `None` when the install lacks the file.
    pub builtin: Option<&'static builtin::File>,
}

/// Where a mesh lives: a bundle object, or Unity's built-in resources by path id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MeshAt {
    Bundle(SectionId, i64),
    Builtin(i64),
}

impl AssetDb {
    /// Maps every bundle under `dir`, indexes it and builds the prefab catalog, leaking all three.
    pub fn open_leaked(dir: &Path) -> io::Result<Self> {
        let lib: &'static Library = Box::leak(Box::new(Library::open_dir(dir)?));
        let res: &'static Resolver<'static> = Box::leak(Box::new(Resolver::new(lib)));
        let catalog: &'static Catalog<'static> = Box::leak(Box::new(catalog::build(res)));
        let data = dir.parent().map(|p| p.join("RustClient_Data"));
        let builtin = data.and_then(|d| match builtin::File::open(&d) {
            Ok(f) => Some(&*Box::leak(Box::new(f))),
            Err(e) => {
                bevy::log::warn!("built-in meshes unavailable: {e}");
                None
            }
        });
        Ok(Self { res, catalog, builtin })
    }

    /// The mesh `r` (read from an object in `from`) names; `None` for null and unknown refs.
    pub fn mesh_at(&self, from: SectionId, r: AssetRef) -> io::Result<Option<MeshAt>> {
        if let Some(at) = self.res.resolve(from, r)? {
            return Ok(Some(MeshAt::Bundle(at.section, at.object.path_id)));
        }
        let id = self.res.builtin(from, r)?;
        Ok(id.filter(|_| self.builtin.is_some()).map(MeshAt::Builtin))
    }

    /// Runs `f` on the decoded mesh and its vertex buffer.
    pub fn with_mesh<R>(&self, at: MeshAt, f: impl FnOnce(&typed::Mesh<'_>, &[u8]) -> io::Result<R>) -> io::Result<R> {
        match at {
            MeshAt::Bundle(section, path_id) => {
                let object = self.res.object(section, path_id)?;
                let object = object.ok_or_else(|| io::Error::other(format!("object {path_id} vanished")))?;
                let m: typed::Mesh = self.res.section(section)?.typed(object).map_err(io::Error::other)?;
                let bytes = m.vertex_bytes(self.res.bundle(section))?;
                f(&m, &bytes)
            }
            MeshAt::Builtin(path_id) => {
                let file = self.builtin.ok_or_else(|| io::Error::other("no built-in resources"))?;
                let m = file.mesh(path_id)?;
                f(&m, m.vertex_data)
            }
        }
    }

    pub fn mesh_key(&self, at: MeshAt) -> AssetKey {
        match at {
            MeshAt::Bundle(section, path_id) => AssetKey { cab: self.res.name(section).to_string(), path_id },
            MeshAt::Builtin(path_id) => AssetKey { cab: builtin::NAME.to_string(), path_id },
        }
    }
}
