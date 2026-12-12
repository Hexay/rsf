//! Entity colliders: a networked entity's prefab colliders, instantiated at its transform into the
//! physics world's dynamic set, owned by its net id (`GamePhysics.Verify`'s `ignoreEntity`).
//! Added on spawn, rebuilt on move, removed on kill.

use bevy_ecs::prelude::*;
use rsf_physics::library::Trs;
use rsf_physics::math::unity::normalize_on_store;
use rsf_physics::{Collider, DynamicHandle, Geom, Owner};

use super::bounds::{rotation_of, scale_of};
use super::{NetId, Networkable, Transform};
use crate::physics::Physics;
use crate::spawn_group::dungeon_cells::DungeonCells;

#[derive(Component, Debug, Default)]
pub struct EntityColliders(pub Vec<DynamicHandle>);

/// The entity's prefab trigger colliders, in the world's trigger set (`QueryFilter::hit_triggers`).
#[derive(Component, Debug, Default)]
pub struct EntityTriggers(pub Vec<DynamicHandle>);

/// `StagedResourceEntity.stage`: which destruction stage's collider meshes the entity has.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ColliderStage(pub usize);

/// The physics owner of an entity's colliders.
pub fn owner(id: NetId) -> Owner {
    id.0
}

/// Entity types whose root Rigidbody (kinematic, not simulated by ours) holds child colliders as
/// compound shapes. TODO: vehicles and siege weapons too, once their replays are checked against it.
const ROOT_BODY: &[&str] = &["JunkPileWater"];
/// Root bodies created at the origin and placed after (a triggered event's spawn).
const MOVED_BODY: &[&str] = &["CargoShip"];

pub fn root_body(info: &crate::truth::PrefabInfo) -> bool {
    ROOT_BODY.iter().any(|t| info.is(t))
}

fn moved_body(world: &World, prefab: u32) -> bool {
    world.get_resource::<crate::truth::Prefabs>().and_then(|p| p.get(prefab)).is_some_and(|i| MOVED_BODY.iter().any(|t| i.is(t)))
}

/// A restored entity's root Rigidbody ([`super::collider_bodies::root_rigidbody`]), kept because the
/// save load runs before the `Prefabs` resource exists; `compound`: [`root_body`].
#[derive(Component, Debug, Clone, Copy)]
pub struct RootBody {
    pub compound: bool,
}

fn on_body(world: &World, e: Entity, prefab: u32) -> bool {
    world.get::<RootBody>(e).is_some_and(|b| b.compound)
        || world.get_resource::<crate::truth::Prefabs>().and_then(|p| p.get(prefab)).is_some_and(root_body)
}

/// Instantiates `e`'s prefab colliders and triggers where it stands (nothing for a prefab without
/// any), then re-places its body children's (`child_colliders`).
pub fn add_colliders(world: &mut World, e: Entity) {
    add_own_colliders(world, e);
    super::child_colliders::follow(world, e);
}

fn add_own_colliders(world: &mut World, e: Entity) {
    let Some(phys) = world.get_resource::<Physics>().cloned() else {
        return;
    };
    let Some(own) = own_parts(world, e, &phys) else { return };
    add_triggers(world, e, &phys, own.triggers);
    if own.parts.is_empty() {
        return;
    }
    let handles = own.parts.into_iter().map(|c| super::collider_bodies::add(world, e, &phys, c)).collect();
    let mut ent = world.entity_mut(e);
    ent.insert(EntityColliders(handles));
    if let Some(s) = own.shape {
        ent.insert(s);
    }
}

pub(super) fn add_triggers(world: &mut World, e: Entity, phys: &Physics, triggers: Vec<Collider>) {
    if !triggers.is_empty() {
        let handles = triggers.into_iter().map(|c| phys.world.add_trigger(c)).collect();
        world.entity_mut(e).insert(EntityTriggers(handles));
    }
}

/// What `add_own_colliders` instantiates for `e` where it stands, not yet in the world.
pub(super) struct OwnParts {
    pub parts: Vec<Collider>,
    pub triggers: Vec<Collider>,
    /// The player capsule's shape, when `parts` is it.
    pub shape: Option<PlayerShape>,
}

