//! The loader's caches: each mesh, material and texture is named once, gets its asset handle at
//! once, and queues the job that produces the asset. Prefab walks run against this on one
//! thread; the jobs run anywhere (`jobs`).

use super::jobs::{MaterialReady, MeshJob, TextureJob};
use crate::assets::AssetDb;
use crate::material::{self, gpu::RustMaterial, gpu::rust_material};
use crate::terrain::binding::TerrainBinding;
use bevy::asset::{AssetHandleProvider, Handle};
use bevy::image::Image;
use bevy::mesh::Mesh;
use rsf_assets::anim::Clip;
use rsf_assets::typed::{self, Aabb};
use rsf_assets::{AssetRef, Located, SectionId};
use std::collections::HashMap;
use std::io;
use std::sync::Arc;

/// A Unity mesh: one handle per submesh, plus what bounds, `--tree` and skins use.
pub struct MeshEntry {
    pub submeshes: Vec<Handle<Mesh>>,
    pub name: String,
    pub aabb: Aabb,
    /// Unity's per-bone bind poses (row-major); empty unless loaded skinned.
    pub bind_poses: Vec<[f32; 16]>,
}

/// Handle reservation for the asset types the loader creates.
#[derive(Clone)]
pub struct Providers {
    pub meshes: AssetHandleProvider,
    pub images: AssetHandleProvider,
    pub materials: AssetHandleProvider,
}

/// Jobs queued since the last [`LoadState::take_jobs`].
#[derive(Default)]
pub struct Jobs {
    pub meshes: Vec<MeshJob>,
    pub textures: Vec<TextureJob>,
    pub materials: Vec<MaterialReady>,
}

pub struct LoadState {
    pub db: AssetDb,
    pub materials: material::Library,
    material_handles: HashMap<usize, Handle<RustMaterial>>,
    /// Keyed by object and skinned-ness: a skinned load carries joint attributes.
    meshes: HashMap<(SectionId, i64, bool), Option<Arc<MeshEntry>>>,
    clips: HashMap<(SectionId, i64), Option<Arc<Clip>>>,
    scripts: HashMap<(SectionId, i64), Option<Arc<str>>>,
    providers: Providers,
    white: Handle<Image>,
    terrain: TerrainBinding,
    /// `materials.textures` before this index already have a job.
    textures_queued: usize,
    /// Initial decode size cap; see `TextureJob::max_dim`.
    start_dim: u32,
    jobs: Jobs,
    /// `--perturb grey=<substr>`: materials whose lowercase name contains this render grey.
    pub grey: Option<String>,
    /// See `LoaderConfig::deferred`.
    pub deferred: bool,
}

impl LoadState {
    pub fn new(
        db: AssetDb,
        providers: Providers,
        white: Handle<Image>,
        terrain: TerrainBinding,
        start_dim: u32,
    ) -> Self {
        Self {
            db,
            materials: material::Library::new(providers.images.clone()),
            material_handles: HashMap::new(),
            meshes: HashMap::new(),
            clips: HashMap::new(),
            scripts: HashMap::new(),
            providers,
            white,
            terrain,
            textures_queued: 0,
            start_dim,
            jobs: Jobs::default(),
            grey: None,
            deferred: false,
        }
    }

