//! port: TriggerParent.ShouldParent and its physics checks for a player.

use bevy_ecs::prelude::*;
use rsf_physics::layers::{layer, mask::SERVER_PLAYERS};
use rsf_physics::{ColliderRef, Geom, Obb, QueryFilter, Vec3 as PVec3, Volume};

use crate::entity::player::Player;
use crate::entity::player_flags;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::physics::Physics;
use crate::truth::parent_triggers::{Kind, ParentTrigger};

/// `TriggerParent.CLIP_CHECK_MASK`.
const CLIP_CHECK_MASK: i32 = 1_218_511_105;
/// `HasObjUnderFeet`'s trace mask.
const UNDER_FEET_MASK: i32 = 1_503_731_969;

/// The trigger's box in world space, `padding` added to its size (`Bounds.Expand`).
pub(crate) fn obb(world: &World, host: Entity, t: &ParentTrigger, padding: f32) -> Obb {
    let (pos, rot) = super::frame(world, host);
    let half = (t.size + PVec3::ONE * padding) * 0.5;
    Obb { center: pos + rot.rotate(t.center), rotation: rot.mul_native(t.rotation), half }
}

/// The trigger's collider in world space: the box, or a mesh collider's hull (never its bounds).
pub(crate) fn shape(world: &World, phys: &Physics, host: Entity, t: &ParentTrigger) -> Option<Geom> {
    let Some(size) = t.mesh else { return Some(Geom::Box(obb(world, host, t, 0.0))) };
    let (pos, rot) = super::frame(world, host);
    if let Some(m) = &t.under {
        let at = (pos + rot.rotate(m.at.0), rot.mul_native(m.at.1));
        return phys.library.mesh_trigger(m.skin, m.center, m.size, m.rotation, at);
    }
    let prefab = world.get::<Networkable>(host)?.prefab_id;
    phys.library.mesh_trigger(prefab, t.center, size, t.rotation, (pos, rot))
}

fn position(world: &World, player: Entity) -> Option<PVec3> {
    world.get::<Transform>(player).map(|tf| PVec3::from(tf.position))
}

/// port: TriggerParentEnclosed.IsInside — `OBB.Contains` of the player's trigger point
/// (`TriggerPoint`: position + `NoClipOffset`) or pivot.
#[crate::probe::hit]
fn is_inside(world: &World, player: Entity, host: Entity, t: &ParentTrigger) -> bool {
    let Some(pos) = position(world, player) else { return false };
    let at = match (t.pivot_point, world.get::<Player>(player)) {
        (true, _) => pos,
        (false, Some(_)) => pos + rsf_antihack::noclip::noclip_offset(),
        (false, None) => crate::entity::bounds::world_bounds(world, player).map_or(pos, |b| b.position),
    };
    let b = obb(world, host, t, t.padding);
    let d = b.rotation.rotate_inv(at - b.center);
    d.x.abs() <= b.half.x && d.y.abs() <= b.half.y && d.z.abs() <= b.half.z
}

fn entity_of(world: &World, owner: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(owner)).copied()
}

/// The players whose server colliders overlap a trigger interested in the player layer.
pub(super) fn overlaps(world: &World, hosts: &[(u64, Entity)]) -> Vec<(Entity, Entity, usize)> {
    let phys = world.resource::<Physics>().clone();
    let mut out = Vec::new();
    for &(_, host) in hosts {
        for (i, t) in super::trigger::triggers(world, host).iter().enumerate() {
            if t.interest_layers & (1 << layer::PLAYER_SERVER) == 0 {
                continue;
            }
            let mut refs = Vec::new();
            phys.world.trigger_overlap(&Volume::Box(obb(world, host, t, 0.0)), &QueryFilter::mask(SERVER_PLAYERS), &mut refs);
            if t.mesh.is_some() && !refs.is_empty() {
                let hull = shape(world, &phys, host, t);
                refs.retain(|r| {
                    let ColliderRef::Dynamic(h) = *r else { return false };
                    hull.as_ref().zip(phys.world.dynamic(h)).is_some_and(|(hull, c)| hull.touches(&c.geom))
                });
            }
            for owner in refs.into_iter().filter_map(|r| phys.world.describe(r).map(|(_, o)| o)) {
                if let Some(p) = entity_of(world, owner) {
                    out.push((p, host, i));
                }
            }
        }
    }
    out
}

