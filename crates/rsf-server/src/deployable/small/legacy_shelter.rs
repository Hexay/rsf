//! `LegacyShelter` and its door wired onto [`legacy_shelter_port`](super::legacy_shelter_port): the owner list,
//! the door/shelter shared health, the door-use decay clock, Save/Load.
//! The children themselves come from the prefab's child template (`children::spawn`), which calls
//! [`before_child_spawn`] and [`on_child_added`] for `Setup`'s parts.
//! TODO(exact): `GetEntityBuildingPrivilege` (building blocked by the shelter's EntityPrivilege), see
//! `privilege::cache_port`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, PlayerNameID};
use rsf_proto::generated::unityengine::Vector3;

use super::legacy_shelter_port::{self as port, LegacyShelterDoorState, LegacyShelterState, SetupStep, ShelterEffect, ShelterPrefabs, SheltersPerPlayer};
use crate::combat::health_port::set_health_and_send;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::{base_hurt, die};
use crate::combat::state::{health, is_dead};
use crate::combat::structure::scale_damage;
use crate::deployable::ctx::{self, net_id as id_of};
use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, NetworkDirty, Networkable};

/// `LegacyShelter`'s server fields; on shelters only, from their spawn.
#[derive(Component, Debug, Clone, Copy)]
pub struct LegacyShelter(pub LegacyShelterState);

fn by_id(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

fn state(world: &World, e: Entity) -> Option<LegacyShelterState> {
    world.get::<LegacyShelter>(e).map(|s| s.0)
}

fn max_shelters(world: &World) -> i32 {
    world
        .get_resource::<crate::conn::replicated::ReplicatedVars>()
        .and_then(|v| v.0.iter().find(|(k, _)| k == "legacyshelter.max_shelters"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(port::FP_SHELTER_DEFAULT)
}

fn with_list<R>(world: &mut World, f: impl FnOnce(&mut SheltersPerPlayer) -> R) -> R {
    let max = max_shelters(world);
    let list = &mut world.resource_mut::<NetIndex>().into_inner().1.shelters;
    list.max_shelters = max;
    f(list)
}

fn apply(world: &mut World, effects: impl IntoIterator<Item = ShelterEffect>) {
    for effect in effects {
        match effect {
            ShelterEffect::SendRespawnOptions(user) => {
                if let Some(p) = crate::entity::admission::viewer_of(world, user) {
                    crate::entity::loading::send_respawn_options(world, p);
                }
            }
            ShelterEffect::SetHealth { target, health_bits } => {
                if let Some(t) = by_id(world, target) {
                    set_health_and_send(world, t, f32::from_bits(health_bits));
                }
            }
            ShelterEffect::KillGib(id) => {
                if let Some(t) = by_id(world, id) {
                    crate::entity::kill::kill_mode(world, t, rsf_net::DestroyMode::GIB);
                }
            }
            // `hurt`, `before_child_spawn`, `on_child_added` and `cannot_remove` run these
            ShelterEffect::ProtectedHurt(_) | ShelterEffect::LockCannotRemove(_) | ShelterEffect::Setup(_) => {}
        }
    }
}

/// `OnPlaced`, before the shelter's `ServerInit`.
pub fn on_placed(world: &mut World, e: Entity, player: Entity) {
    if !ctx::is(world, e, "LegacyShelter") {
        return;
    }
    let user = world.get::<Player>(player).map_or(0, |p| p.userid);
    let mut s = LegacyShelterState { net_id: id_of(world, e), ..Default::default() };
    let oldest = with_list(world, |l| l.lists.get(&user).filter(|v| v.len() as i32 >= l.max_shelters).and_then(|v| v.first().copied()));
    // the killed shelter's DoServerDestroy sees the list without the new one
    apply(world, oldest.map(ShelterEffect::KillGib));
    let effects = with_list(world, |l| port::on_placed(&mut s, l, user));
    world.entity_mut(e).insert(LegacyShelter(s));
    apply(world, effects.into_iter().filter(|x| !matches!(x, ShelterEffect::KillGib(_))));
}

/// `Load` of a saved shelter, or a fresh one nobody placed (`entity.spawn`: no owner).
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "LegacyShelter") || world.get::<LegacyShelter>(e).is_some() {
        return;
    }
    let mut s = LegacyShelterState { net_id: id_of(world, e), ..Default::default() };
    let saved = world.get::<Restored>(e).and_then(|r| r.0.legacy_shelter.as_deref()).cloned();
    let effects = with_list(world, |l| port::load(&mut s, l, saved.as_ref()));
    world.entity_mut(e).insert(LegacyShelter(s));
    apply(world, effects);
}

/// port: LegacyShelter.PostServerLoad — the door's max health is its prefab's, equal to the shelter's.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    // Gotcha: no query here: it would register the component in worlds without a shelter and shift later ids.
    let mut all: Vec<u64> = world.resource::<NetIndex>().1.shelters.lists.values().flatten().copied().collect();
    all.sort_unstable();
    for id in all {
        if let Some(e) = by_id(world, id) {
            update_door_hp(world, e);
        }
    }
}

pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(s) = state(world, e) {
        msg.legacy_shelter = Some(Box::new(port::save(&s)));
    }
    if let Some(p) = msg.building_privilege.as_deref_mut().filter(|_| ctx::is(world, e, "EntityPrivilege")) {
        p.users = crate::entity::msg_pool::pooled_name_ids(world, p.users.iter().map(|u| u.userid));
    }
}

/// `DoServerDestroy` past the base's (its children are gone).
pub fn do_server_destroy(world: &mut World, e: Entity) {
    let Some(s) = state(world, e) else { return };
    let effects = with_list(world, |l| port::do_server_destroy(&s, l));
    apply(world, effects);
}

fn shelter_door(world: &World, e: Entity) -> Option<Entity> {
    port::get_child_door(&state(world, e)?, |id| by_id(world, id).is_some()).and_then(|id| by_id(world, id))
}

fn is_door(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "LegacyShelterDoor")
}

/// A shelter door's shelter (`HasParent() && shelter != null`).
pub fn shelter_of(world: &World, door: Entity) -> Option<Entity> {
    if !is_door(world, door) {
        return None;
    }
    crate::children::parent_of(world, door).filter(|&s| world.get::<LegacyShelter>(s).is_some())
}

fn door_state(world: &World, door: Entity) -> LegacyShelterDoorState {
    LegacyShelterDoorState { shelter: shelter_of(world, door).map(|s| id_of(world, s)) }
}

/// Whether the lock sits on a shelter's door: `Setup` and a load both clear its `CanRemove`.
pub fn cannot_remove(world: &World, lock: Entity) -> bool {
    crate::children::parent_of(world, lock).is_some_and(|d| is_door(world, d))
}

/// `Setup`'s parts for a template child between its `ServerInit` and its first snapshot: the owner
/// authorized on the privilege, the lock's owner and `OnDeployed`.
pub fn before_child_spawn(world: &mut World, e: Entity, parent: Entity) {
    if ctx::is(world, e, "EntityPrivilege") {
        let Some(owner) = state(world, parent).map(|s| s.shelter_owner_id) else { return };
        if crate::entity::admission::viewer_of(world, owner).is_some()
            && let Some(mut r) = world.get_mut::<Restored>(e)
        {
            r.0.building_privilege.get_or_insert_default().users.push(PlayerNameID { userid: owner, ..Default::default() });
        }
    } else if is_door(world, parent) && ctx::is(world, e, "KeyLock") {
        let owner = shelter_of(world, parent).and_then(|s| state(world, s)).map_or(0, |s| s.shelter_owner_id);
        if let Some(mut l) = world.get_mut::<crate::base::lock::LockState>(e) {
            l.owner = owner;
        }
        let queued = world.get::<NetworkDirty>(e).is_some();
        let player = crate::entity::admission::viewer_of(world, owner);
        crate::base::key_lock::on_deployed(world, e, player);
        // Before Spawn, KeyLock.Lock's SendNetworkUpdate reaches nobody.
        if !queued {
            world.entity_mut(e).remove::<NetworkDirty>();
        }
    }
}

/// `OnChildAdded` of a spawned template child. The lock follows as the template's next child.
pub fn on_child_added(world: &mut World, parent: Entity, child: Entity) {
    if is_door(world, parent) && ctx::is(world, child, "BaseLock") {
        let id = NetId(id_of(world, child));
        return crate::base::slots::set_slot(world, parent, crate::base::slots::LOCK, Some(id));
    }
    let Some(mut s) = state(world, parent) else { return };
    let (child_id, child_prefab) = world.get::<Networkable>(child).map_or((0, 0), |n| (n.id.0, n.prefab_id));
    let prefabs = ShelterPrefabs {
        included_door: if is_door(world, child) { child_prefab } else { 0 },
        small_privilege: if ctx::is(world, child, "EntityPrivilege") { child_prefab } else { 0 },
    };
    let setup = port::on_child_added(&mut s, prefabs, child_id, child_prefab, false);
    let steps = if let Some(ShelterEffect::Setup(door)) = setup { port::setup(&mut s, door, false) } else { Vec::new() };
    if let Some(mut c) = world.get_mut::<LegacyShelter>(parent) {
        c.0 = s;
    }
    for step in steps {
        match step {
            SetupStep::SetupDoor { owner, .. } if owner != 0 => crate::deployable::signs::access::set_owner(world, child, owner),
            SetupStep::UpdateDoorHp => update_door_hp(world, parent),
            _ => {}
        }
    }
}

