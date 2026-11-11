//! Where an ore node's next `OreHotSpot` goes: cast onto the node's mesh along the attack ray, or
//! the sideways-turning random spot (`OreResourceEntity.SpawnBonusSpot*`).

use bevy_ecs::prelude::*;
use rsf_physics::math::unity::normalized_managed as normalized;
use rsf_physics::shape::Geom;
use rsf_physics::{QueryFilter, Vec3 as PVec3};

use super::ore::{OreState, pose, rotation};
use super::pins::SpawnPins;
use crate::entity::colliders::{EntityColliders, owner};
use crate::entity::tick_history::magnitude;
use crate::entity::{NetId, Networkable, spawn};
use crate::math::Vec3;
use crate::math::rot::{euler_angles, look_rotation};
use crate::physics::Physics;
use crate::rand;

const BONUS_SPOT: &str = "OreResourceEntity.SpawnBonusSpot";
use crate::truth::Prefabs;
use crate::truth::fields::ResourceFields;

/// `OreHotSpot.owner` (`OreOwner`).
#[derive(Component, Debug, Clone, Copy)]
pub struct HotspotOwner(pub Entity);

/// The node's own colliders hit by a ray (`ResourceMeshColliders[0].Raycast`, 15 m).
fn node_raycast(world: &World, e: Entity, origin: PVec3, dir: PVec3) -> Option<(PVec3, PVec3)> {
    let id = owner(world.get::<Networkable>(e)?.id);
    let phys = world.resource::<Physics>();
    let mut hits = Vec::new();
    phys.world
        .raycast_all(origin, dir, 15.0, &QueryFilter::mask(-1), &mut hits);
    hits.into_iter()
        .filter(|h| h.owner == id)
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
        .map(|h| (h.point, h.normal))
}

/// Where the next hotspot goes: computed, or the recording's pin (`gather::pins`): used for
/// the random spots, compared with for the ray-cast ones.
enum Spot {
    Cast(PVec3, PVec3),
    Random(Option<(PVec3, PVec3)>),
}

fn spawn_hotspot(world: &mut World, e: Entity, spot: Spot, f: &ResourceFields) -> Option<NetId> {
    let id = world
        .resource::<Prefabs>()
        .id_of(f.bonus_prefab.as_deref()?)?;
    let node = world.get::<Networkable>(e)?.id.0;
    let pinned = world.resource_mut::<SpawnPins>().take(node).map(|p| p.pose());
    let cast = |at: PVec3, normal: PVec3| (at.into(), euler_angles(look_rotation(normal, PVec3::UP)).into());
    let (at, rot): (Vec3, Vec3) = match (spot, pinned) {
        (Spot::Cast(at, n), pin) => {
            let (at, rot) = cast(at, n);
            let far = |p: &Vec3| magnitude(PVec3::from(*p) - PVec3::from(at)) > 0.01;
            if let Some((p, _)) = pin.filter(|(p, _)| far(p)) {
                tracing::debug!(target: "rsf_server::validate", "hotspot of {node}: cast {at:?}, recording {p:?}");
            }
            (at, rot)
        }
        (Spot::Random(_), Some(pin)) => pin,
        (Spot::Random(Some((at, n))), None) => cast(at, n),
        (Spot::Random(None), None) => return None,
    };
    let h = spawn::spawn_prefab(world, id, at, rot, Vec3::new(1.0, 1.0, 1.0))?;
    world.entity_mut(h).insert(HotspotOwner(e));
    world.get::<Networkable>(h).map(|n| n.id)
}

/// port: OreResourceEntity.SpawnBonusSpotOnRay — on the mesh where the ray meets it, else
/// `SpawnBonusSpot(lastNodeDir)`.
#[crate::probe::hit]
pub(super) fn spawn_bonus_spot_on_ray(
    world: &mut World,
    e: Entity,
    s: &mut OreState,
    (origin, dir): (PVec3, PVec3),
    f: &ResourceFields,
) -> Option<NetId> {
    f.bonus_prefab.as_ref()?;
    let dir = normalized(dir);
    match node_raycast(world, e, origin, dir) {
        Some((p, n)) => spawn_hotspot(world, e, Spot::Cast(p - dir * 0.025, n), f),
        None => spawn_bonus_spot(world, e, s, f),
    }
}

/// `ResourceMeshColliders[0].bounds.center`: the world AABB centre of the node's first mesh
/// collider at its current stage.
fn mesh_bounds_center(world: &World, e: Entity) -> Option<PVec3> {
    let phys = world.resource::<Physics>();
    world
        .get::<EntityColliders>(e)?
        .0
        .iter()
        .filter_map(|&h| phys.world.dynamic(h))
        .find(|c| matches!(c.geom, Geom::Mesh { .. }))
        .map(|c| c.geom.aabb().center())
}

/// port: OreResourceEntity.SpawnBonusSpot — the next spot turned sideways from the last
/// direction around the node (stage-dependent), cast onto the mesh toward its centre.
#[crate::probe::hit]
pub(super) fn spawn_bonus_spot(
    world: &mut World,
    e: Entity,
    s: &mut OreState,
    f: &ResourceFields,
) -> Option<NetId> {
    f.bonus_prefab.as_ref()?;
    let (pos, up) = pose(world, e);
    let rot = rotation(world, e);
    let world_center = mesh_bounds_center(world, e).unwrap_or(pos);
    // InverseTransformPoint: local units, so the decor scale divides out.
    let scale = crate::entity::bounds::scale_of(world, e);
    let local = rot.conjugate().rotate(world_center - pos);
    let center = rsf_physics::v3(local.x / scale.x, local.y / scale.y, local.z / scale.z);
    let start = if s.last_node_dir == PVec3::ZERO {
        let h = if f.height_offset != 0.0 {
            f.height_offset
        } else {
            0.5
        };
        let a = rand::range(world, BONUS_SPOT, 0.0, std::f32::consts::TAU);
        let dir = rot.rotate(rsf_physics::v3(a.cos(), 0.0, a.sin()));
        s.last_node_dir = dir;
        pos + up * (center.y + h) + normalized(dir) * 5.0
    } else {
        let side = s.last_node_dir.cross(PVec3::UP);
        let amount = rand::range(world, BONUS_SPOT, 0.25, 0.5) + s.stage as f32 * 0.25;
        let sign = if rand::range_int(world, BONUS_SPOT, 0, 2) == 0 { -1.0 } else { 1.0 };
        let lift = rand::range(world, BONUS_SPOT, 1.0, 1.5);
        s.last_node_dir = normalized(s.last_node_dir + side * (amount * sign));
        pos + rot.rotate(s.last_node_dir) * 2.0 + up * (center.y + lift)
    };
    s.bonuses_spawned += 1;
    let dir = normalized(world_center - start);
    let hit = node_raycast(world, e, start, dir).map(|(p, n)| (p - dir * 0.025, n));
    spawn_hotspot(world, e, Spot::Random(hit), f)
}
