//! A finished `PlayerBoat`'s Rigidbody: `PlayerBoat.Init` parents blocks and deployables while it is kinematic, so
//! their colliders join its actor with no mass update, then `isKinematic = false`, `CalculateMass` and
//! `OnAnchoredChanged` run one each (UnityPlayer 0x15c2aa0) about `BaseBoat.ServerInit`'s centre of mass.
//! The join order is `children` depth first, as vanilla's actor lists them. TODO(exact): SetParent rewrites
//! a turned block's localScale by an ulp or two, ours keeps 1 (so the tensor's last bits, unless vanilla's stays 1 too:
//! accept-boats-v5b's first boat): `math::lossy::reparent_scale` has it, `children::parenting::set_parent` doesn't store it yet; a loaded boat (`PostServerLoad`); a door's, a sail's or a child's collider that changes later;
//! blocks lost after `Init` leave vanilla's mass as it was.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, PlacedPart, Trs};
use rsf_physics::{Quat, Vec3};
use rsf_physx::dropped::unity_body_parts;
use rsf_physx::statics::StaticActor;

use super::PhysxBody;
use crate::children::parenting::local_pose_of;
use crate::entity::networkable_port::NetChildren;
use crate::entity::saved::Restored;
use crate::math::unity::transform::{Local, world_position, world_rotation};
use crate::vehicle::player_boat_anchored as anchored;

/// `CalculateMass`'s floor.
const LEAST_MASS: f32 = 1000.0;

pub(super) fn is(world: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(world, e, "PlayerBoat")
}

/// Whether `PlayerBoat.Init` ran: the record has the boat's size.
fn finished(world: &World, e: Entity) -> bool {
    let size = world.get::<Restored>(e).and_then(|r| Some(r.0.player_boat.as_deref()?.size.x));
    size.is_some_and(|x| x != 0.0)
}

pub(super) fn children(world: &World, e: Entity) -> &[Entity] {
    world.get::<NetChildren>(e).map_or(&[], |c| &c.0)
}

/// port: PlayerBoat.CalculateMass — `None` before `Init`.
#[crate::probe::hit]
pub(super) fn calculate_mass(world: &World, boat: Entity) -> Option<f32> {
    if !finished(world, boat) {
        return None;
    }
    let blocks = children(world, boat).iter().filter_map(|&b| crate::deployable::ctx::prefab(world, b)?.fields.base.boat_block);
    Some(blocks.fold(0.0f32, |sum, b| sum + b.contributing_mass).max(LEAST_MASS))
}

/// `rigidBody.mass` after `OnAnchoredChanged`.
pub(super) fn mass(world: &World, boat: Entity) -> Option<f32> {
    let own = calculate_mass(world, boat)?;
    Some(if anchored::anchored(world, boat) { anchored::ANCHORED_MASS } else { own })
}

/// `OnAnchoredChanged` on a held boat's body; one not yet in the scene takes both as it joins.
pub fn anchored_changed(world: &mut World, boat: Entity, anchored: bool) {
    let (Some(rb), Some(&PhysxBody::Live { id, .. })) = (super::boat::held(world, boat), world.get::<PhysxBody>(boat)) else { return };
    let (Some(mut s), Some(com)) = (world.get_non_send_mut::<super::Scene>(), rb.com) else { return };
    s.world.unity_set_mass_about(id, rb.mass, com);
    if let Some(own) = s.player_boats.get_mut(&boat) {
        std::sync::Arc::make_mut(&mut own.def).flow_force_disabled = anchored;
    }
}

/// The boat joins at the next step after this frame.
pub fn init(world: &mut World, boat: Entity) {
    if super::enabled(world) {
        super::boat::join(world, boat);
        super::grid::join_after_commands(world, boat);
    }
}