/// `BaseEntity.HasEntityInParents`: `e` is `host` or below it.
fn has_in_parents(world: &World, e: Entity, host: Entity) -> bool {
    let id = world.get::<Networkable>(host).map(|n| n.id);
    let mut at = Some(e);
    for _ in 0..8 {
        match at {
            Some(x) if x == host || id.is_some_and(|id| crate::entity::networkable_port::equal_net_id_value(world, x, id)) => return true,
            Some(x) => at = crate::children::parent_of(world, x),
            None => return false,
        }
    }
    false
}

/// `associatedMountable`: the host itself on every prefab that sets one, a vehicle module's vehicle once
/// `BaseVehicleModule.ModuleAdded` ran.
pub(super) fn associated(world: &World, host: Entity, t: &ParentTrigger) -> Option<Entity> {
    t.associated_mountable.as_ref()?;
    Some(crate::vehicle::base_vehicle::vehicle_parent(world, host).unwrap_or(host))
}

/// port: TriggerParent.IsClipping — any collider of the clip mask in the player's `WorldSpaceBounds`; with an
/// `associatedMountable` only another entity's (neither the world's nor its own). TriggerParentElevator.IsClipping
/// (`entities_ignored`: `IgnoreParentEntityColliders`) counts only colliders of no entity.
/// `expensive`: `doExpensivePlayerClippingChecks`, the player's own noclip test has the last word.
#[crate::probe::hit]
pub(super) fn is_clipping(world: &mut World, player: Entity, associated: Option<Entity>, entities_ignored: bool, expensive: bool) -> bool {
    bounds_clip(world, player, associated, entities_ignored) && (entities_ignored || !expensive || player_clips(world, player, associated))
}

/// `TestNoClipping` at the `TriggerPoint`, vehicles blocking outright, past `associated`'s own colliders (its children's block).
fn player_clips(world: &mut World, player: Entity, associated: Option<Entity>) -> bool {
    let from = crate::entity::player_held::trigger_point(world, player);
    let to = from + PVec3::ONE * 0.0001;
    let cfg = world.get_resource_or_init::<crate::entity::antihack::AntiHackConfig>().0.clone();
    let env = crate::entity::antihack_env::ServerEnv::snapshot(world);
    let game = world.resource::<Physics>().game();
    let ignore = associated.and_then(|e| world.get::<Networkable>(e)).map(|n| crate::entity::colliders::owner(n.id));
    match ignore {
        Some(own) => {
            let (radius, back) = (cfg.noclip_radius(), cfg.noclip_backtracking);
            rsf_antihack::dismount::test_no_clipping_ignoring(&game, &env, from, to, radius, back, own, false, false)
        }
        None => rsf_antihack::noclip::test_no_clipping_vehicles(&cfg, &game, &env, from, to),
    }
    .is_some()
}

fn bounds_clip(world: &World, player: Entity, associated: Option<Entity>, entities_ignored: bool) -> bool {
    let Some(b) = crate::entity::bounds::world_bounds(world, player) else { return false };
    let obb = Obb { center: b.position, rotation: b.rotation, half: b.extents };
    let mut refs = Vec::new();
    let phys = world.resource::<Physics>();
    phys.world.overlap(&Volume::Box(obb), &QueryFilter::mask(CLIP_CHECK_MASK), &mut refs);
    if entities_ignored {
        return refs.iter().any(|r| phys.world.describe(*r).is_none_or(|(_, owner)| owner == 0));
    }
    let Some(own) = associated else { return !refs.is_empty() };
    refs.iter().any(|r| {
        let owner = phys.world.describe(*r).and_then(|(_, owner)| entity_of(world, owner));
        owner.is_some_and(|e| crate::vehicle::ballista::pose::root_parent(world, e) != own)
    })
}

