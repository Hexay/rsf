//! Body life: a launch (`launch`, `settle`) or a saved body (`adopt_saved`) joins the
//! scene at the next step as its `kinds` body; poses go back into `Transform`.

use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;
use rsf_physics::quat;
use rsf_physx::statics::StaticActor;

use super::kinds::{self, Kind};
use super::{PhysxBody, Scene};
use crate::entity::Transform;
use crate::entity::bounds::rotation_of;
use crate::entity::net_cached::with_query;
use crate::entity::saved::Restored;
use crate::entity::world_item::WorldItem;
use crate::item_physics::ItemBody;
use crate::item_physics::gib::GibPiece;
use crate::item_physics::net_position::{self, PositionTick};
use crate::math::unity::euler_angles;

/// A launch (`item_physics::launch_spinning`, `settle`) in PhysX mode: the body joins at the next step.
pub fn launch_spinning(world: &mut World, e: Entity, v: rsf_physics::Vec3, w: rsf_physics::Vec3) {
    world.entity_mut(e).insert(PhysxBody::Pending { v: [v.x, v.y, v.z], w: [w.x, w.y, w.z], asleep: false });
    crate::item_physics::valid_position::start(world, e);
}

/// A spawn group's spawn that is a free Rigidbody in vanilla (a hackable crate, an item pickup) falls from its
/// spawn point: it joins at the next step at rest.
pub fn spawned(world: &mut World, e: Entity) {
    if !super::takes(world, e) || world.get::<PhysxBody>(e).is_some() || world.get::<ItemBody>(e).is_some() {
        return;
    }
    launch_spinning(world, e, rsf_physics::Vec3::ZERO, rsf_physics::Vec3::ZERO);
    if world.get::<PositionTick>(e).is_none() {
        net_position::start_synced(world, e);
    }
}

fn is_root(world: &World, e: Entity) -> bool {
    world.get::<Restored>(e).and_then(|r| r.0.parent.as_ref()).is_none_or(|p| p.uid.0 == 0)
}

/// Saved bodies (no launch) inside loaded cells join awake where they lie, as vanilla's Rigidbodies
/// are at load (det-q-mount's backpacks 4659/4661 settle f0..f14); in a replay, as vanilla held them at
/// the start save (`saved`).
/// A replay's recorded track of one becomes its reference.
pub fn adopt_saved(world: &mut World) {
    let found = saved_candidates(world, false).into_iter().map(|(e, _)| e).collect();
    for e in super::census::in_query_order::<&'static Transform, Bodiless>(world, found) {
        let uid = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
        let body = match super::saved::restore(world, e, uid) {
            Some(r) => PhysxBody::Pending { v: r.v, w: r.w, asleep: r.asleep },
            None => PhysxBody::Pending { v: [0.0; 3], w: [0.0; 3], asleep: false },
        };
        world.entity_mut(e).insert(body);
        crate::item_physics::valid_position::start(world, e);
        super::reference::adopt_track(world, e);
        if world.get::<PositionTick>(e).is_none() {
            net_position::start_with(world, e, net_position::RATE, false);
        }
    }
}

/// At the scene's first step: every saved body joins, its cells loaded, since vanilla's are all awake at load.
pub fn adopt_saved_at_load(world: &mut World) {
    tick_launched_corpses(world);
    super::boat::adopt_loaded(world);
    let points: Vec<(f32, f32)> = saved_candidates(world, true).into_iter().map(|(_, p)| (p.x, p.z)).collect();
    super::cells::load_around_points(world, points);
    adopt_saved(world);
}

/// The `syncPosition` tick of the corpses `velocity::loaded_corpse` launched.
fn tick_launched_corpses(world: &mut World) {
    let mut q = world.query_filtered::<(Entity, &PhysxBody), Without<PositionTick>>();
    let launched: Vec<Entity> = q.iter(world).filter(|(_, b)| matches!(b, PhysxBody::Pending { .. })).map(|(e, _)| e).collect();
    for e in launched {
        if matches!(kinds::kind(world, e), Some(Kind::Corpse(_))) {
            net_position::start_with(world, e, net_position::RATE, false);
        }
    }
}

type Bodiless = (Without<PhysxBody>, Without<ItemBody>);

/// In no order. `everywhere`: also those in cells not loaded.
fn saved_candidates(world: &mut World, everywhere: bool) -> Vec<(Entity, rsf_physics::Vec3)> {
    let mut some: Vec<Entity> = super::census::droppable(world);
    some.extend(with_query::<Entity, (Or<(With<WorldItem>, With<GibPiece>)>, Bodiless), _>(world, |q, w| q.iter(w).collect::<Vec<_>>()));
    let placed: Vec<(Entity, rsf_physics::Vec3)> =
        with_query::<&Transform, Bodiless, _>(world, |q, w| some.into_iter().filter_map(|e| Some((e, q.get(w, e).ok()?.position.into()))).collect());
    let Some(s) = world.get_non_send::<Scene>() else { return Vec::new() };
    placed.into_iter().filter(|&(e, p)| (everywhere || s.cells.is_loaded(p)) && kinds::kind(world, e).is_some() && is_root(world, e)).collect()
}

