//! `BaseEntity` parent, pose and identity helpers (BaseEntity.cs:1364-1460, 2298, 2454,
//! 2973-3010, 3502-3530, 3645-3685, 4093, 4195, 4248-4305, 4432). Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::bounds::{closest_point, world_frame};
use super::saved::Restored;
use super::{Networkable, PositionDirty, Transform};
use crate::children::parenting;
use crate::weapons::world_object::Parented;

/// `parentEntity.Get(serverside)`: a player's `TriggerParent` parent, else the entity's own
/// (`children::parent_of`).
pub fn get_parent_entity(world: &World, e: Entity) -> Option<Entity> {
    crate::parent::of(world, e)
        .map(|p| p.entity)
        .or_else(|| crate::children::parent_of(world, e))
        .filter(|&p| p != e)
}

/// port: BaseEntity.HasChild — `c` itself or any of its ancestors is `this`.
#[crate::probe::hit]
pub fn has_child(world: &World, this: Entity, c: Entity) -> bool {
    if c == this {
        return true;
    }
    // vanilla recurses (a parent cycle overflows its stack too): its probe records the nested HasChild
    super::networkable_port::get_parent_entity(world, c).is_some_and(|p| has_child(world, this, p))
}

/// port: BaseEntity.ToPlayer — BasePlayer's override returns itself, NPC players included (ours'
/// restored or spawned NPCs carry `Npc`, not `Player`).
/// port: BasePlayer.ToPlayer
#[crate::probe::hit]
pub fn to_player(world: &World, e: Entity) -> Option<Entity> {
    (world.get::<super::player::Player>(e).is_some() || super::trigger_subclass_port::prefab_is(world, e, "BasePlayer")).then_some(e)
}

/// port: BaseEntity.get_IsNpc — the NPC players' and animals' overrides are `npc::is`.
/// TODO(exact): the other `IsNpc => true` overrides (BaseNPC2, BaseAnimalNPC, NPCPlayer subtypes).
#[crate::probe::hit]
pub fn is_npc(world: &World, e: Entity) -> bool {
    crate::npc::is(world, e)
}

/// port: BaseEntity.get_AlsoVisCheckParent — false on BaseEntity. TODO(exact): overrides.
#[crate::probe::hit]
pub fn also_vis_check_parent(_world: &World, _e: Entity) -> bool {
    false
}

/// port: BaseEntity.IsOlderThan — a lower net id; no `other` is always younger.
#[crate::probe::hit]
pub fn is_older_than(world: &World, this: Entity, other: Option<Entity>) -> bool {
    let Some(other) = other else { return true };
    let id = |e: Entity| world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    id(this) < id(other)
}

/// port: BaseEntity.PivotPoint — `transform.position`.
#[crate::probe::hit]
pub fn pivot_point(world: &World, e: Entity) -> PVec3 {
    world_frame(world, e).0
}

/// port: BaseEntity.get_ServerWorldPosition — `transform.position`.
#[crate::probe::hit]
pub fn server_world_position(world: &World, e: Entity) -> PVec3 {
    world_frame(world, e).0
}

/// port: BaseEntity.get_ServerPosition — `transform.localPosition`. Gotcha: ours keeps a
/// restored child's `Transform` local and every other entity's world (`bounds::level`).
#[crate::probe::hit]
pub fn server_position(world: &World, e: Entity) -> PVec3 {
    world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into())
}

/// port: BaseEntity.set_ServerPosition — a different `localPosition` marks `hasChanged`.
/// TODO(exact): a spawned child (`Parented`) keeps its local pose in the component.
#[crate::probe::hit]
pub fn set_server_position(world: &mut World, e: Entity, value: PVec3) {
    let Some(mut t) = world.get_mut::<Transform>(e) else { return };
    let cur: PVec3 = t.position.into();
    if vec_eq(cur, value) {
        return;
    }
    t.position = value.into();
    world.entity_mut(e).insert(PositionDirty);
}

/// port: BaseEntity.set_ServerRotation — unless `localRotation == value` (`Quaternion ==`), the
/// transform stores `value` (`StoredRotation`, a `Parented` one's `local_rot`) and marks `hasChanged`.
#[crate::probe::hit]
pub fn set_server_rotation(world: &mut World, e: Entity, value: Quat) {
    if world.get::<Transform>(e).is_none() || crate::math::unity::eq(local_rotation(world, e), value) {
        return;
    }
    if let Some(&par) = world.get::<Parented>(e) {
        world.entity_mut(e).insert(Parented { local_rot: crate::math::unity::transform::store(value), ..par });
        if let Some((pos, rot)) = parenting::world_pose(world, e) {
            parenting::set_pose(world, e, pos, rot);
        }
    } else {
        let stored = super::bounds::StoredRotation::new(value);
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.rotation = stored.euler;
        }
        world.entity_mut(e).insert(stored);
    }
    if !crate::item_physics::net_position::mark_changed(world, e) {
        world.entity_mut(e).insert(PositionDirty);
    }
}

/// `transform.localRotation`: a `Parented` entity's `Transform` holds its world pose.
pub fn local_rotation(world: &World, e: Entity) -> Quat {
    parenting::local_pose_of(world, e).map_or_else(|| super::bounds::transform_rotation(world, e), |(_, q)| q)
}

/// `Vector3 ==`: the squared distance under 1e-10.
fn vec_eq(a: PVec3, b: PVec3) -> bool {
    let d = a - b;
    d.x * d.x + d.y * d.y + d.z * d.z < 9.999_999_4e-11
}

/// `BaseEntity.Axis` bits.
pub mod axis {
    pub const NONE: i32 = 0;
    pub const X: i32 = 1;
    pub const Y: i32 = 2;
    pub const Z: i32 = 4;
}

