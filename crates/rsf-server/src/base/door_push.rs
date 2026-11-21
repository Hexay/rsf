//! The engine side of a door's vehicle push boxes (rsf-deploy `doors::push`): the `TriggerNotify`
//! boxes on the moving leaves, posed from truth `doorboxes.json` at the clip's normalizedTime, take
//! their contents at each physics step like the hurt triggers (`vehicle::hurt`); a box's first
//! entry runs `Door.OnObjects`. State lives in [`DoorState`] (a new component or invoke would move
//! every opened door to a new archetype, docs/net/replay/STREAMS.md § Order canaries); a box only knows
//! whether it holds something, by owner entity, not per collider GameObject.

use bevy_ecs::prelude::*;
use rsf_deploy::doors::push::{self as port, Content, ContentKind, PushBox as PortBox, PushKind};
use rsf_physics::{Obb, QueryFilter, Vec3, Volume};

use super::door_model::{DoorState, fields, with_door};
use super::flags;
use crate::deployable::ctx;
use crate::entity::bounds::rotation_of;
use crate::entity::net_cached::with_query;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::physics::Physics;
use crate::sim::SimTime;
use crate::truth::door_boxes::PushBox;

const OPEN: i32 = 0x8;

/// `Invoke(EnableVehiclePhysBoxes | DisableVehiclePhysBox, delay)`: a pending one is replaced.
pub fn schedule(world: &mut World, e: Entity, enable: bool, at: f32) {
    if let Some(mut s) = world.get_mut::<DoorState>(e) {
        if enable { s.push_enable_at = Some(at) } else { s.push_disable_at = Some(at) }
    }
}

/// `CancelInvoke(DisableVehiclePhysBox)`.
pub fn cancel_disable(world: &mut World, e: Entity) {
    if let Some(mut s) = world.get_mut::<DoorState>(e) {
        s.push_disable_at = None;
    }
}

/// port: Door.ToggleVehiclePushBoxes — every box's trigger on or off at once: on starts empty (the
/// overlap enters at the next step), off empties.
#[crate::probe::hit]
pub fn toggle(world: &mut World, e: Entity, on: bool) {
    if let Some(mut s) = world.get_mut::<DoorState>(e) {
        s.push_on = on;
        s.push_held = [false; 4];
    }
}

/// The playing clip's normalizedTime: 1 once `Busy` cleared.
fn normalized(world: &World, e: Entity, opening: bool, now: f32) -> f32 {
    let Some(until) = world.get::<DoorState>(e).and_then(|s| s.busy_until) else { return 1.0 };
    let len = fields(world, e).map_or(0.0, |f| if opening { f.open_clip } else { f.close_clip });
    if len > 0.0 { (1.0 - (until - now) / len).clamp(0.0, 1.0) } else { 1.0 }
}

/// Each box's world volume and its transform's forward/position, at `n` of the playing clip.
fn volumes(world: &World, e: Entity, boxes: &[PushBox], opening: bool, n: f32) -> Option<Vec<(Obb, PortBox)>> {
    let pos: Vec3 = world.get::<Transform>(e)?.position.into();
    let rot = rotation_of(world, e);
    boxes
        .iter()
        .map(|b| {
            let p = b.pose(opening, n)?;
            let at = pos + rot.rotate(p.position);
            let r = rot.mul_native(p.rotation);
            let forward = r.rotate(rsf_physics::v3(0.0, 0.0, 1.0));
            let obb = Obb { center: at + r.rotate(b.center), rotation: r, half: b.size * 0.5 };
            Some((obb, PortBox { forward: [forward.x, forward.y, forward.z], position: [at.x, at.y, at.z] }))
        })
        .collect()
}

/// The entities whose colliders on `mask` overlap `obb`, in net id order, without the door.
fn overlap(world: &World, door: Entity, obb: &Obb, mask: i32) -> Vec<Entity> {
    let phys = world.resource::<Physics>().clone();
    let mut refs = Vec::new();
    phys.world.trigger_overlap(&Volume::Box(*obb), &QueryFilter::mask(mask), &mut refs);
    let mut owners: Vec<u64> = refs.into_iter().filter_map(|r| phys.world.describe(r).map(|(_, o)| o)).collect();
    owners.sort_unstable();
    owners.dedup();
    let index = &world.resource::<NetIndex>().0;
    owners.iter().filter_map(|o| index.get(&NetId(*o)).copied()).filter(|&o| o != door).collect()
}

