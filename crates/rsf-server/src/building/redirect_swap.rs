//! `SprayCan.DoRedirectSwap`: an entity replaced by another prefab that keeps its state (`Reskin_Preserve` before the
//! kill, `Reskin_Restore` after the spawn), for the classes a simple upgrade reaches (walls and doors).

use bevy_ecs::prelude::*;

use super::block::{Placed, flags};
use crate::base::slots::{Child, Slots};
use crate::children::SpawnedBy;
use crate::children::parenting::{BonePose, set_parent};
use crate::combat::hurt::LastAttacked;
use crate::deployable::ctx;
use crate::deployable::signs::access;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform, bounds};
use crate::truth::ItemDefinitions;
use crate::weapons::world_object::Parented;
use rsf_proto::generated::protobuf::ItemOwnershipAmount;

/// `SprayCan.ReskinPreserveInfo` of a `DecayEntity`.
struct Preserved {
    parent: Option<Entity>,
    slots: Option<Slots>,
    owner: u64,
    health: f32,
    last_attacked: Option<LastAttacked>,
    ownership: Option<Box<ItemOwnershipAmount>>,
    can_be_demolished: bool,
    /// Each child with its bone and whether it is a slot child; `Door.PreserveChildrenWhenReskinning` only.
    children: Vec<(Entity, u32, bool)>,
}

/// port: BaseEntity.Reskin_Preserve
/// port: BaseCombatEntity.Reskin_Preserve
/// port: DecayEntity.Reskin_Preserve
/// TODO: `IItemContainerEntity` contents (no wall or door has any).
#[crate::probe::hit]
fn preserve(world: &mut World, e: Entity) -> Preserved {
    let mut children = Vec::new();
    if ctx::is(world, e, "Door") {
        if let Some(id) = world.get::<Networkable>(e).map(|n| n.id) {
            children = crate::base::slots::children_of(world, id);
        }
        children.extend(crate::children::children_of(world, e));
        children = crate::children::links::in_add_order(world, e, children);
    }
    let children: Vec<_> = children
        .into_iter()
        .map(|c| {
            let slot = world.get::<Child>(c).map(|k| k.bone);
            (c, slot.or_else(|| world.get::<Parented>(c).map(|p| p.bone)).unwrap_or(0), slot.is_some())
        })
        .collect();
    let kept = Preserved {
        parent: crate::children::parent_of(world, e),
        slots: world.get::<Slots>(e).copied(),
        owner: access::owner(world, e),
        health: crate::combat::state::health(world, e),
        last_attacked: world.get::<LastAttacked>(e).copied(),
        ownership: world.get::<Restored>(e).and_then(|r| r.0.ownership.clone()),
        can_be_demolished: world.get::<Placed>(e).is_some_and(|p| p.flags & flags::DEMOLISH != 0),
        children,
    };
    for &(c, ..) in &kept.children {
        set_parent(world, c, None, 0, true, false);
    }
    kept
}

/// port: BaseEntity.Reskin_Restore
/// port: BaseCombatEntity.Reskin_Restore
/// port: DecayEntity.Reskin_Restore
/// TODO: `TryRepositionChildEntity` (a child with a `Socket_Specific`: no lock, closer or knocker has one).
#[crate::probe::hit]
fn restore(world: &mut World, e: Entity, kept: Preserved) {
    if kept.parent.is_some() {
        set_parent(world, e, kept.parent, 0, true, false);
    }
    if let Some(s) = kept.slots {
        world.entity_mut(e).insert(s);
    }
    access::set_owner(world, e, kept.owner);
    let id = world.get::<Networkable>(e).map(|n| n.id);
    for (c, bone, slot) in kept.children {
        set_parent(world, c, Some(e), bone, true, false);
        if let Some(parent) = id.filter(|_| slot) {
            world.entity_mut(c).remove::<(Parented, SpawnedBy, BonePose)>().insert(Child { parent, bone });
        }
    }
    crate::combat::hurt::set_health(world, e, kept.health);
    if let Some(a) = kept.last_attacked {
        world.entity_mut(e).insert(a);
    }
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.ownership = kept.ownership;
    }
    if let Some(mut p) = world.get_mut::<Placed>(e) {
        p.flags = if kept.can_be_demolished { p.flags | flags::DEMOLISH } else { p.flags & !flags::DEMOLISH };
    }
    super::manager::attach_to(world, e, None);
}

/// port: SprayCan.DoRedirectSwap — the spawn's first update leaves before the state is restored.
#[crate::probe::port(ent = None, vector = super::upgrade_vector::do_redirect_swap)]
pub fn do_redirect_swap(world: &mut World, entity: Entity, prefab: u32, skin: u64) -> Option<Entity> {
    let kept = preserve(world, entity);
    let tf = world.get::<Transform>(entity).cloned()?;
    let q = bounds::StoredRotation { q: bounds::rotation_of(world, entity), euler: tf.rotation };
    crate::entity::kill::kill(world, entity);
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let new = crate::entity::spawn::create_prefab_with(world, None, prefab, tf.position, tf.rotation, one, q)?;
    super::unplanned::before_server_init(world, new);
    crate::lifecycle::server_init(world, new);
    crate::children::spawn_with_first_update(world, new, |w| crate::entity::network::send_network_update_immediate(w, new));
    restore(world, new, kept);
    let mut def = None;
    let own = super::blocked_by::item_for_entity(world, new, &mut def, false)
        && def.and_then(|d| world.resource::<ItemDefinitions>().get(d)).is_some_and(|d| d.redirect_of.is_none());
    if let Some(mut p) = world.get_mut::<Placed>(new).filter(|_| own) {
        p.skin = skin;
    }
    Some(new)
}