/// port: TriggerParent.HasObjUnderFeet — the trace from the pivot (+0.1 up) down the trigger's
/// height + 0.1 hits something that is not the host's.
#[crate::probe::hit]
fn has_obj_under_feet(world: &World, player: Entity, host: Entity, t: &ParentTrigger) -> bool {
    let Some(pos) = position(world, player) else { return false };
    let (_, rot) = super::frame(world, host);
    let down = rot.mul_native(t.rotation).rotate(PVec3::UP * -1.0);
    let me = world.get::<Networkable>(player).map(|n| n.id.0);
    let filter = QueryFilter { mask: UNDER_FEET_MASK, ignore_owner: me, hit_triggers: false };
    let up = if world.get::<Player>(player).is_some() { PVec3::UP } else { crate::entity::bounds::world_frame(world, player).1.rotate(PVec3::UP) };
    let origin = pos + up * 0.1;
    let Some(hit) = world.resource::<Physics>().world.raycast(origin, down, t.height + 0.1, &filter) else { return false };
    !(hit.owner != 0 && entity_of(world, hit.owner).is_some_and(|e| has_in_parents(world, e, host)))
}

/// `BaseEntity.FindTrigger<TriggerParentExclusion>` and its ladder exemption.
/// Gotcha: the job path (`InitialShouldParentChecks`) has the test inverted: it excludes only a climber the trigger ignores.
fn excluded(world: &World, player: Entity, batched: bool) -> bool {
    let inside = super::contacts::inside(world, player);
    let found = inside.iter().find_map(|c| super::trigger::triggers(world, c.host).get(c.trigger).filter(|t| t.kind == Kind::Exclusion));
    found.is_some_and(|t| (t.ignore_if_on_ladder && world.get::<Player>(player).is_some() && crate::entity::standing::on_ladder(world, player)) == batched)
}

/// port: TriggerParent.ShouldParent (+ Enclosed) for a player. Not ported: a mounted player's
/// `associatedMountable.HasValidDismountPosition`.
/// `batched`: RunOnTick's job path, whose clip test is the base one (no virtual `IsClipping`).
#[crate::probe::hit]
pub(super) fn should_parent(world: &mut World, player: Entity, host: Entity, t: &ParentTrigger, bypass_other: bool, batched: bool) -> bool {
    if t.kind == Kind::Exclusion {
        return false;
    }
    let is_player = world.get::<Player>(player).is_some();
    let mounted = world.get::<crate::vehicle::Mounted>(player).is_some();
    let other = super::trigger::current(world, player).is_some_and(|p| p != host);
    if !bypass_other && !t.override_other_triggers && (mounted || other) {
        return false;
    }
    if excluded(world, player, batched) {
        return false;
    }
    if is_player && !t.parent_swimmers && crate::entity::standing::is_swimming(world, player) {
        return false;
    }
    if t.do_clipping_check && !crate::deployable::ctx::is(world, player, "BaseCorpse") {
        let own = associated(world, host, t);
        if is_clipping(world, player, own, t.ignore_entity_colliders && !batched, t.expensive_clipping) {
            return false;
        }
    }
    if t.check_for_obj_under_feet && has_obj_under_feet(world, player, host, t) {
        return false;
    }
    if !is_player {
        return !t.enclosed() || is_inside(world, player, host, t);
    }
    if !t.parent_mounted_players && player_flags::is_mounted(world, player) {
        return false;
    }
    if !t.parent_sleepers && player_flags::is_sleeping(world, player) {
        return false;
    }
    if t.parent_sleepers
        && player_flags::is_server_falling(world, player)
        && !player_flags::is_loading_after_transfer(world, player)
        && !player_flags::is_receiving_snapshot(world, player)
    {
        return false;
    }
    !t.enclosed() || is_inside(world, player, host, t)
}
