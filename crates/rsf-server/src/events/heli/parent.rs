//! The heli under a `TriggerParent` (the harbor swing bridge's): parented on the physics step it
//! enters, unparented when it leaves. While parented its pose is local to the host and every
//! `transform.position` / `.rotation` write round-trips through the parent (docs/server/HELI.md
//! § Parenting).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, Volume};

use super::PatrolHeli;
use crate::entity::Networkable;
use crate::math::unity::transform::{self, Local};
use crate::truth::parent_triggers::{Kind, ParentTrigger};

/// The host's world pose and the heli's local pose under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeliParent {
    pub host: Entity,
    pub frame: Local,
    pub local: Local,
}

impl HeliParent {
    pub fn chain(&self) -> [Local; 2] {
        [self.frame, self.local]
    }
}

/// `transform.position = p`
pub fn set_position(h: &mut PatrolHeli, p: PVec3) {
    let Some(par) = h.parent.as_mut() else {
        h.pos = p;
        return;
    };
    par.local.position = transform::inverse_transform_point(&[par.frame], p);
    h.pos = transform::world_position(&par.chain());
}

/// `transform.rotation = q`
pub fn set_rotation(h: &mut PatrolHeli, q: Quat) {
    let Some(par) = h.parent.as_mut() else {
        h.rot = transform::store(q);
        return;
    };
    par.local.rotation = transform::local_for_world(&par.chain(), q);
    h.rot = transform::world_rotation(&par.chain());
}

fn host_frame(world: &World, host: Entity) -> Local {
    let (position, rotation) = crate::parent::frame(world, host);
    Local { position, rotation, scale: PVec3::ONE }
}

/// port: BaseEntity.SetParent(BaseEntity,bool,bool) — `RemoveChild` from the old host, `AddChild` to the new;
/// `worldPositionStays`: the heli's world pose re-expressed under the host (or kept as a root's).
#[crate::probe::hit]
fn set_parent(world: &mut World, e: Entity, h: &mut PatrolHeli, host: Option<Entity>) {
    crate::children::links::relink(world, e, h.parent.map(|p| p.host), host);
    let Some(host) = host else {
        h.parent = None;
        return;
    };
    let frame = host_frame(world, host);
    let rotation = transform::local_for_world(&[frame, transform::local(PVec3::ZERO, Quat::IDENTITY)], h.rot);
    let local = Local {
        position: transform::inverse_transform_point(&[frame], h.pos),
        rotation,
        scale: rsf_physics::math::lossy::reparent_scale([(h.rot, PVec3::ONE)], [(frame.rotation, frame.scale), (rotation, PVec3::ONE)]),
    };
    let par = HeliParent { host, frame, local };
    h.pos = transform::world_position(&par.chain());
    h.rot = transform::world_rotation(&par.chain());
    h.parent = Some(par);
}

fn triggers(world: &World, host: Entity) -> Vec<ParentTrigger> {
    crate::parent::trigger::triggers(world, host).to_vec()
}

/// The (host, trigger) pairs whose box overlaps one of the heli's colliders on an interest layer.
fn overlaps(world: &mut World, e: Entity, h: &PatrolHeli) -> Vec<(Entity, usize)> {
    let hosts = crate::parent::trigger::hosts(world);
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return Vec::new() };
    let Some(phys) = world.get_resource::<crate::physics::Physics>().cloned() else { return Vec::new() };
    let mut parts = Vec::new();
    phys.library.instantiate_stage(prefab, h.pos, h.rot, PVec3::ONE, 0, 0, &mut parts);
    let mut out = Vec::new();
    for &(_, host) in hosts.iter() {
        for (i, t) in triggers(world, host).iter().enumerate() {
            let vol = Volume::Box(crate::parent::checks::obb(world, host, t, 0.0));
            let near = |c: &rsf_physics::Collider| t.interest_layers & (1 << c.layer) != 0 && c.geom.overlaps(&vol);
            if !parts.iter().any(near) {
                continue;
            }
            let hull = t.mesh.and_then(|_| crate::parent::checks::shape(world, &phys, host, t));
            if t.mesh.is_none() || hull.is_some_and(|hull| parts.iter().any(|c| near(c) && hull.touches(&c.geom))) {
                out.push((host, i));
            }
        }
    }
    out
}

