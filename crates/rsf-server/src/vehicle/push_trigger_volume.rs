//! Which entities carry a `TriggerPlayerForce`, its fields and collider at the host's pose, and the players inside.
//! See [`super::push_trigger`].

use bevy_ecs::prelude::*;
use rsf_physics::{Geom, Obb, Quat, QueryFilter, Vec3, Volume};
use serde_json::Value;

use crate::deployable::ctx;
use crate::deployable::signs::sculpture_mesh;
use crate::entity::net_cached::net_cached;
use crate::entity::player::Player;
use crate::entity::trigger_frame::trigger_frame;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::unity as u;
use crate::physics::Physics;
use crate::truth::Prefabs;
use crate::truth::triggers::TriggerRecord;

const TYPE: &str = "TriggerPlayerForce";

/// The two skins with a `PlayerPush` child. Not in components.json (no entities); its fields are read off the install's
/// bundles: `rsf-assets-scan <Bundles> --behaviour TriggerPlayerForce`.
const HULLS: [&str; 2] = ["/hull_square.prefab", "/hull.triangle.prefab"];
const HULL_INTEREST_LAYERS: i32 = 133_120;
const HULL_PUSH_VELOCITY: f32 = 10.0;

/// Hosts that switch their trigger or change its `pushVelocity` themselves.
/// TODO(exact): `TravellingVendor.forcer`, `SingleUseMissionStorageContainer.playerForcer`.
const NOT_PORTED: [&str; 2] = ["TravellingVendor", "SingleUseMissionStorageContainer"];

/// A cull only: no trigger of a ported host reaches this far from its origin with a player's extent added.
const NEAR: f32 = 12.0;

/// One trigger at its host's pose.
#[derive(Debug, Clone)]
pub(super) struct PushTrigger {
    pub push_velocity: f32,
    pub push_down: bool,
    pub require_up_axis: bool,
    /// `transform.up`; the trigger's collider is on the same transform.
    pub up: Vec3,
    /// `triggerCollider.bounds.center`
    pub center: Vec3,
    interest_layers: i32,
    volumes: Vec<Volume>,
    /// A mesh collider, inside its box in `volumes`.
    mesh: Option<Geom>,
}

/// `transform.up`
pub(super) fn up(rotation: Quat) -> Vec3 {
    u::rotate(rotation, u::up())
}

#[derive(PartialEq)]
struct HostsKey;

fn is_hull(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    path.contains("/building boat/") && HULLS.iter().any(|h| path.ends_with(h))
}

fn all_hosts(world: &mut World) -> std::sync::Arc<Vec<(u64, Entity)>> {
    net_cached(world, HostsKey, |world| {
        let mut q = world.query::<(Entity, &Networkable)>();
        let Some(prefabs) = world.get_resource::<Prefabs>() else { return Vec::new() };
        let carries = |id: u32| {
            prefabs.get(id).is_some_and(|p| {
                is_hull(&p.path) || (p.components.of_type(TYPE).any(|r| r.active) && !NOT_PORTED.iter().any(|t| p.is(t)))
            })
        };
        let mut v: Vec<(u64, Entity)> = q.iter(world).filter(|(_, n)| carries(n.prefab_id)).map(|(e, n)| (n.id.0, e)).collect();
        v.sort_unstable();
        v
    })
}

/// Whether a host of ours, a carved stone too, stands where its trigger could reach `at`.
pub(super) fn host_near(world: &mut World, at: Vec3) -> bool {
    all_hosts(world).iter().any(|&(_, e)| crate::entity::bounds::position(world, e).is_some_and(|p| (p - at).length() <= NEAR))
}

/// The hosts worth a look, in net id order: occupied (`holding`) or near a player.
pub(super) fn hosts_due(world: &mut World, holding: &[Entity]) -> Vec<(u64, Entity)> {
    let all = all_hosts(world);
    if all.is_empty() {
        return Vec::new();
    }
    let players: Vec<Entity> = world.query_filtered::<Entity, With<Player>>().iter(world).collect();
    let near = |e: Entity| players.iter().any(|&p| super::push_trigger::distance(world, e, p).is_some_and(|d| d <= NEAR));
    all.iter().copied().filter(|&(_, e)| world.get_entity(e).is_ok() && (holding.contains(&e) || near(e))).collect()
}