pub(super) fn own_parts(world: &World, e: Entity, phys: &Physics) -> Option<OwnParts> {
    let (Some(net), Some(tf)) = (world.get::<Networkable>(e), world.get::<Transform>(e)) else {
        return None;
    };
    let mut parts = Vec::new();
    let ((at, rot), scale, stage) = (super::child_colliders::pose(world, e), scale_of(world, e), world.get::<ColliderStage>(e).map_or(0, |s| s.0));
    let mut triggers = Vec::new();
    phys.library.instantiate_triggers(net.prefab_id, at, rot, scale, owner(net.id), &mut triggers);
    let cells = world.get::<DungeonCells>(e).map(|c| c.0.clone()).unwrap_or_default();
    for &(cell, p) in &cells {
        let (p, q, one) = (p.into(), rsf_physics::math::Quat::IDENTITY, rsf_physics::math::Vec3::ONE);
        phys.library.instantiate_triggers(cell, p, q, one, owner(net.id), &mut triggers);
        phys.library.instantiate_stage(cell, p, q, one, owner(net.id), 0, &mut parts);
    }
    if moved_body(world, net.prefab_id) {
        phys.library.instantiate_moved_body(net.prefab_id, at, rot, scale, owner(net.id), stage, &mut parts);
    } else if on_body(world, e, net.prefab_id) {
        phys.library.instantiate_body(net.prefab_id, at, rot, scale, owner(net.id), stage, &mut parts);
    } else if let Some(keep) = crate::vehicle::conditionals::keep(world, e, &phys.library) {
        let root = Trs { position: at, rotation: normalize_on_store(rot), scale };
        let all = phys.library.prefab(net.prefab_id).unwrap_or_default();
        parts.extend(all.iter().filter(|p| keep(p)).filter_map(|p| phys.library.place_collider(p, &root, None, owner(net.id))));
    } else if let Some(door) = crate::base::door_colliders::parts(world, e, &phys.library) {
        let root = Trs { position: at, rotation: normalize_on_store(rot), scale };
        parts.extend(door.iter().filter_map(|p| phys.library.place_collider(p, &root, None, owner(net.id))));
    } else if let Some(posed) = crate::deployable::electric::target_colliders::parts(world, e, &phys.library).or_else(|| crate::vehicle::crane_colliders::parts(world, e, &phys.library)) {
        let root = Trs { position: at, rotation: normalize_on_store(rot), scale };
        parts.extend(posed.iter().filter_map(|p| phys.library.place_collider(p, &root, None, owner(net.id))));
    } else if let Some(keep) = crate::deployable::elevator::colliders::keep(world, e, &phys.library) {
        let root = Trs { position: at, rotation: normalize_on_store(rot), scale };
        let all = phys.library.prefab(net.prefab_id).unwrap_or_default();
        parts.extend(all.iter().enumerate().filter(|(i, p)| keep(*i, p)).filter_map(|(_, p)| phys.library.place_collider(p, &root, None, owner(net.id))));
    } else if let Some(keep) = crate::vehicle::balloon_colliders::keep(world, e, &phys.library) {
        let root = Trs { position: at, rotation: normalize_on_store(rot), scale };
        let all = phys.library.prefab(net.prefab_id).unwrap_or_default();
        parts.extend(all.iter().enumerate().filter(|(i, p)| keep(*i, p)).filter_map(|(_, p)| phys.library.place_collider(p, &root, None, owner(net.id))));
    } else {
        phys.library.instantiate_stage(net.prefab_id, at, rot, scale, owner(net.id), stage, &mut parts);
    }
    let root = Trs { position: at, rotation: normalize_on_store(rot), scale };
    parts.extend(crate::deep_sea_terrain::runtime_parts(net.prefab_id).iter().filter_map(|p| phys.library.place_collider(p, &root, None, owner(net.id))));
    let is_player = net.prefab_id == super::player::PLAYER_PREFAB || crate::npc::is(world, e);
    let mut shape = None;
    if parts.is_empty() && is_player {
        let s = world.get::<PlayerShape>(e).copied().unwrap_or_else(|| PlayerShape::of(world, e));
        parts.push(player_collider(s, tf.position.into(), owner(net.id)));
        shape = Some(s);
    }
    let corpse = world
        .get_resource::<crate::combat::data::CombatData>()
        .and_then(|d| d.corpses.get(&net.prefab_id));
    if let Some(b) = corpse.filter(|_| parts.is_empty()) {
        parts.push(b.collider(tf.position.into(), rotation_of(world, e), owner(net.id)));
    }
    Some(OwnParts { parts, triggers, shape })
}

/// `BasePlayer.playerCollider`'s `CapsuleColliderInfo` as its last `RefreshColliderSize` set it
/// (`PreInitShared`). Kept across moves; dropped with the collider (`DisablePlayerCollider`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerShape {
    Standing,
    Crawling,
    LyingDown,
}

impl PlayerShape {
    /// port: BasePlayer.RefreshColliderSize's choice — mounted: standing (TODO: a seat's
    /// `customPlayerCollider`); incapacitated or asleep: lying down; crawling. TODO: ducked or
    /// swimming (1.5 m), refreshed every 0.25 ± 0.05 s for connected players.
    #[crate::probe::hit]
    pub fn of(world: &World, e: Entity) -> Self {
        use crate::combat::wounded::{INCAPACITATED, WOUNDED};
        let flags = world.get::<super::player::Player>(e).map_or(0, |p| p.flags);
        if world.get::<crate::vehicle::Mounted>(e).is_some() {
            Self::Standing
        } else if flags & (INCAPACITATED | super::player::flags::SLEEPING) != 0 {
            Self::LyingDown
        } else if flags & WOUNDED != 0 {
            Self::Crawling
        } else {
            Self::Standing
        }
    }
}

/// `BasePlayer.nextColliderRefreshTime`, on the invoke clock (`determinism::start::time`).
#[derive(Component, Debug, Clone, Copy)]
pub struct ColliderRefresh(f32);