/// port: TriggerParent.ShouldParent — a non-player: not under another entity, unless the trigger
/// overrides it. An exclusion never parents (no exclusion's interest layers take a heli collider).
#[crate::probe::hit]
fn should_parent(h: &PatrolHeli, host: Entity, t: &ParentTrigger, bypass: bool) -> bool {
    t.kind != Kind::Exclusion && (bypass || t.override_other_triggers || h.parent.is_none_or(|p| p.host == host))
}

/// port: TriggerParent.OnEntityLeave — `Unparent`: another trigger it is in, else none.
#[crate::probe::hit]
fn on_entity_leave(world: &mut World, e: Entity, h: &mut PatrolHeli, host: Entity, inside: &[(Entity, usize)]) {
    if h.parent.is_some_and(|p| p.host == host) {
        let other = inside.iter().find(|(o, j)| *o != host && triggers(world, *o).get(*j).is_some_and(|t| should_parent(h, *o, t, true)));
        set_parent(world, e, h, other.map(|o| o.0));
    }
}

/// port: TriggerParent.OnEntityEnter — `ShouldParent` → `Parent`.
#[crate::probe::hit]
fn on_entity_enter(world: &mut World, e: Entity, h: &mut PatrolHeli, host: Entity, i: usize) {
    let parent = triggers(world, host).get(i).is_some_and(|t| should_parent(h, host, t, false));
    if parent && h.parent.is_none_or(|p| p.host != host) {
        set_parent(world, e, h, Some(host));
    }
}

/// The physics step's trigger leaves, then enters, for one heli; a moved host carries it along.
pub fn physics_step(world: &mut World, e: Entity, h: &mut PatrolHeli) {
    if let Some(p) = h.parent.as_mut() {
        let frame = host_frame(world, p.host);
        if frame != p.frame {
            p.frame = frame;
            h.pos = transform::world_position(&p.chain());
            h.rot = transform::world_rotation(&p.chain());
        }
    }
    let now = overlaps(world, e, h);
    let seen = std::mem::replace(&mut h.parent_seen, now.clone());
    for &(host, _) in seen.iter().filter(|s| !now.contains(s)) {
        on_entity_leave(world, e, h, host, &now);
    }
    for &(host, i) in now.iter().filter(|s| !seen.contains(s)) {
        on_entity_enter(world, e, h, host, i);
    }
}

/// The helis parented to `host` (any order); they die with it (base `OnParentRemoved`).
pub fn helis_of(world: &mut World, host: Entity) -> Vec<Entity> {
    crate::entity::net_cached::with_query::<(Entity, &Networkable, &PatrolHeli), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, _, h)| h.parent.is_some_and(|p| p.host == host)).map(|(e, _, _)| e).collect()
    })
}

/// `BaseEntity.Save` under a host: `localPosition`, `localRotation.eulerAngles` and `ParentInfo`.
pub fn save(world: &World, h: &PatrolHeli, msg: &mut rsf_proto::generated::protobuf::Entity) {
    let Some(p) = h.parent else { return };
    let Some(uid) = world.get::<Networkable>(p.host).map(|n| n.id.0) else { return };
    if let Some(b) = msg.base_entity.as_deref_mut() {
        b.pos = crate::math::Vec3::from(p.local.position).proto();
        b.rot = crate::math::Vec3::from(crate::math::unity::euler_angles(p.local.rotation)).proto();
    }
    msg.parent = Some(Box::new(rsf_proto::generated::protobuf::ParentInfo { uid: rsf_proto::generated::global::NetworkableId(uid), bone: 0 }));
}
