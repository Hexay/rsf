//! `VineSwingingTree` and its `VineLaunchPoint`s: their grid, the vines they spawn, what goes when one is felled.
//! State: [`Vines`], a field of `net_cached::Caches`.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};
use rustc_hash::FxHashMap;

use super::{VineState, is_vine, place, position};
use crate::base::flags::{self, RESERVED1};
use crate::deployable::ctx;
use crate::deployable::small::vine_port::{self as port, LaunchPoint, PointKey, SpawnVine, VineGrids, VinePoint, VineTreeState};
use crate::entity::invoke::Invoke;
use crate::entity::{NetId, NetIndex, NetworkDirty, bounds};
use crate::math::unity::transform::{Local, transform_point};
use crate::math::unity::{distance_v, scale_v};
use crate::physics::game_port::{self, TriggerInteraction};
use crate::truth::Prefabs;

/// The layer of a vine's collider.
const VINE_LAYER: i32 = 134_217_728;
const SIGHT_MASK: i32 = 1_084_293_377;

/// A launch point in the world.
#[derive(Debug, Clone)]
pub(super) struct Placed {
    pub point: LaunchPoint,
    /// `transform.TransformPoint(Vector3.forward * VineSpawnOffset)`
    hang: Vec3,
    arrivals: Vec<Vec3>,
    vine: String,
}

/// Every vine tree's and vine's server state by net id.
#[derive(Default)]
pub struct Vines {
    pub(super) grids: VineGrids,
    pub(super) points: FxHashMap<PointKey, Placed>,
    trees: FxHashMap<u64, VineTreeState>,
    pub(super) vines: FxHashMap<u64, VineState>,
    pub(super) stumps: FxHashMap<u64, super::stump::Stump>,
}

pub(super) fn vines(world: &World) -> &Vines {
    &world.resource::<NetIndex>().1.vines
}

pub(super) fn vines_mut(world: &mut World) -> &mut Vines {
    &mut world.resource_mut::<NetIndex>().into_inner().1.vines
}

pub(super) fn entity(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

/// port: VineMountable+VinePoint.Get
#[crate::probe::hit]
pub(super) fn get_point(world: &World, p: VinePoint) -> Option<LaunchPoint> {
    vines(world).points.get(&(p.tree, p.point_index)).map(|p| p.point)
}

/// port: VineMountable+VinePoint.Set
#[crate::probe::hit]
pub(super) fn point_ref((tree, point_index): PointKey) -> VinePoint {
    VinePoint { tree, point_index }
}

pub(super) fn is_tree(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "VineSwingingTree")
}

fn tree_float(world: &World, tree: Entity, field: &str) -> Option<f32> {
    let v = ctx::prefab(world, tree)?.io.as_ref()?.get(field)?.as_f64()?;
    Some(v as f32)
}

fn placed(world: &World, tree: Entity) -> Vec<Placed> {
    let Some(prefab) = ctx::prefab(world, tree) else { return Vec::new() };
    let id = ctx::net_id(world, tree);
    let mut root = crate::vehicle::ballista::pose::entity_chain(world, tree);
    if let (Some(scale), Some(l)) = (world.get::<bounds::EntityScale>(tree), root.last_mut()) {
        l.scale = scale.0;
    }
    let turn = bounds::world_frame(world, tree).1;
    let defs = world.resource::<Prefabs>().vines.of(prefab.id);
    let at = |local: Vec3| transform_point(&root, local);
    defs.iter()
        .zip(0i32..)
        .map(|(d, i)| {
            let mut chain = root.clone();
            chain.push(Local { position: d.position, rotation: d.rotation, scale: d.scale });
            Placed {
                point: LaunchPoint {
                    key: (id, i),
                    position: transform_point(&chain, Vec3::ZERO),
                    forward: turn.mul_native(d.rotation).rotate(FORWARD),
                    maximum_destination_range: d.maximum_destination_range,
                    minimum_destination_range: d.minimum_destination_range,
                    max_distance_height: d.max_distance_height,
                    min_distance_height: d.min_distance_height,
                    angle: d.angle,
                    vine_spawn_offset: d.vine_spawn_offset,
                    use_level_direction: d.use_level_direction,
                    has_died: false,
                },
                hang: transform_point(&chain, scale_v(FORWARD, d.vine_spawn_offset)),
                arrivals: d.arrivals.iter().map(|&a| at(a)).collect(),
                vine: d.vine.clone(),
            }
        })
        .collect()
}

pub(super) const FORWARD: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 1.0 };