/// RefreshColliderSize's gate: forced, or the collider is enabled and its refresh is due; then
/// the next is `0.25 ± 0.05` s on.
pub fn refresh_due(world: &mut World, e: Entity, forced: bool) -> bool {
    let enabled = world.get::<EntityColliders>(e).is_some();
    refresh_due_with(world, e, forced, enabled)
}

/// refresh_due for a collider whose `enabled` the caller knows (bots: always, without ours' body).
pub fn refresh_due_with(world: &mut World, e: Entity, forced: bool, enabled: bool) -> bool {
    let now = crate::determinism::start::time(world);
    let due = enabled && world.get::<ColliderRefresh>(e).is_none_or(|r| now >= r.0);
    if !forced && !due {
        return false;
    }
    let next = now + 0.25 + crate::rand::unpinned_range(world, "BasePlayer.RefreshColliderSize", -0.05, 0.05);
    world.entity_mut(e).insert(ColliderRefresh(next));
    true
}

/// port: BasePlayer.RefreshColliderSize(bool,bool?) (forced) — the shape for the player's state now, if its
/// collider is enabled.
#[crate::probe::hit]
pub fn refresh_player_collider(world: &mut World, e: Entity) {
    refresh_due(world, e, true);
    set_player_shape(world, e);
}

/// RefreshColliderSize's shape part.
pub fn set_player_shape(world: &mut World, e: Entity) {
    let shape = PlayerShape::of(world, e);
    if world.get::<EntityColliders>(e).is_none() || world.get::<PlayerShape>(e) == Some(&shape) {
        return;
    }
    world.entity_mut(e).insert(shape);
    move_colliders(world, e);
}

/// port: BasePlayer.EnablePlayerCollider — `playerCollider` is disabled in the prefab (so the
/// bake has none) and enabled at runtime on `Player (Server)`. Standing: the prefab's capsule (radius
/// 0.5, height 1.8, centre 0.9); `PreInitShared` derives the others from its radius: crawling
/// (height = radius, centre = radius), lying down (height 0, radius − 0.1, centre radius − 0.1).
#[crate::probe::hit]
fn player_collider(shape: PlayerShape, at: rsf_physics::Vec3, owner: Owner) -> Collider {
    let r = rsf_antihack::PLAYER_RADIUS;
    // (radius, lower and upper sphere centres): a capsule shorter than 2r is a sphere at its centre.
    let (radius, lo, hi) = match shape {
        PlayerShape::Standing => (r, r, rsf_antihack::player_height(false) - r),
        PlayerShape::Crawling => (r, r, r),
        PlayerShape::LyingDown => (r - 0.1, r - 0.1, r - 0.1),
    };
    Collider {
        geom: Geom::Capsule {
            a: at + rsf_physics::Vec3::UP * lo,
            b: at + rsf_physics::Vec3::UP * hi,
            radius,
            physx: None,
        },
        layer: rsf_physics::layers::layer::PLAYER_SERVER,
        px: None,
        owner,
    }
}

/// A collider disabled in the prefab (so not in the bake) that the entity's code enables at
/// runtime and keeps placed itself (`vehicle::ballista::collider`); dropped on kill with the rest.
#[derive(Component, Debug)]
pub struct ToggledCollider(pub DynamicHandle);

/// Drops the entity's prefab and toggled colliders.
pub fn remove_colliders(world: &mut World, e: Entity) {
    remove_prefab_colliders(world, e);
    world.entity_mut(e).remove::<PlayerShape>();
    let Some(ToggledCollider(h)) = world.entity_mut(e).take::<ToggledCollider>() else { return };
    if let Some(phys) = world.get_resource::<Physics>() {
        phys.world.remove_dynamic(h);
    }
}

pub fn remove_prefab_colliders(world: &mut World, e: Entity) {
    let solids = world.entity_mut(e).take::<EntityColliders>();
    let triggers = world.entity_mut(e).take::<EntityTriggers>();
    if let Some(phys) = world.get_resource::<Physics>() {
        for h in solids.into_iter().flat_map(|s| s.0) {
            phys.world.remove_dynamic(h);
        }
        for h in triggers.into_iter().flat_map(|t| t.0) {
            phys.world.remove_trigger(h);
        }
    }
}

/// The prefab colliders and triggers instantiated again (after a change to what they include).
pub fn rebuild_colliders(world: &mut World, e: Entity) {
    remove_prefab_colliders(world, e);
    add_colliders(world, e);
}

/// After a transform change: the prefab colliders and triggers follow (rebuilt; entities have few
/// parts), a Rigidbody's colliders moved in place (`collider_bodies::move_in_place`).
pub fn move_colliders(world: &mut World, e: Entity) {
    if world.get::<EntityColliders>(e).is_some() || world.get::<EntityTriggers>(e).is_some() {
        if super::collider_bodies::move_in_place(world, e) {
            return super::child_colliders::follow(world, e);
        }
        remove_prefab_colliders(world, e);
        add_colliders(world, e);
    }
}
