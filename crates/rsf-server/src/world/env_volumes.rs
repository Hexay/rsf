//! `EnvironmentManager.Check` over the world's static EnvironmentVolumes (truth
//! `envvolumes.<size>.<seed>.json`): each volume's trigger collider on layer 18, in world space.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use bevy_ecs::prelude::*;
use rsf_physics::{Geom, Obb, Vec3, Volume, v3};

use crate::truth::env_volumes::{EnvVolume, EnvVolumes, VolumeCollider, env_volumes_file};

pub const UNDERGROUND: u32 = 1;

struct Placed {
    ty: u32,
    geom: Geom,
}

/// The parse per truth file. Not a resource: one added mid-run shifts archetype ids (`entity::net_cached`).
static LOADED: Mutex<Option<(PathBuf, Arc<Vec<Placed>>)>> = Mutex::new(None);

fn volumes(world: &World) -> Arc<Vec<Placed>> {
    let (Some(cfg), Some(w)) = (world.get_resource::<crate::config::ServerConfig>(), world.get_resource::<super::WorldInfo>()) else {
        return Arc::default();
    };
    let path = cfg.truth.join(env_volumes_file(w.size, w.seed));
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, v)) = loaded.as_ref().filter(|(p, _)| *p == path) {
        return v.clone();
    }
    let parsed = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| EnvVolumes::from_json(&t).map_err(|e| e.to_string()));
    let v = Arc::new(match parsed {
        Ok(p) => p.volumes.iter().filter_map(place).collect(),
        Err(e) => {
            tracing::warn!("env volumes: {}: {e} — none", path.display());
            Vec::new()
        }
    });
    *loaded = Some((path, v.clone()));
    v
}

/// A static scene volume's enabled collider in world space (`lossyScale` sizes it as PhysX does).
/// TODO(exact): convex MeshColliders (underwater lab and oilrig tubes) need their meshes; entity
/// volumes (`$entity`: cargo, subs) follow their entity (envvolumes.json).
fn place(v: &EnvVolume) -> Option<Placed> {
    let (VolumeCollider::Box { .. } | VolumeCollider::Sphere { .. } | VolumeCollider::Capsule { .. }, true) = v.collider.as_ref()? else { return None };
    if !v.active || v.entity.is_some() {
        return None;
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