fn update_door_hp(world: &mut World, e: Entity) {
    let Some(s) = state(world, e) else { return };
    let effect = port::update_door_hp(&s, health(world, e), |id| by_id(world, id).is_some());
    apply(world, effect);
}

/// `OnRepair` / `OnRepairFinished`: the other half takes the health.
pub fn on_repair(world: &mut World, e: Entity) {
    if is_door(world, e) {
        let effect = port::update_shelter_hp(&door_state(world, e), true, health(world, e));
        apply(world, effect);
    } else {
        update_door_hp(world, e);
    }
}

/// port: LegacyShelterDoor.OnPlayerOpenedDoor
#[crate::probe::hit]
pub fn on_player_opened_door(world: &mut World, door: Entity) {
    if let Some(mut s) = shelter_of(world, door).and_then(|s| world.get_mut::<LegacyShelter>(s)) {
        port::has_interacted(&mut s.0);
    }
}

/// Whether `e`'s `DecayTick` is the door's empty override.
pub fn skips_decay(world: &World, e: Entity) -> bool {
    let door = is_door(world, e);
    if door {
        port::door_decay_tick(false);
    }
    door
}

/// `LegacyShelter.DecayTick` past the base's.
pub fn decay_tick(world: &mut World, e: Entity) {
    let Some(mut s) = state(world, e) else { return };
    let now = crate::determinism::start::time(world);
    let scale = world.resource::<crate::config::ServerConfig>().upkeep.scale;
    let effect = port::decay_tick(&mut s, now, scale, health(world, e), |id| by_id(world, id).is_some());
    if let Some(mut c) = world.get_mut::<LegacyShelter>(e) {
        c.0 = s;
    }
    apply(world, effect);
}

/// `GetEntityDecayDuration`: a shelter's, else `base` (the prefab's `Decay`).
pub fn decay_duration(world: &mut World, e: Entity, base: f32) -> f32 {
    match world.get_mut::<LegacyShelter>(e) {
        Some(mut s) => port::get_entity_decay_duration(&mut s.0, || Some(base)),
        None => base,
    }
}

/// Where a hit on a shelter door goes: its shelter, or nowhere without one. `None`: not such a door.
pub fn hurt_owner(world: &World, e: Entity) -> Option<Option<Entity>> {
    is_door(world, e).then(|| port::door_hurt(&door_state(world, e), true).and_then(|_| shelter_of(world, e)))
}

/// `ProtectedHurt` of either half. Whether it died.
pub fn protected_hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    if is_dead(world, e) {
        return false;
    }
    port::protected_hurt(id_of(world, e));
    info.hit_entity = Some(e);
    base_hurt(world, e, info, |w, i| scale_damage(w, e, i)) && die(world, e)
}

/// `LegacyShelter.Hurt` past the base's: a surviving shelter's door takes the same hit.
pub fn hurt(world: &mut World, e: Entity, info: &mut HitInfo) {
    let Some(s) = state(world, e) else { return };
    if port::hurt(&s, |id| by_id(world, id).is_some()).is_some()
        && let Some(door) = shelter_door(world, e)
        && protected_hurt(world, door, info)
    {
        crate::melee::on_died(world, door, info);
    }
}

/// `LegacyShelterDoor.OnDied` past the base's, which killed the door: the `shelter` it had dies too.
/// A shelter's own OnDied has no door left to kill.
pub fn door_died(world: &mut World, shelter: Option<Entity>) {
    if let Some(s) = shelter.filter(|&s| world.get_entity(s).is_ok() && !is_dead(world, s))
        && die(world, s)
    {
        crate::melee::on_died(world, s, &HitInfo::default());
    }
}

/// `BasePlayer.Save`'s `shelterCount`.
pub fn count(world: &World, user: u64) -> i32 {
    port::get_shelter_count(&world.resource::<NetIndex>().1.shelters, user)
}

/// `RespawnInformation.shelterPositions` (only while `max_shelters` is the default).
pub fn positions(world: &World, user: u64) -> Vec<Vector3> {
    if max_shelters(world) != port::FP_SHELTER_DEFAULT {
        return Vec::new();
    }
    let ids = world.resource::<NetIndex>().1.shelters.lists.get(&user).map_or(&[][..], Vec::as_slice);
    ids.iter()
        .filter_map(|&id| crate::entity::bounds::position(world, by_id(world, id)?))
        .map(|p| Vector3 { x: p.x, y: p.y, z: p.z })
        .collect()
}