/// port: VineSwingingTree.ServerInit, with `Load`'s `spawnedVines` for a restored one.
/// Gotcha: a boot's `RefreshVineState` under lockstep is `determinism::start_list`'s row; a running server's window
/// save had it run long before.
#[crate::probe::hit]
pub(super) fn server_init(world: &mut World, e: Entity) {
    if !is_tree(world, e) {
        return;
    }
    let mut points = placed(world, e);
    let id = ctx::net_id(world, e);
    let mut tree = VineTreeState { launch_points: points.iter().map(|p| p.point.key).collect(), ..Default::default() };
    if let Some(r) = world.get::<crate::entity::saved::Restored>(e) {
        port::tree_load(&mut tree, r.0.vine_tree.as_deref());
    }
    let v = vines_mut(world);
    let mut raw: Vec<LaunchPoint> = points.iter().map(|p| p.point).collect();
    let delay = port::tree_server_init(&mut raw, &mut v.grids);
    for p in points.drain(..) {
        v.points.insert(p.point.key, p);
    }
    v.trees.insert(id, tree);
    let loading = world.contains_resource::<crate::stability::LoadingSave>();
    if !loading || !(live_save(world) || crate::entity::invoke_lockstep::on_handler(world)) {
        crate::entity::invoke_lockstep::invoke_spawning(world, e, Invoke::Vine(super::VineTimer::Refresh), delay);
    }
}

/// The save was taken of a running server, whose state goes on (no `PostServerLoad`).
pub(super) fn live_save(world: &World) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save)
}

/// `RefreshVineState`'s run: ours never runs an invoke while the world loads.
pub(super) fn refresh(world: &mut World, tree: Entity) {
    let points = vines(world).trees.get(&ctx::net_id(world, tree)).map(|t| t.launch_points.clone()).unwrap_or_default();
    for key in points {
        spawn_if_possible(world, tree, key);
    }
}

fn receive_points(world: &World, tree: Entity, p: &LaunchPoint, points: &mut Vec<PointKey>) -> bool {
    let v = vines(world);
    let ignore = Some(ctx::net_id(world, tree));
    let sight = |a, b| game_port::line_of_sight_radius_unpadded(world, a, b, SIGHT_MASK, 0.25, ignore);
    port::get_receive_points(p, &v.grids, |k| v.points.get(&k).map(|p| p.point), sight, points)
}

/// `VineLaunchPoint.SpawnVineIfPossible`, decided by `vine_port::spawn_vine_if_possible`.
fn spawn_if_possible(world: &mut World, tree: Entity, key: PointKey) {
    let Some(mut at) = vines(world).points.get(&key).cloned() else { return };
    let existing = vines_mut(world).trees.get_mut(&key.0).and_then(|t| port::launch_point_spawned_vine(t, key.1));
    let existing = existing.filter(|&id| entity(world, id).is_some());
    let mut near = Vec::new();
    game_port::overlap_sphere(world, at.hang, 5.0, &mut near, VINE_LAYER, TriggerInteraction::Collide);
    let near: Vec<bool> = near
        .iter()
        .filter_map(|&c| world.resource::<crate::physics::Physics>().world.describe(c))
        .filter_map(|(_, owner)| entity(world, owner))
        .filter(|&e| is_vine(world, e))
        .map(|e| flags::has(world, e, RESERVED1))
        .collect();
    let (from, hang) = (at.point, at.hang);
    let decided = port::spawn_vine_if_possible(&mut at.point, existing, |out| receive_points(world, tree, &from, out), &near, hang);
    if let Some(p) = vines_mut(world).points.get_mut(&key) {
        p.point.has_died = false;
    }
    match decided {
        SpawnVine::Nothing => {}
        SpawnVine::Reinitialise { vine, points } => {
            let Some(e) = entity(world, vine) else { return };
            let anchor = vines(world).vines.get(&vine).map_or(Vec3::ZERO, |v| v.at.world_space_anchor_point);
            initialise(world, e, key, &points, anchor);
            world.entity_mut(e).insert(NetworkDirty);
        }
        SpawnVine::Create { at: hang, points } => {
            let anchor = spawn_pos(world, tree, &points);
            let vine = crate::events::spawn_with(world, &at.vine, hang.into(), |world, e| {
                let id = ctx::net_id(world, e);
                if let Some(t) = vines_mut(world).trees.get_mut(&key.0) {
                    port::set_spawned_vine(t, key.1, Some(id));
                }
                initialise(world, e, key, &points, anchor);
            });
            if let Some(e) = vine {
                world.entity_mut(e).insert(NetworkDirty);
            }
        }
    }
}

fn spawn_pos(world: &World, tree: Entity, points: &[PointKey]) -> Vec3 {
    let (pos, rot) = bounds::world_frame(world, tree);
    let to: Vec<Vec3> = points.iter().filter_map(|k| vines(world).points.get(k)).map(|p| p.point.position).collect();
    let field = |name| tree_float(world, tree, name).unwrap_or_default();
    port::get_vine_spawn_pos(&to, pos, rot.rotate(Vec3::UP), field("VineSpawnHeight"), field("VineSpawnRadius"))
}