pub(super) fn triggers(world: &World, host: Entity) -> Vec<PushTrigger> {
    let Some(info) = world.get::<Networkable>(host).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else { return Vec::new() };
    if is_hull(&info.path) {
        return hull(world, host).into_iter().collect();
    }
    let running = ctx::has(world, host, crate::base::flags::ON);
    let while_on = info.fields.vehicle.as_ref().map_or(&[][..], |v| &v.on_triggers[..]);
    // Gotcha: a trigger is known by its index here; a train's go on and off together
    let repels = |r: &TriggerRecord| super::hurt_volume::train_repels(world, host, info, &r.path).unwrap_or(true);
    let on = |r: &TriggerRecord| r.active && repels(r) && (running || !while_on.iter().any(|g| r.path.rsplit('/').next() == Some(g.as_str())));
    info.components.of_type(TYPE).filter(|r| on(r)).filter_map(|r| recorded(world, host, r)).collect()
}

/// A components.json record.
fn recorded(world: &World, host: Entity, r: &TriggerRecord) -> Option<PushTrigger> {
    let frame = trigger_frame(world, host);
    let push = sculpture_mesh::push(world, host);
    let volumes = match push {
        Some(p) => r.scaled_y(p.scale_y).world_volumes(&frame),
        None => r.world_volumes(&frame),
    };
    let center = match volumes.first()? {
        Volume::Box(b) => b.center,
        Volume::Sphere { center, .. } => *center,
        Volume::Capsule { a, b, .. } => (*a + *b) * 0.5,
    };
    let flag = |k: &str| r.raw.get(k).and_then(Value::as_bool);
    Some(PushTrigger {
        push_velocity: push.map_or(r.raw.get("pushVelocity")?.as_f64()? as f32, |p| p.velocity),
        push_down: flag("pushDown")?,
        require_up_axis: flag("requireUpAxis")?,
        up: up(frame.rot.mul_native(r.rotation.unwrap_or(Quat::IDENTITY))),
        center,
        interest_layers: r.interest_layers,
        volumes,
        mesh: None,
    })
}

/// A hull block's skin's `PlayerPush`: the skin's trigger under the deck, its other one stands on it.
fn hull(world: &World, block: Entity) -> Option<PushTrigger> {
    let (skin, ..) = *crate::building::skin::models(world, block)?.first()?;
    let (at, turned) = crate::entity::bounds::world_frame(world, block);
    let mut parts = Vec::new();
    world.get_resource::<Physics>()?.library.instantiate_triggers(skin, at, turned, Vec3::ONE, 0, &mut parts);
    let down = up(turned) * -1.0;
    let (geom, obb) = parts.into_iter().filter_map(|c| obb_of(&c.geom).map(|o| (c.geom, o))).find(|(_, o)| (o.center - at).dot(down) > 0.0)?;
    Some(PushTrigger {
        push_velocity: HULL_PUSH_VELOCITY,
        push_down: true,
        require_up_axis: false,
        up: up(obb.rotation),
        center: obb.center,
        interest_layers: HULL_INTEREST_LAYERS,
        volumes: vec![Volume::Box(obb)],
        mesh: matches!(geom, Geom::Mesh { .. }).then_some(geom),
    })
}

/// A collider as a box, a mesh as its bounds.
fn obb_of(g: &Geom) -> Option<Obb> {
    match g {
        Geom::Box(b) => Some(*b),
        Geom::Mesh { mesh, position, rotation, scale, .. } => {
            let b = mesh.local_bounds();
            let center = *position + rotation.rotate(((b.min + b.max) * 0.5).mul_elem(*scale));
            Some(Obb { center, rotation: *rotation, half: (b.max - b.min).mul_elem(*scale) * 0.5 })
        }
        _ => None,
    }
}

/// port: TriggerPlayerForce.InterestedInObject — the players whose server colliders overlap the trigger, in net id order.
/// TODO(exact): other entities on `interestLayers` (NPCs, animals), see `push_trigger::process_contents_fixed`.
#[crate::probe::hit]
pub(super) fn occupants(world: &World, host: Entity, t: &PushTrigger) -> Vec<Entity> {
    let phys = world.resource::<Physics>().clone();
    let mut refs = Vec::new();
    for v in &t.volumes {
        phys.world.trigger_overlap(v, &QueryFilter::mask(t.interest_layers), &mut refs);
    }
    if let Some(mesh) = &t.mesh {
        refs.retain(|r| {
            let rsf_physics::ColliderRef::Dynamic(h) = *r else { return false };
            phys.world.dynamic(h).is_some_and(|c| mesh.touches(&c.geom))
        });
    }
    let mut owners: Vec<u64> = refs.into_iter().filter_map(|r| phys.world.describe(r).map(|(_, o)| o)).collect();
    owners.sort_unstable();
    owners.dedup();
    let index = &world.resource::<NetIndex>().0;
    let found = owners.iter().filter_map(|o| index.get(&NetId(*o)).copied());
    let player = |e: Entity| world.get::<Player>(e).is_some() && !crate::npc::is(world, e) && super::hurt_volume::collider_on(world, e);
    found.filter(|&e| e != host && player(e)).collect()
}
