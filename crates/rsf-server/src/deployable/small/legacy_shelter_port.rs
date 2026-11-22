//! `LegacyShelter` / `LegacyShelterDoor` (LegacyShelter.cs, LegacyShelterDoor.cs): the per-player
//! shelter list, the door/shelter shared health and the interaction-gated decay. Breadth pass:
//! unwired; entities are net ids, engine calls are [`ShelterEffect`]s.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::LegacyShelter as ProtoLegacyShelter;

/// `LegacyShelter.FpShelterDefault`.
pub const FP_SHELTER_DEFAULT: i32 = 1;
/// `GetEntityDecayDuration`'s no-decay window since the door was last used (s).
pub const INTERACT_GRACE: f32 = 64800.0;

/// `LegacyShelter.sheltersPerPlayer` (net ids, list order) and `max_shelters`.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct SheltersPerPlayer {
    pub lists: HashMap<u64, Vec<u64>>,
    pub max_shelters: i32,
}

impl Default for SheltersPerPlayer {
    fn default() -> Self {
        Self { lists: HashMap::new(), max_shelters: 1 }
    }
}

/// `LegacyShelter`'s server fields.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LegacyShelterState {
    pub net_id: u64,
    /// `childDoorInstance.uid` (0 = unset).
    pub child_door: u64,
    pub entity_privilege: u64,
    pub last_shelter_decay_tick: f32,
    pub last_interacted_with_door: f32,
    pub shelter_owner_id: u64,
    /// `decayReference`: the prefab's `Decay` duration (None = no attribute / not looked up).
    pub decay_duration: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShelterEffect {
    /// `BasePlayer.FindByID(id)?.SendRespawnOptions()`.
    SendRespawnOptions(u64),
    /// `door.SetHealth(health)` / `shelter.SetHealth(health)`.
    SetHealth { target: u64, health_bits: u32 },
    /// `target.ProtectedHurt(info)` (the other half's `base.Hurt` with `HitEntity` = itself).
    ProtectedHurt(u64),
    /// `BaseLock.CanRemove = false` on the child lock.
    LockCannotRemove(u64),
    /// `Setup(child)` (the included door outside a save load).
    Setup(u64),
    /// `value[0].Kill(DestroyMode.Gib)`.
    KillGib(u64),
}

/// port: LegacyShelter.GetShelterCount
#[crate::probe::hit]
pub fn get_shelter_count(list: &SheltersPerPlayer, user_id: u64) -> i32 {
    if user_id == 0 {
        return 0;
    }
    list.lists.get(&user_id).map_or(0, |v| v.len() as i32)
}

/// port: LegacyShelter.IsShelterInList — vanilla tests its own null `out` before the loop: never found.
#[crate::probe::hit]
pub fn is_shelter_in_list(_shelters: &[u64], _net_id: u64) -> Option<u64> {
    None
}

/// port: LegacyShelter.AddToShelterList — adds every time ([`is_shelter_in_list`]).
#[crate::probe::hit]
pub fn add_to_shelter_list(list: &mut SheltersPerPlayer, id: u64, net_id: u64) {
    let v = list.lists.entry(id).or_default();
    if is_shelter_in_list(v, net_id).is_none() {
        v.push(net_id);
    }
}

/// `Planner.CanBuildResult`: (result, phrase token, `{0}/{1}` arguments).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanBuildResult {
    pub result: bool,
    pub phrase: &'static str,
    pub arguments: Option<[String; 2]>,
}

/// port: LegacyShelter.CanBuildShelter — `is_shelter` = the construction's prefab is a shelter.
#[crate::probe::hit]
pub fn can_build_shelter(list: &SheltersPerPlayer, user_id: u64, is_shelter: bool) -> Option<CanBuildResult> {
    if !is_shelter {
        return None;
    }
    let mut num = 1;
    if let Some(v) = list.lists.get(&user_id) {
        num = v.len() as i32 + 1;
        if v.len() as i32 >= list.max_shelters {
            return Some(CanBuildResult { result: false, phrase: "shelter_limit_reached", arguments: None });
        }
    }
    Some(CanBuildResult {
        result: true,
        phrase: "shelter_limit_update",
        arguments: Some([num.to_string(), list.max_shelters.to_string()]),
    })
}