/// The solid colliders of everything parented under player boat `boat`, as shapes of its actor at `p`, `q`; none for
/// any other body.
pub(super) fn carried_shapes(world: &World, boat: Entity, p: [f32; 3], q: Quat) -> Vec<StaticActor> {
    let mut out = Vec::new();
    if !is(world, boat) {
        return out;
    }
    let Some(s) = world.get_non_send::<super::Scene>() else { return out };
    for &e in children(world, boat) {
        add_shapes(world, s.cells.library(), e, &[], (p, [q.x, q.y, q.z, q.w]), &mut out);
    }
    out
}

/// Whether `e` is the entity nested in its parent's prefab (an engine's `fuel_storage`): the parent's parts have its
/// colliders, at their place in the hierarchy. TODO(exact): a loading save destroys the nested one, so the restored
/// child's come last (`BaseEntity.OnParentSpawning`).
fn nested_in_parent(world: &World, e: Entity) -> bool {
    let id = |e| crate::entity::spawn::template_id(world, e);
    let defs = crate::children::parent_of(world, e).and_then(id).and_then(|p| world.get_resource::<crate::children::ChildTemplates>()?.get(p));
    defs.is_some_and(|defs| defs.iter().any(|d| d.embedded && id(e) == Some(d.prefab)))
}

/// `e`'s own colliders, then its children's; one with its own Rigidbody keeps them.
fn add_shapes(world: &World, lib: &ColliderLibrary, e: Entity, above: &[Trs], at: ([f32; 3], [f32; 4]), out: &mut Vec<StaticActor>) {
    let (Some(prefab), Some((position, rotation))) = (crate::deployable::ctx::prefab(world, e), local_pose_of(world, e)) else { return };
    if prefab.components.root_body().is_some() {
        return;
    }
    let mut chain = above.to_vec();
    chain.push(Trs { position, rotation, scale: crate::entity::bounds::scale_of(world, e) });
    let sail = crate::deployable::sail::keep(world, e);
    let keep = |part: &Part| sail.as_ref().is_none_or(|k| k(part));
    match crate::building::skin::models(world, e) {
        _ if nested_in_parent(world, e) => {}
        Some(models) => {
            for (id, position, rotation) in models {
                chain.push(Trs { position, rotation, scale: Vec3::ONE });
                out.extend(prefab_shapes(lib, id, &chain, at, keep));
                chain.pop();
            }
        }
        None => out.extend(prefab_shapes(lib, prefab.id, &chain, at, keep)),
    }
    for &child in children(world, e) {
        add_shapes(world, lib, child, &chain, at, out);
    }
}

/// `prefab`'s kept solid parts under `chain`, in `Object.Instantiate`'s order, each on its own layer.
fn prefab_shapes(lib: &ColliderLibrary, prefab: u32, chain: &[Trs], (p, q): ([f32; 3], [f32; 4]), keep: impl Fn(&Part) -> bool) -> Vec<StaticActor> {
    let levels: Vec<Local> = chain.iter().map(|t| Local { position: t.position, rotation: t.rotation, scale: t.scale }).collect();
    let (at, turn): (Vec3, Quat) = (world_position(&levels), world_rotation(&levels));
    let scale = chain.last().map_or(Vec3::ONE, |t| t.scale);
    let placed: Vec<PlacedPart> = super::cells::placed_instantiated(lib, prefab, at, turn, scale)
        .into_iter()
        .filter_map(|(pp, trigger)| (!trigger && keep(pp.part)).then_some(pp))
        .collect();
    let under: Vec<Part> = placed.iter().map(|pp| Part { chain: chain.iter().chain(&pp.part.chain).copied().collect(), ..pp.part.clone() }).collect();
    let parts: Vec<PlacedPart> = placed.into_iter().zip(&under).map(|(pp, part)| PlacedPart { part, ..pp }).collect();
    let mut shapes = unity_body_parts(&parts, p, q, 0);
    for (a, part) in shapes.iter_mut().zip(&under) {
        a.shape.layer = u32::from(part.layer);
    }
    shapes
}