    /// The mesh's entry, reserving its handles and queueing its conversion on first use.
    pub fn mesh(&mut self, at: Located<'static>, skinned: bool) -> io::Result<Arc<MeshEntry>> {
        let key = (at.section, at.object.path_id, skinned);
        if let Some(e) = self.meshes.get(&key) {
            return e
                .clone()
                .ok_or_else(|| io::Error::other("mesh failed before"));
        }
        let read = self
            .db
            .res
            .typed::<typed::Mesh>(at)
            .map_err(io::Error::other);
        let m = match read {
            Ok(m) => m,
            Err(e) => {
                self.meshes.insert(key, None);
                return Err(e);
            }
        };
        let handles: Vec<Handle<Mesh>> = m
            .submeshes
            .iter()
            .map(|_| self.providers.meshes.reserve_handle().typed::<Mesh>())
            .collect();
        self.jobs.meshes.push(MeshJob {
            section: at.section,
            path_id: at.object.path_id,
            handles: handles.clone(),
            skinned,
        });
        let e = Arc::new(MeshEntry {
            submeshes: handles,
            name: m.name.to_string(),
            aabb: m.local_aabb,
            bind_poses: if skinned { m.bind_poses } else { Vec::new() },
        });
        self.meshes.insert(key, Some(e.clone()));
        Ok(e)
    }

    /// An AnimationClip decoded for sampling, once per clip.
    pub fn clip(&mut self, at: Located<'static>) -> io::Result<Arc<Clip>> {
        let res = self.db.res;
        self.clips
            .entry((at.section, at.object.path_id))
            .or_insert_with(|| {
                let typed: typed::AnimationClip = res.typed(at).ok()?;
                Clip::from_typed(&typed).ok().map(Arc::new)
            })
            .clone()
            .ok_or_else(|| io::Error::other(format!("clip {} did not decode", at.object.path_id)))
    }

    /// The Bevy material for a renderer slot, mapping it (and naming its textures) on first use.
    pub fn material(&mut self, from: SectionId, r: AssetRef) -> Option<Handle<RustMaterial>> {
        let i = self.materials.material(self.db.res, from, r)?;
        if let Some(h) = self.material_handles.get(&i) {
            return Some(h.clone());
        }
        let entry = &self.materials.materials[i];
        let surface = &entry.surface;
        let textures = &self.materials.textures;
        let image = |t: usize| textures[t].handle.clone();
        let mut material = rust_material(surface, &image, &self.white, &self.terrain);
        if let Some(g) = &self.grey
            && entry.name.to_ascii_lowercase().contains(g.as_str())
        {
            crate::fidelity_mode::perturb::grey_out(&mut material, &self.white);
        }
        if self.deferred {
            material.base.opaque_render_method = bevy::material::OpaqueRendererMethod::Deferred;
        }
        let handle = self
            .providers
            .materials
            .reserve_handle()
            .typed::<RustMaterial>();
        let images = surface_images(surface)
            .into_iter()
            .map(|t| textures[t].handle.clone())
            .collect();
        self.jobs.materials.push(MaterialReady {
            handle: handle.clone(),
            material,
            images,
            info: Arc::new(material::MaterialInfo::of(entry)),
        });
        self.material_handles.insert(i, handle.clone());
        Some(handle)
    }

    /// A MonoBehaviour's script name, cached by script.
    pub fn script(&mut self, at: Located<'static>) -> Option<Arc<str>> {
        let res = self.db.res;
        let (_, script) =
            rsf_assets::behaviour::header(res.section(at.section).ok()?, at.object).ok()?;
        let s = res.resolve(at.section, script).ok()??;
        self.scripts
            .entry((s.section, s.object.path_id))
            .or_insert_with(|| {
                rsf_assets::behaviour::script_name(res, s)
                    .ok()
                    .map(Arc::from)
            })
            .clone()
    }

    /// Everything queued since the last call, with a decode job for each newly named texture.
    pub fn take_jobs(&mut self) -> Jobs {
        for tex in &self.materials.textures[self.textures_queued..] {
            self.jobs.textures.push(TextureJob {
                tex: tex.clone(),
                max_dim: self.start_dim,
            });
        }
        self.textures_queued = self.materials.textures.len();
        std::mem::take(&mut self.jobs)
    }
}

/// Every texture index a surface samples.
fn surface_images(s: &material::surface::Surface) -> Vec<usize> {
    let mut v = Vec::new();
    s.for_each_image(&mut |i| v.push(i));
    v.sort_unstable();
    v.dedup();
    v
}
