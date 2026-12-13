//! Main-thread side of loading: moves finished meshes, images and materials into Bevy's asset
//! storages (a byte budget per frame, so a burst of finished jobs doesn't stall one frame) and
//! keeps the prefab definitions that spawning waits on.

use super::jobs::{Loaded, mesh_bytes};
use super::{LoaderLink, Request};
use crate::material::MaterialInfos;
use crate::material::gpu::RustMaterial;
use crate::prefab::PrefabDef;
use crate::spawn::SpawnOptions;
use crate::stream::Residency;
use crate::terrain::binding::TerrainBinding;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// Decoded bytes moved into `Assets` per frame.
const FRAME_BUDGET: u64 = 96 << 20;

/// Prefab definitions by path: requested once, then loaded or failed.
#[derive(Resource, Default)]
pub struct PrefabDefs {
    defs: HashMap<String, Option<Result<Arc<PrefabDef>, String>>>,
}

impl PrefabDefs {
    /// The definition if it has arrived; requests it from the loader on first ask.
    pub fn get_or_request(
        &mut self,
        path: &str,
        link: &LoaderLink,
    ) -> Option<Result<Arc<PrefabDef>, String>> {
        match self.defs.get(path) {
            Some(d) => d.clone(),
            None => {
                self.defs.insert(path.to_string(), None);
                link.request(Request::Prefab(path.to_string()));
                None
            }
        }
    }

    pub fn get(&self, path: &str) -> Option<&Arc<PrefabDef>> {
        self.defs.get(path)?.as_ref()?.as_ref().ok()
    }
}

#[derive(Resource, Default)]
pub struct LoadStats {
    pub prefabs: usize,
    pub meshes: usize,
    pub mesh_bytes: u64,
    pub images: usize,
    pub converted: usize,
    pub failures: usize,
}

/// The asset storages loading fills.
#[derive(SystemParam)]
pub struct Stores<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    images: ResMut<'w, Assets<Image>>,
    materials: ResMut<'w, Assets<RustMaterial>>,
    infos: ResMut<'w, MaterialInfos>,
    twins: ResMut<'w, crate::mat_xlate::Twins>,
    terrain: Res<'w, TerrainBinding>,
}

pub fn receive_loaded_assets(
    link: Res<LoaderLink>,
    opts: Res<SpawnOptions>,
    mut defs: ResMut<PrefabDefs>,
    mut stats: ResMut<LoadStats>,
    mut residency: ResMut<Residency>,
    stores: Stores,
) {
    let Stores {
        mut meshes,
        mut images,
        mut materials,
        mut infos,
        mut twins,
        terrain,
    } = stores;
    let strip_colors = opts.placeholder && !opts.vertex_colors;
    let mut moved = 0u64;
    while moved < FRAME_BUDGET {
        let Ok(msg) = link.rx.try_recv() else {
            break;
        };
        match msg {
            Loaded::Prefab(def) => {
                stats.prefabs += 1;
                for w in &def.warnings {
                    warn!("{}: {w}", def.path);
                }
                defs.defs.insert(def.path.clone(), Some(Ok(def)));
            }
            Loaded::PrefabMissing(path, why) => {
                warn!("prefab {path}: {why}");
                defs.defs.insert(path, Some(Err(why)));
            }
            Loaded::Mesh { handles, meshes: m } => {
                for (h, mesh) in handles.iter().zip(m) {
                    let Some(mut mesh) = mesh else { continue };
                    if strip_colors {
                        mesh.remove_attribute(Mesh::ATTRIBUTE_COLOR);
                    }
                    let b = mesh_bytes(&mesh);
                    moved += b;
                    stats.mesh_bytes += b;
                    stats.meshes += 1;
                    _ = meshes.insert(h, mesh);
                }
            }
            Loaded::Image(r) => {
                moved += r.bytes;
                stats.images += 1;
                stats.converted += r.converted as usize;
                let replaced = residency.on_image(&r);
                _ = images.insert(&r.tex.handle, r.image);
                if replaced {
                    // Bind groups keep the old texture view until their material changes.
                    for m in residency.users(r.tex.handle.id()) {
                        if let Some(m) = materials.get_mut(&m) {
                            m.into_inner();
                        }
                    }
                }
            }
            Loaded::Material(m) => {
                residency.add_users(&m.images, &m.handle);
                let mut material = m.material;
                // The loader's binding copy predates the terrain arrays (terrain::binding).
                terrain.bind(&mut material.extension);
                infos.0.insert(m.handle.id(), m.info);
                if let Some(source) = &m.xlate {
                    twins.0.insert(source.key(), (m.handle.clone(), crate::mat_xlate::drawn_flag(source)));
                }
                _ = materials.insert(&m.handle, material);
            }
            Loaded::Failed(e) => {
                stats.failures += 1;
                warn!("{e}");
            }
        }
    }
}