/// A body waiting to join: entity, its kind, velocity, angular velocity, asleep, position, rotation.
type Pending = (Entity, Kind, [f32; 3], [f32; 3], bool, [f32; 3], rsf_physics::Quat);

fn add(s: &mut Scene, (_, kind, v, w, asleep, p, r): Pending, carried: Vec<StaticActor>, rid: Option<u32>) -> Result<u32, String> {
    let built = kinds::build(s, kind, carried, (p, [r.x, r.y, r.z, r.w]), v, w)?;
    super::ids::force(&mut s.world, rid);
    let id = s.world.add_dynamic_synced([p[0], p[1], p[2], r.x, r.y, r.z, r.w], &built.shapes(), &built.body, &built.sync)?;
    let com = (built.body.compute_mass == 2).then(|| [built.body.com_pose[0], built.body.com_pose[1], built.body.com_pose[2]]);
    for &(index, pose) in &built.moved {
        s.world.move_shape(id, index, pose, com);
    }
    for &index in &built.detached {
        s.world.detach_shape(id, index);
    }
    if !built.off.is_empty() {
        s.world.switch_shapes(id, &built.off, false, com, built.body.compute_mass == 0);
    }
    for &mass in &built.masses {
        s.world.unity_set_mass_about(id, mass, com.unwrap_or_default());
    }
    if built.lock != 0 {
        s.world.set_lock_flags(id, built.lock);
    }
    if built.reports {
        s.world.set_reports(id);
    }
    if asleep {
        s.world.sleep(id);
    }
    Ok(id)
}

/// A pending body: entity, velocity, angular velocity, asleep, position.
pub(super) type Waiting = (Entity, [f32; 3], [f32; 3], bool, [f32; 3]);

pub(super) fn waiting(world: &mut World) -> Vec<Waiting> {
    let mut q = world.query::<(Entity, &PhysxBody, &Transform)>();
    q.iter(world)
        .filter_map(|(e, b, t)| match *b {
            PhysxBody::Pending { v, w, asleep } => Some((e, v, w, asleep, [t.position.x, t.position.y, t.position.z])),
            _ => None,
        })
        .collect()
}

/// Whether vanilla makes `e`'s Rigidbody as it spawns; the others' is their prefab's.
pub(super) fn made_at_spawn(world: &World, e: Entity) -> bool {
    matches!(kinds::kind(world, e), Some(Kind::Item(_) | Kind::Corpse(_)))
}

/// Vanilla's bodies enter the scene as their entities spawn: a save's in load order, later ones by net id. PhysX
/// solves the islands in that order, four contacts at a time, so it decides last bits (docs/server/PHYSX.md).
fn sort_by_spawn(world: &mut World, waiting: &mut [Waiting]) {
    let mut rank = EntityHashMap::<usize>::default();
    if world.get_non_send::<Scene>().is_some_and(|s| !s.cells.synced) {
        rank.extend(crate::vehicle::attached_modules::load_order(world).into_iter().enumerate().map(|(i, e)| (e, i)));
    }
    waiting.sort_by_cached_key(|w| {
        let loaded = rank.get(&w.0).copied().unwrap_or(usize::MAX);
        (loaded, world.get::<crate::entity::Networkable>(w.0).map_or(0, |n| n.id.0))
    });
}

/// Pending bodies join the scene for the step ending at `now` (a launch at its step: `grid`).
pub fn add_pending(world: &mut World, now: f32) {
    let ours = super::grid::index(now);
    let live_awake = world.query::<&PhysxBody>().iter(world).any(|b| matches!(b, PhysxBody::Live { asleep: false, .. }));
    let mut waiting = waiting(world);
    sort_by_spawn(world, &mut waiting);
    for w in waiting {
        let moving = live_awake || super::grid::waiting(world);
        if !w.3 && kinds::kind(world, w.0).is_some() && !super::grid::due(world, w.0, ours, moving) {
            continue;
        }
        join(world, w);
    }
}