fn content(world: &World, door: Entity, e: Entity) -> Content {
    let at = |x: Entity| world.get::<Transform>(x).map_or([0.0; 3], |t| [t.position.x, t.position.y, t.position.z]);
    let (kind, blocker) = if ctx::is(world, e, "BaseMountable") {
        (ContentKind::Mountable { blocks_doors: !ctx::is(world, e, "Sled") }, e)
    } else if ctx::is(world, e, "BaseVehicleModule") {
        let v = crate::children::parent_of(world, e).filter(|&p| ctx::is(world, p, "BaseVehicle"));
        (ContentKind::Module { vehicle_blocks_doors: v.map(|v| !ctx::is(world, v, "Sled")) }, v.unwrap_or(e))
    } else if ctx::is(world, e, "BoatBuildingBlock") {
        (ContentKind::BoatBuildingBlock, e)
    } else {
        (ContentKind::Other, e)
    };
    let door_parent = crate::children::parent_of(world, door);
    Content { kind, valid: true, is_self_or_parent: e == door || Some(e) == door_parent, blocker_pos: at(blocker) }
}

/// The doors with a pending box invoke or boxes on, in net id order.
fn doors(world: &mut World) -> Vec<(u64, Entity)> {
    let mut v: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &DoorState), (), _>(world, |q, world| {
        q.iter(world)
            .filter(|(_, _, s)| s.push_on || s.push_enable_at.is_some() || s.push_disable_at.is_some())
            .map(|(e, n, _)| (n.id.0, e))
            .collect()
    });
    v.sort_unstable();
    v
}

/// port: TriggerBase.OnTriggerEnter — the boxes at a physics step → TriggerNotify.OnObjects, after
/// this frame's due EnableVehiclePhysBoxes / DisableVehiclePhysBox invokes.
/// After `vehicle::hurt::frame`, which steps physics.
#[crate::probe::hit]
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let stepped = crate::vehicle::hurt::physics_stepped(world);
    for (_, e) in doors(world) {
        let Some(s) = world.get::<DoorState>(e).copied() else { continue };
        if s.push_enable_at.is_some_and(|t| t <= now) {
            if let Some(mut s) = world.get_mut::<DoorState>(e) {
                s.push_enable_at = None;
            }
            with_door(world, e, |env, d| port::enable_vehicle_phys_boxes(env, d));
        }
        if s.push_disable_at.is_some_and(|t| t <= now) {
            if let Some(mut s) = world.get_mut::<DoorState>(e) {
                s.push_disable_at = None;
            }
            with_door(world, e, |env, d| port::disable_vehicle_phys_box(env, d));
        }
        if stepped && world.get::<DoorState>(e).is_some_and(|s| s.push_on) {
            step(world, e, now);
        }
    }
}

fn step(world: &mut World, e: Entity, now: f32) {
    let Some(f) = fields(world, e) else { return };
    let Some(boxes) = f.push_boxes.clone() else { return };
    let opening = flags::get(world, e) & OPEN != 0;
    let Some(vols) = volumes(world, e, &boxes, opening, normalized(world, e, opening, now)) else { return };
    let ports: Vec<PortBox> = vols.iter().map(|(_, p)| *p).collect();
    let kind = PushKind::of(&ctx::prefab(world, e).map_or_else(String::new, |p| p.type_name.clone()), f.can_reverse_open);
    for (i, (obb, _)) in vols.iter().enumerate().take(4) {
        let inside = overlap(world, e, obb, boxes[i].interest_layers);
        let Some(mut s) = world.get_mut::<DoorState>(e) else { return };
        if !s.push_on {
            return;
        }
        let first = !s.push_held[i] && !inside.is_empty();
        s.push_held[i] = !inside.is_empty();
        if first {
            let contents: Vec<Content> = inside.iter().map(|&x| content(world, e, x)).collect();
            with_door(world, e, |env, d| port::on_objects(env, d, &kind, true, &contents, &ports));
        }
    }
}