/// port: BaseEntity.ComparePos — the axes whose squared difference reaches `epsilon` (1e-10).
#[crate::probe::hit]
pub fn compare_pos(from: PVec3, to: PVec3, epsilon: f32) -> i32 {
    let v = to - from;
    let mut a = axis::NONE;
    if v.x * v.x >= epsilon {
        a |= axis::X;
    }
    if v.y * v.y >= epsilon {
        a |= axis::Y;
    }
    if v.z * v.z >= epsilon {
        a |= axis::Z;
    }
    a
}

/// `BaseEntity.oldPosLS` / `oldPosLSFrame` / `hasMovedLS`.
#[derive(Component, Debug, Clone, Copy)]
pub struct MovedLs {
    pub old_pos: PVec3,
    pub frame: i32,
    pub moved: i32,
}

impl Default for MovedLs {
    fn default() -> Self {
        let inf = f32::NEG_INFINITY;
        Self { old_pos: rsf_physics::v3(inf, inf, inf), frame: i32::MIN, moved: axis::NONE }
    }
}

crate::default_fields!(MovedLs, Networkable {
    "oldPosLS" => |h| h.old_pos;
    "oldPosLSFrame" => |h| h.frame;
    "hasMovedLS" => |h| h.moved;
});

/// port: BaseEntity.HasMovedInLS — once per frame, the axes the local position moved along
/// since the last frame it was asked.
#[crate::probe::hit]
pub fn has_moved_in_ls(world: &mut World, e: Entity, frame: i32) -> i32 {
    // `transform.localPosition` read directly (no ServerPosition getter call)
    let local: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    let mut ent = world.entity_mut(e);
    ent.insert_if_new(MovedLs::default());
    let Some(mut m) = ent.get_mut::<MovedLs>() else { return axis::NONE };
    if m.frame != frame {
        m.moved = compare_pos(m.old_pos, local, 9.999_999_4e-11);
        m.frame = frame;
        m.old_pos = local;
    }
    m.moved
}

/// port: BaseEntity.Distance2D(Vector3) — XZ length from the closest bounds point.
#[crate::probe::hit]
pub fn distance_2d(world: &World, e: Entity, position: PVec3) -> f32 {
    crate::math::unity::magnitude_xz(closest_point(world, e, position) - position)
}

/// port: BaseEntity.Distance2D(BaseEntity) — to `other`'s `transform.position`.
#[crate::probe::hit]
pub fn distance_2d_to(world: &World, e: Entity, other: Entity) -> f32 {
    distance_2d(world, e, world_frame(world, other).0)
}

/// port: BaseEntity.GetInheritedDropVelocity — the parent's world velocity, zero unparented.
#[crate::probe::hit]
pub fn inherited_drop_velocity(world: &World, e: Entity) -> PVec3 {
    get_parent_entity(world, e).map_or(PVec3::ZERO, |p| crate::deployable::sam::velocity::world_velocity(world, p))
}

/// `BaseEntity.skinID`
pub fn skin_id(world: &World, e: Entity) -> u64 {
    world.get::<Restored>(e).and_then(|r| r.0.base_entity.as_deref()).map_or(0, |b| b.skinid)
}

/// port: BaseEntity.OnSkinChanged —`skinID` takes the new one.
#[crate::probe::hit]
pub fn on_skin_changed(world: &mut World, e: Entity, old: u64, new: u64) {
    if old == new {
        return;
    }
    if let Some(b) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_deref_mut()) {
        b.skinid = new;
    }
}

/// port: BaseEntity.OnAttachmentChanged — `attachmentID` takes the new one.
#[crate::probe::hit]
pub fn on_attachment_changed(world: &mut World, e: Entity, _old: u64, new: u64) {
    if let Some(b) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_deref_mut())
        && b.attachment_id != new
    {
        b.attachment_id = new;
    }
}

/// port: BaseEntity.HasAnySlot — any `entitySlots` entry that resolves to a live entity.
#[crate::probe::hit]
pub fn has_any_slot(world: &World, e: Entity) -> bool {
    let Some(slots) = world.get::<crate::base::slots::Slots>(e) else { return false };
    let index = world.resource::<super::NetIndex>();
    slots.0.iter().flatten().any(|id| index.0.get(id).is_some_and(|&c| world.get::<Networkable>(c).is_some()))
}

/// port: BaseEntity.EnableSaving — a change joins or leaves `saveList`. TODO(exact): joining:
/// ours adds to the save list only on spawn (`persist::save_list::on_add`).
#[crate::probe::hit]
pub fn enable_saving(world: &mut World, e: Entity, wants: bool) {
    let saving = world.get_resource::<crate::persist::save_list::SaveList>().is_some_and(|l| l.contains(e));
    if saving == wants {
        return;
    }
    if !wants {
        crate::persist::save_list::disable_saving(world, e);
    }
}

/// port: BaseEntity.RestoreCanSave — `EnableSaving(couldSaveOriginally)`.
#[crate::probe::hit]
pub fn restore_can_save(world: &mut World, e: Entity) {
    let could = world.get_resource::<crate::persist::save_list::SaveList>().is_some_and(|l| l.could_save_originally(e));
    enable_saving(world, e, could);
}

/// port: BaseEntity.OnParentChanging — a dynamic rigidbody keeps its world velocity across
/// the change. TODO(exact): ours has no managed rigidbody velocity to adjust (PhysX dropped
/// items keep theirs in `item_physics::physx`).
#[crate::probe::hit]
pub fn on_parent_changing(_world: &mut World, _e: Entity, _old: Option<Entity>, _new: Option<Entity>) {}
