//! What the crosshair is on: the eye ray against rsf-physics (terrain, baked prefab colliders,
//! network entities' colliders) and, failing a collider, the network entity nearest the ray
//! (collectibles and dropped items whose colliders the bake may not hold).

use crate::net::entities::EntityFeed;
use crate::physics::Physics;
use crate::player::LocalPlayer;
use bevy::prelude::*;
use rsf_client::movement::look_dir;
use rsf_physics::layers::mask;
use rsf_physics::{ColliderRef, QueryFilter, Vec3 as UVec3, v3};

/// Longest reach anything aims at (melee max distances are under 3 m; use is 3 m).
pub const AIM_DISTANCE: f32 = 4.0;
/// `MaxDistance(3)` / `IsVisible(3)`: the server's guard on Pickup and RPC_OpenLoot.
pub const USE_DISTANCE: f32 = 3.0;
/// How far from the ray the fallback still takes an entity's origin.
const PICK_RADIUS: f32 = 0.6;

#[derive(Clone, Copy, Debug)]
pub struct AimHit {
    /// Network entity id; 0 for terrain and map prefabs.
    pub entity: u64,
    pub point: UVec3,
    pub normal: UVec3,
    pub distance: f32,
    pub layer: u8,
}

#[derive(Resource, Default)]
pub struct Aim {
    /// Unity space.
    pub eye: UVec3,
    pub dir: UVec3,
    pub hit: Option<AimHit>,
}

pub fn update_aim(
    physics: Option<Res<Physics>>,
    lp: Res<LocalPlayer>,
    feed: Res<EntityFeed>,
    mut aim: ResMut<Aim>,
) {
    let Some(body) = lp.body else {
        aim.hit = None;
        return;
    };
    let d = look_dir(lp.yaw, lp.pitch);
    aim.eye = body.feet + v3(0.0, lp.eye_height(), 0.0);
    aim.dir = v3(d.x, d.y, d.z);
    let ray = physics.and_then(|p| {
        p.world
            .raycast(aim.eye, aim.dir, AIM_DISTANCE, &QueryFilter::mask(mask::CLIENT_MELEE))
    });
    let collider_hit = ray.map(|h| AimHit {
        entity: match h.collider {
            ColliderRef::Dynamic(_) => h.owner,
            _ => 0,
        },
        point: h.point,
        normal: h.normal,
        distance: h.distance,
        layer: h.layer,
    });
    aim.hit = match collider_hit {
        Some(h) if h.entity != 0 => Some(h),
        other => nearest_on_ray(&feed, aim.eye, aim.dir, other.map_or(AIM_DISTANCE, |h| h.distance))
            .or(other),
    };
}

/// The non-player network entity whose origin lies closest to the ray, within [`PICK_RADIUS`]
/// of it and before `max`.
fn nearest_on_ray(feed: &EntityFeed, eye: UVec3, dir: UVec3, max: f32) -> Option<AimHit> {
    let own = feed.own;
    feed.cache
        .iter()
        .filter(|e| e.player.is_none() && Some(e.id) != own && e.parent == 0)
        .filter_map(|e| {
            let p = v3(e.pos.x, e.pos.y, e.pos.z);
            let along = (p - eye).dot(dir);
            let off = (p - (eye + dir * along)).length();
            (along > 0.0 && along <= max && off <= PICK_RADIUS).then_some((off, along, e.id, p))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, along, entity, p)| AimHit {
            entity,
            point: p,
            normal: -dir,
            distance: along,
            layer: 0,
        })
}