/// port: LegacyShelter.DoServerDestroy — after the base's: `List.Remove` drops the first match.
#[crate::probe::hit]
pub fn do_server_destroy(s: &LegacyShelterState, list: &mut SheltersPerPlayer) -> Vec<ShelterEffect> {
    let Some(v) = list.lists.get_mut(&s.shelter_owner_id) else { return Vec::new() };
    if let Some(i) = v.iter().position(|&n| n == s.net_id) {
        v.remove(i);
    }
    vec![ShelterEffect::SendRespawnOptions(s.shelter_owner_id)]
}

/// port: LegacyShelter.OnPlaced — over the limit the oldest shelter gibs.
#[crate::probe::hit]
pub fn on_placed(s: &mut LegacyShelterState, list: &mut SheltersPerPlayer, user_id: u64) -> Vec<ShelterEffect> {
    let mut out = Vec::new();
    if let Some(v) = list.lists.get(&user_id)
        && v.len() as i32 >= list.max_shelters
    {
        out.push(ShelterEffect::KillGib(v[0]));
    }
    s.shelter_owner_id = user_id;
    add_to_shelter_list(list, user_id, s.net_id);
    out.push(ShelterEffect::SendRespawnOptions(user_id));
    out
}

/// port: LegacyShelter.Load — server only.
#[crate::probe::hit]
pub fn load(s: &mut LegacyShelterState, list: &mut SheltersPerPlayer, msg: Option<&ProtoLegacyShelter>) -> Vec<ShelterEffect> {
    let Some(m) = msg else { return Vec::new() };
    s.shelter_owner_id = m.owner_id;
    s.child_door = m.door_id.0;
    s.last_interacted_with_door = m.time_since_interacted;
    add_to_shelter_list(list, s.shelter_owner_id, s.net_id);
    if list.max_shelters == FP_SHELTER_DEFAULT { vec![ShelterEffect::SendRespawnOptions(s.shelter_owner_id)] } else { Vec::new() }
}

/// port: LegacyShelter.Save
#[crate::probe::hit]
pub fn save(s: &LegacyShelterState) -> ProtoLegacyShelter {
    ProtoLegacyShelter {
        door_id: NetworkableId(s.child_door),
        time_since_interacted: s.last_interacted_with_door,
        owner_id: s.shelter_owner_id,
    }
}

/// port: LegacyShelter.HasInteracted
#[crate::probe::hit]
pub fn has_interacted(s: &mut LegacyShelterState) {
    s.last_interacted_with_door = 0.0;
}

/// port: LegacyShelter.GetChildDoor — `is_valid` = the door ref resolves to a live entity.
#[crate::probe::hit]
pub fn get_child_door(s: &LegacyShelterState, is_valid: impl Fn(u64) -> bool) -> Option<u64> {
    (s.child_door != 0 && is_valid(s.child_door)).then_some(s.child_door)
}

/// port: LegacyShelter.UpdateDoorHp — the door takes the shelter's health.
#[crate::probe::hit]
pub fn update_door_hp(s: &LegacyShelterState, health: f32, is_valid: impl Fn(u64) -> bool) -> Option<ShelterEffect> {
    get_child_door(s, is_valid).map(|d| ShelterEffect::SetHealth { target: d, health_bits: health.to_bits() })
}

/// port: LegacyShelter.DecayTick — after `DecayEntity.DecayTick`: door-interaction time advances by
/// the scaled elapsed time; `decay_scale` = `ConVar.Decay.scale`.
#[crate::probe::hit]
pub fn decay_tick(s: &mut LegacyShelterState, now: f32, decay_scale: f32, health: f32, is_valid: impl Fn(u64) -> bool) -> Option<ShelterEffect> {
    let num = now - s.last_shelter_decay_tick;
    s.last_shelter_decay_tick = now;
    let num2 = (f64::from(num) * f64::from(decay_scale)) as f32;
    s.last_interacted_with_door = (f64::from(s.last_interacted_with_door) + f64::from(num2)) as f32;
    update_door_hp(s, health, is_valid)
}

/// port: LegacyShelter.SetupDecay — `prefab_decay_duration` = `PrefabAttribute.server.Find<Decay>(prefabID)?.GetDecayDuration(this)`.
#[crate::probe::hit]
pub fn setup_decay(s: &mut LegacyShelterState, prefab_decay_duration: Option<f32>) {
    s.decay_duration = prefab_decay_duration;
}

/// port: LegacyShelter.GetEntityDecayDuration — no decay within [`INTERACT_GRACE`] of the door's last use.
#[crate::probe::hit]
pub fn get_entity_decay_duration(s: &mut LegacyShelterState, prefab_decay_duration: impl FnOnce() -> Option<f32>) -> f32 {
    if s.last_interacted_with_door < INTERACT_GRACE {
        return f32::MAX;
    }
    if s.decay_duration.is_none() {
        setup_decay(s, prefab_decay_duration());
    }
    s.decay_duration.unwrap_or(f32::MAX)
}

