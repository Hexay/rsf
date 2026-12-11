//! Melee hits → `PlayerAttack`, with the hit's local space the way vanilla's `HitInfo` carries it.

use rsf_net::Vector3;
use rsf_unity::unity::builtins::euler3 as euler;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Attack, PlayerAttack};

use crate::world::CachedEntity;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeleeHit {
    /// Hit entity net id; 0 = world/terrain.
    pub target: u64,
    /// Eye position (Unity world space).
    pub start: Vector3,
    /// Hit point.
    pub end: Vector3,
    /// World hit normal.
    pub normal: Vector3,
    /// StringPool id of the hit material (`gather::ids::WOOD`/`ROCK`, ...).
    pub material: u32,
}

fn p(v: &Vector3) -> Vec3 {
    v3(v.x, v.y, v.z)
}

fn n(v: Vec3) -> Vector3 {
    Vector3 {
        x: v.x,
        y: v.y,
        z: v.z,
    }
}

/// `transform.InverseTransformPoint` / `InverseTransformDirection` of `target` from its cached
/// pose (euler degrees). Gotcha: the cache has no scale, so a scaled entity's point is off by it.
pub fn to_local(target: &CachedEntity, point: &Vector3, normal: &Vector3) -> (Vector3, Vector3) {
    let q = euler(target.rot.x, target.rot.y, target.rot.z);
    (
        n(q.rotate_inv(p(point) - p(&target.pos))),
        n(q.rotate_inv(p(normal))),
    )
}

/// The `PlayerAttack` for `hit`; `target` is the hit entity's cached pose, `None` for the world
/// (local = world then, as nothing reads it without an entity).
pub fn player_attack(hit: &MeleeHit, target: Option<&CachedEntity>) -> PlayerAttack {
    let (local, local_normal) = match target {
        Some(t) => to_local(t, &hit.end, &hit.normal),
        None => (hit.end.clone(), hit.normal.clone()),
    };
    PlayerAttack {
        attack: Some(Box::new(Attack {
            point_start: hit.start.clone(),
            point_end: hit.end.clone(),
            hit_id: NetworkableId(hit.target),
            hit_position_world: hit.end.clone(),
            hit_position_local: local,
            hit_normal_world: hit.normal.clone(),
            hit_normal_local: local_normal,
            hit_material_id: hit.material,
            ..Default::default()
        })),
        projectile_id: 0,
    }
}