/// port: VineMountable.Initialise
#[crate::probe::hit]
fn initialise(world: &mut World, vine: Entity, origin: PointKey, points: &[PointKey], anchor: Vec3) {
    let id = ctx::net_id(world, vine);
    let v = vines_mut(world);
    let first = points.first().and_then(|k| v.points.get(k)).map(|p| p.point.position);
    let s = &mut v.vines.entry(id).or_default().at;
    s.origin = point_ref(origin);
    s.current_location = s.origin;
    s.destinations = points.iter().copied().map(point_ref).collect();
    s.world_space_anchor_point = anchor;
    if let Some(to) = first {
        let at = position(world, vine);
        place(world, vine, at, super::level(super::toward(at, to)));
    }
}

/// port: VineLaunchPoint.FindVacantArrivalPoint
#[crate::probe::hit]
pub(super) fn find_vacant_arrival_point(world: &World, p: &LaunchPoint, vine: Entity) -> Option<Vec3> {
    let at = vines(world).points.get(&p.key)?;
    if !flags::has(world, vine, RESERVED1) {
        return Some(at.hang);
    }
    let near = crate::weapons::explosive::radius::vis_entities(world, p.position, 2.0, VINE_LAYER);
    let others: Vec<Vec3> = near.into_iter().filter(|&e| e != vine && is_vine(world, e)).map(|e| position(world, e)).collect();
    let from = position(world, vine);
    let with_y = |v: Vec3, y| Vec3 { y, ..v };
    let mut best: Option<(f32, Vec3)> = None;
    for &a in &at.arrivals {
        if others.iter().any(|&o| distance_v(a, with_y(o, a.y)) < 0.1) {
            continue;
        }
        let d = distance_v(with_y(from, a.y), a);
        if best.is_none_or(|b| d < b.0) {
            best = Some((d, a));
        }
    }
    best.map(|b| b.1)
}

/// port: VineSwingingTree.OnFallServer — its launch points go (`DoServerDestroy`).
/// TODO(exact): `StumpCollider` on until the tree is gone; the others go in `gather::tree::on_died`
#[crate::probe::hit]
pub fn on_fall_server(world: &mut World, tree: Entity) {
    let points = vines(world).trees.get(&ctx::net_id(world, tree)).map(|t| t.launch_points.clone()).unwrap_or_default();
    for key in points {
        let v = vines_mut(world);
        let Some(p) = v.points.get_mut(&key) else { continue };
        if port::launch_point_do_server_destroy(&mut p.point, &mut v.grids) {
            let at = p.point.position;
            super::notify_vines_launch_site_removed(world, key, at);
        }
    }
}

/// port: VineSwingingTree.DoServerDestroy
#[crate::probe::hit]
pub(super) fn do_server_destroy(world: &mut World, e: Entity) {
    if !is_tree(world, e) {
        return;
    }
    on_fall_server(world, e);
    let id = ctx::net_id(world, e);
    let v = vines_mut(world);
    if let Some(t) = v.trees.remove(&id) {
        t.launch_points.iter().for_each(|k| drop(v.points.remove(k)));
    }
    super::stump::leave(world, e);
}

/// port: VineLaunchPoint.OnVineKilled
#[crate::probe::hit]
pub(super) fn on_vine_killed(world: &mut World, origin: VinePoint) {
    if let Some(t) = vines_mut(world).trees.get_mut(&origin.tree) {
        port::set_spawned_vine(t, origin.point_index, None);
    }
}

/// port: VineSwingingTree.OnAttacked — after `TreeEntity`'s: a vine hanging here is sent to the attacker.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, tree: Entity, initiator: Option<Entity>) {
    let Some(player) = initiator.filter(|&p| is_tree(world, tree) && world.get::<crate::entity::player::Player>(p).is_some()) else {
        return;
    };
    let (at, id) = (position(world, tree), ctx::net_id(world, tree));
    let mut near = Vec::new();
    vines(world).grids.mountables.query(at.x, at.z, 10.0, &mut near);
    for vine in near {
        let Some(e) = entity(world, vine).filter(|&e| !flags::has(world, e, flags::ON)) else { continue };
        let here = vines(world).vines.get(&vine).and_then(|v| get_point(world, v.at.current_location));
        if here.is_some_and(|p| p.key.0 == id) && super::swing::attacked_by_player(world, e, player) {
            break;
        }
    }
}

pub(super) fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if let Some(t) = vines(world).trees.get(&ctx::net_id(world, e)).filter(|_| is_tree(world, e)) {
        msg.vine_tree = Some(Box::new(port::tree_save(t)));
    }
}

/// `Quaternion.LookRotation(forward, Vector3.up)`
pub(super) fn look(forward: Vec3) -> Quat {
    crate::math::unity::look_rotation(forward, Vec3::UP)
}