/// port: LegacyShelter.Hurt — after `base.Hurt(info)` the door takes the same hit.
#[crate::probe::hit]
pub fn hurt(s: &LegacyShelterState, is_valid: impl Fn(u64) -> bool) -> Option<ShelterEffect> {
    get_child_door(s, is_valid).map(ShelterEffect::ProtectedHurt)
}

/// Prefab ids `OnChildAdded` compares against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShelterPrefabs {
    pub included_door: u32,
    pub small_privilege: u32,
}

/// port: LegacyShelter.OnChildAdded — after the base's; `loading_save` = `Rust.Application.isLoadingSave`.
#[crate::probe::hit]
pub fn on_child_added(s: &mut LegacyShelterState, p: ShelterPrefabs, child: u64, child_prefab: u32, loading_save: bool) -> Option<ShelterEffect> {
    let mut out = None;
    if child_prefab == p.included_door && !loading_save {
        out = Some(ShelterEffect::Setup(child));
    }
    if child_prefab == p.small_privilege {
        s.entity_privilege = child;
    }
    out
}

/// What `LegacyShelter.Setup` does to the door and its new lock, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupStep {
    /// `EntityPrivilege.AddPlayer(owner)` when the owner is online.
    AddPrivilegePlayer(u64),
    /// `door.SetupDoor(this)`, `door.OwnerID = owner`, `door.SetMaxHealth(MaxHealth())`.
    SetupDoor { door: u64, owner: u64 },
    UpdateDoorHp,
    /// `includedLockPrefab` created, parented to the door's lock slot, `OwnerID`, `OnDeployed(door,
    /// owner?)`, spawned, `CanRemove = false`, `door.SetSlot(Lock, lock)`.
    SpawnLock { door: u64, owner: u64 },
}

/// port: LegacyShelter.Setup — `owner_online` = `BasePlayer.FindByID(shelterOwnerID) != null`.
#[crate::probe::hit]
pub fn setup(s: &mut LegacyShelterState, door: u64, owner_online: bool) -> Vec<SetupStep> {
    s.child_door = door;
    let owner = s.shelter_owner_id;
    let mut out = Vec::new();
    if owner_online {
        out.push(SetupStep::AddPrivilegePlayer(owner));
    }
    out.push(SetupStep::SetupDoor { door, owner });
    out.push(SetupStep::UpdateDoorHp);
    out.push(SetupStep::SpawnLock { door, owner });
    out
}

/// `LegacyShelterDoor`'s server fields.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LegacyShelterDoorState {
    /// `shelter` (`SetupDoor`).
    pub shelter: Option<u64>,
}

/// port: LegacyShelterDoor.DecayTick — empty: the door never decays on its own.
#[crate::probe::hit]
pub fn door_decay_tick(_force: bool) {}

/// port: LegacyShelterDoor.ProtectedHurt
/// port: LegacyShelter.ProtectedHurt
/// — `info.HitEntity = this`, then the base `Hurt` (the caller's).
#[crate::probe::hit]
pub fn protected_hurt(this: u64) -> u64 {
    this
}

/// port: LegacyShelterDoor.Hurt — only through the parented shelter.
#[crate::probe::hit]
pub fn door_hurt(d: &LegacyShelterDoorState, has_parent: bool) -> Option<ShelterEffect> {
    d.shelter.filter(|_| has_parent).map(ShelterEffect::ProtectedHurt)
}

/// port: LegacyShelterDoor.OnChildAdded — after the base's: a loaded lock can't be removed.
#[crate::probe::hit]
pub fn door_on_child_added(included_lock: u32, child: u64, child_prefab: u32, child_valid: bool, loading_save: bool) -> Option<ShelterEffect> {
    (loading_save && child_prefab == included_lock && child_valid).then_some(ShelterEffect::LockCannotRemove(child))
}

/// port: LegacyShelterDoor.UpdateShelterHp
#[crate::probe::hit]
pub fn update_shelter_hp(d: &LegacyShelterDoorState, has_parent: bool, health: f32) -> Option<ShelterEffect> {
    d.shelter.filter(|_| has_parent).map(|t| ShelterEffect::SetHealth { target: t, health_bits: health.to_bits() })
}
