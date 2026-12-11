//! `EnvironmentManager.Check` over the world's static EnvironmentVolumes (truth
//! `envvolumes.<size>.<seed>.json`): each volume's trigger collider on layer 18, in world space.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use bevy_ecs::prelude::*;
use rsf_physics::{Geom, Obb, Vec3, Volume, v3};

use crate::truth::env_volumes::{EnvVolume, EnvVolumes, VolumeCollider, env_volumes_file};

pub const UNDERGROUND: u32 = 1;
/// `EnvironmentManager.Check`'s mask (262144).
const VOLUME_LAYER: u8 = 18;

struct Placed {
    ty: u32,
    geom: Geom,
}

/// The parse per truth file. Not a resource: one added mid-run shifts archetype ids (`entity::net_cached`).
/// Keyed by the physics world's static trigger count too: mesh volumes take their hulls from it.
static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);

/// (truth file, static trigger count, volumes)
type Loaded = (PathBuf, usize, Arc<Vec<Placed>>);

fn volumes(world: &World) -> Arc<Vec<Placed>> {
    let (Some(cfg), Some(w)) = (world.get_resource::<crate::config::ServerConfig>(), world.get_resource::<super::WorldInfo>()) else {
        return Arc::default();
    };
    let path = cfg.truth.join(env_volumes_file(w.size, w.seed));
    let phys = world.get_resource::<crate::physics::Physics>().map(|p| p.world.clone());
    let ntrig = phys.as_ref().map_or(0, |p| p.static_trigger_count());
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((.., v)) = loaded.as_ref().filter(|(p, n, _)| *p == path && *n == ntrig) {
        return v.clone();
    }
    let meshes = phys.as_deref().map(mesh_triggers).unwrap_or_default();
    let parsed = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| EnvVolumes::from_json(&t).map_err(|e| e.to_string()));
    let v = Arc::new(match parsed {
        Ok(p) => p.volumes.iter().filter_map(|v| place(v, &meshes)).collect(),
        Err(e) => {
            tracing::warn!("env volumes: {}: {e} — none", path.display());
            Vec::new()
        }
    });
    *loaded = Some((path, ntrig, v.clone()));
    v
}

/// The map's convex MeshCollider triggers on the volumes' layer (the bake's `.trig`), as placed.
fn mesh_triggers(p: &rsf_physics::PhysicsWorld) -> Vec<Geom> {
    (0..p.static_trigger_count() as u32)
        .filter_map(|i| p.trigger(rsf_physics::TriggerRef::Static(i)))
        .filter(|c| c.layer == VOLUME_LAYER && matches!(c.geom, Geom::Mesh { convex: true, .. }))
        .map(|c| c.geom)
        .collect()
}

/// A mesh volume's hull: the trigger placed at its transform (same scene pose, so within float noise).
fn mesh_at(meshes: &[Geom], at: Vec3) -> Option<Geom> {
    meshes.iter().find(|g| matches!(g, Geom::Mesh { position, .. } if (*position - at).length() < 1e-3)).cloned()
}

/// A static scene volume's enabled collider in world space (`lossyScale` sizes it as PhysX does).
/// Convex MeshColliders (underwater lab and oilrig tubes) are the physics world's trigger at their
/// pose. TODO(exact): entity volumes (`$entity`: cargo, subs) follow their entity (envvolumes.json).
fn place(v: &EnvVolume, meshes: &[Geom]) -> Option<Placed> {
    let (collider, true) = v.collider.as_ref()? else { return None };
    if !v.active || v.entity.is_some() {
        return None;
    }
    if let VolumeCollider::Mesh { convex: true, .. } = collider {
        let geom = mesh_at(meshes, v.position);
        if geom.is_none() {
            tracing::warn!("env volumes: {}: no convex trigger at its pose", v.path);
        }
        return geom.map(|geom| Placed { ty: v.env_type, geom });
    }
    let s = v3(v.scale.x.abs(), v.scale.y.abs(), v.scale.z.abs());
    let point = |c: Vec3| v.position + v.rotation.rotate(c.mul_elem(v.scale));
    let geom = match v.collider.as_ref()?.0 {
        VolumeCollider::Box { center, size } => Geom::Box(Obb { center: point(center), rotation: v.rotation, half: size.mul_elem(s) * 0.5 }),
        VolumeCollider::Sphere { center, radius } => Geom::Sphere { center: point(center), radius: radius * s.x.max(s.y).max(s.z) },
        VolumeCollider::Capsule { center, radius, height, direction } => {
            let k = [s.x, s.y, s.z];
            let d = usize::from(direction.min(2));
            let r = radius * (0..3).filter(|&i| i != d).map(|i| k[i]).fold(0.0, f32::max);
            let axis = v.rotation.rotate([v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)][d]);
            let h = (height * k[d] * 0.5 - r).max(0.0);
            let c = point(center);
            Geom::Capsule { a: c - axis * h, b: c + axis * h, radius: r, physx: None }
        }
        VolumeCollider::Mesh { .. } => return None,
    };
    Some(Placed { ty: v.env_type, geom })
}

/// port: EnvironmentManager.Check(OBB,EnvironmentType) — a volume of `ty` overlapping the box.
#[crate::probe::hit]
pub fn check_obb(world: &World, obb: Obb, ty: u32) -> bool {
    let b = Volume::Box(obb);
    volumes(world).iter().any(|v| v.ty & ty != 0 && v.geom.overlaps(&b))
}

/// port: EnvironmentManager.Check(Vector3,EnvironmentType,Single) — a volume of `ty` overlapping the
/// sphere (`HandleIgnoreCollision` leaves layer 18 alone).
#[crate::probe::hit]
pub fn check(world: &World, pos: Vec3, ty: u32, radius: f32) -> bool {
    let sphere = Volume::Sphere { center: pos, radius };
    volumes(world).iter().any(|v| v.ty & ty != 0 && v.geom.overlaps(&sphere))
}