/// `e` enters the scene now.
pub(super) fn join(world: &mut World, (e, v, w, asleep, p): Waiting) {
    let Some(kind) = kinds::kind(world, e) else {
        world.entity_mut(e).remove::<PhysxBody>();
        return;
    };
    super::grid::joined(world, e);
    let pend = (e, kind, v, w, asleep, p, rotation_of(world, e));
    if tracing::enabled!(target: "physx_trace", tracing::Level::DEBUG) {
        let uid = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
        let tracked = world.get::<crate::item_physics::track::Track>(e).is_some();
        tracing::debug!(target: "physx_trace", "add uid {uid} {kind:?} at {p:?} q {:?} v {v:?} w {w:?} asleep {asleep} tracked {tracked}", pend.6);
    }
    let rid = super::ids::vanilla(world, e);
    let carried = super::player_boat::carried_shapes(world, e, p, pend.6);
    let Some(added) = world.get_non_send_mut::<Scene>().map(|mut s| add(&mut s, pend, carried, rid)) else { return };
    match added {
        Ok(id) => {
            if tracing::enabled!(target: "physx_trace", tracing::Level::DEBUG)
                && let Some(s) = world.get_non_send::<Scene>()
            {
                tracing::debug!(target: "physx_trace", "added body {id} rid {:?} {:?} {:?}", s.world.rigid_id(id, false), s.world.mass_frame(id), s.world.state(id));
            }
            if let Some(dv) = world.entity_mut(e).take::<crate::item_physics::VelocityChange>()
                && let Some(mut s) = world.get_non_send_mut::<Scene>()
            {
                s.world.add_velocity_change(id, [dv.0.x, dv.0.y, dv.0.z]);
            }
            world.entity_mut(e).insert(PhysxBody::Live { id, asleep });
            if matches!(kind, Kind::FireBall { .. } | Kind::Crate { .. }) {
                world.entity_mut(e).insert(super::interp::Interp::at(p));
            }
            super::reference::record(world, e, p);
            super::player_boat_step::joined(world, e, p);
        }
        Err(err) => {
            tracing::warn!("physx: {kind:?}: {err}: left where it is");
            world.entity_mut(e).insert(PhysxBody::Left);
        }
    }
}

/// Bodies whose entity was killed, picked up or emptied leave the scene; one still alive (a boat
/// parented: `SetToKinematic`) loses its `PhysxBody`, so its colliders become an actor again.
pub fn remove_gone(world: &mut World) {
    let Some(live) = world.get_non_send_mut::<Scene>().map(|mut s| std::mem::take(&mut s.bodies)) else { return };
    let mut q = world.query::<(Entity, &PhysxBody)>();
    let (mut kept, mut left) = (Vec::new(), Vec::new());
    for (e, b) in q.iter(world) {
        if let PhysxBody::Live { id, .. } = *b {
            match kinds::kind(world, e) {
                Some(_) => kept.push(id),
                None => left.push(e),
            }
        }
    }
    for e in left {
        world.entity_mut(e).remove::<PhysxBody>();
    }
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    for id in live.into_iter().filter(|id| !kept.contains(id)) {
        s.world.remove_dynamic(id);
    }
    s.bodies = kept;
}

/// Each awake body's pose into its `Transform` (`transform.hasChanged` for its position tick);
/// a body falling asleep is reported against the replay's reference.
pub fn write_back(world: &mut World, now: f32) {
    let mut q = world.query::<(Entity, &PhysxBody)>();
    let live: Vec<(Entity, u32, bool)> = q
        .iter(world)
        .filter_map(|(e, b)| match *b {
            PhysxBody::Live { id, asleep } => Some((e, id, asleep)),
            _ => None,
        })
        .collect();
    let Some(s) = world.get_non_send::<Scene>() else { return };
    let states: Vec<(Entity, u32, bool, rsf_physx::State)> = live.into_iter().map(|(e, id, a)| (e, id, a, s.world.state(id))).collect();
    let mut moved = Vec::new();
    for (e, id, was_asleep, st) in states {
        let asleep = st.sleeping == 1;
        if was_asleep && asleep {
            continue;
        }
        let q = st.transform_q();
        if tracing::enabled!(target: "physx_trace", tracing::Level::DEBUG) {
            let uid = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
            tracing::debug!(target: "physx_trace", "step {now:.4} uid {uid} p {:?} q {q:?} v {:?} w {:?} sleep {}", st.p, st.v, st.w, st.sleeping);
        }
        let pos = crate::math::Vec3::new(st.p[0], st.p[1], st.p[2]);
        let rot: crate::math::Vec3 = euler_angles(quat(q[0], q[1], q[2], q[3])).into();
        let mut changed = false;
        if let Some(mut tf) = world.get_mut::<Transform>(e)
            && (tf.position != pos || tf.rotation != rot)
        {
            tf.position = pos;
            tf.rotation = rot;
            moved.push(e);
            changed = true;
            if let Some(mut tick) = world.get_mut::<PositionTick>(e) {
                tick.changed = true;
            }
        }
        world.entity_mut(e).insert(PhysxBody::Live { id, asleep });
        super::parachute::after_step(world, e, quat(q[0], q[1], q[2], q[3]));
        if super::thrown::after_step(world, e, &st, changed, asleep && !was_asleep) || super::boat::after_step(world, e, st.p, asleep && !was_asleep) {
            continue;
        }
        super::reference::record(world, e, st.p);
        if asleep && !was_asleep {
            super::reference::report(world, e, now, &st);
        }
    }
    for e in moved {
        crate::entity::colliders::move_colliders(world, e);
        if super::player_boat::is(world, e) {
            crate::entity::root_pose::carry(world, e);
        }
    }
}
