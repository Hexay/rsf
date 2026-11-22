//! Small one-off virtuals: `CCTV_RC.ShouldInheritNetworkGroup`, `HorseModifiers.SendNetworkUpdateIfDirty`,
//! `LargeShredder`'s shred clock (LargeShredder.cs:45-200). Breadth pass: unwired.

use crate::base::flags::RESERVED10;

/// port: CCTV_RC.ShouldInheritNetworkGroup — never on a cargo ship; else `base` (the caller's value).
#[crate::probe::hit]
pub fn cctv_should_inherit_network_group(is_on_cargo_ship: bool, base: bool) -> bool {
    !is_on_cargo_ship && base
}

/// port: HorseModifiers.SendNetworkUpdateIfDirty — true = `horse.SendNetworkUpdate()`; the flag clears.
#[crate::probe::hit]
pub fn horse_send_network_update_if_dirty(dirty: &mut bool) -> bool {
    std::mem::take(dirty)
}

/// `LargeShredder`'s shred state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shredder {
    pub flags: i32,
    pub is_shredding: bool,
    /// `realtimeSinceStartup` at the start.
    pub shred_start_time: f32,
    pub prev_delta: f32,
    pub shred_duration_position: f32,
    pub shred_duration_rotation: f32,
}

/// One `ServerUpdate`'s outcome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShredStep {
    Idle,
    /// The rail and the shredded entity move: `t` (position lerp), `t2` (rotation lerp).
    Shred {
        t: f32,
        t2: f32,
        /// 1.5 s in: the vehicle's mounted players / a scrap heli's unmounted children take 999 blunt.
        hurt_riders: bool,
        /// 5 s in: `CreateShredResources`, kill the entity, stop (`SetShredding(false)`).
        finished: bool,
    },
}

/// port: LargeShredder.ServerUpdate — the flag (`Reserved10` = shredding, true = it changed:
/// a network update) and the clock. TODO(exact): the rail lerp / `LookRotation`, the shredded
/// entity's `LookRotationForcedUp` + Perlin sway (`Mathf.PerlinNoise` not in rsf-unity).
#[crate::probe::hit]
pub fn shredder_server_update(s: &mut Shredder, realtime: f32) -> (bool, ShredStep) {
    let old = s.flags;
    s.flags = if s.is_shredding { s.flags | RESERVED10 } else { s.flags & !RESERVED10 };
    let changed = s.flags != old;
    if !s.is_shredding {
        return (changed, ShredStep::Idle);
    }
    let num = realtime - s.shred_start_time;
    let t = num / s.shred_duration_position;
    let t2 = num / s.shred_duration_rotation;
    let hurt_riders = s.prev_delta < 1.5 && num > 1.5;
    s.prev_delta = num;
    let finished = num > 5.0;
    if finished {
        s.is_shredding = false;
    }
    (changed, ShredStep::Shred { t, t2, hurt_riders, finished })
}

/// port: ContainerIOEntity.GetIdealSlot — no preference.
#[crate::probe::hit]
pub fn container_io_get_ideal_slot() -> i32 {
    -1
}

/// `ContainerIOEntity.LastLootedBy`.
#[derive(bevy_ecs::prelude::Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LastLootedBy(pub u64);

/// port: ContainerIOEntity.set_LastLootedBy
#[crate::probe::hit]
pub fn container_io_set_last_looted_by(world: &mut bevy_ecs::prelude::World, e: bevy_ecs::prelude::Entity, id: u64) {
    if let Ok(mut em) = world.get_entity_mut(e) {
        em.insert(LastLootedBy(id));
    }
}

/// port: ContainerIOEntity.DropItems — `StorageContainer.DropItems(this, initiator)`.
#[crate::probe::hit]
pub fn container_io_drop_items(world: &mut bevy_ecs::prelude::World, e: bevy_ecs::prelude::Entity) {
    crate::loot::drop_items(world, e);
}

/// port: ContainerIOEntity.OnDied — the items drop before the base `OnDied` (the caller's).
#[crate::probe::hit]
pub fn container_io_on_died(world: &mut bevy_ecs::prelude::World, e: bevy_ecs::prelude::Entity) {
    container_io_drop_items(world, e);
}

/// port: ContainerIOEntity.PreServerLoad — after the base's: `CreateInventory(giveUID: false)`
/// (the inventory without a new uid; `loot::container_io` builds it).
#[crate::probe::hit]
pub fn container_io_pre_server_load() -> bool {
    false
}

/// port: PartyBalloon.ServerInit — after the base's: both colours white (queued sync vars).
#[crate::probe::hit]
pub fn party_balloon_server_init(v: &mut rsf_deploy::syncvars::Vars) -> Vec<u8> {
    use rsf_deploy::syncvars::{Val, set};
    let white = Val::Color([1.0; 4]);
    [set(v, "BalloonColour", white.clone()), set(v, "TextColour", white)].into_iter().flatten().collect()
}

/// port: RemoteControlEntity.GetEnt
/// port: PoweredRemoteControlEntity.GetEnt
#[crate::probe::hit]
pub fn rc_get_ent<T>(this: T) -> T {
    this
}

/// port: RemoteControlEntity.RCSetup — into `allControllables` (server).
#[crate::probe::hit]
pub fn rc_setup(all: &mut Vec<u64>, id: u64) {
    rsf_io::remote::install_controllable(all, id);
}

/// port: PoweredRemoteControlEntity.RCSetup — empty: powered entities install on power.
#[crate::probe::hit]
pub fn powered_rc_setup() {}

/// port: RemoteControlEntity.RCShutdown
/// port: PoweredRemoteControlEntity.RCShutdown
#[crate::probe::hit]
pub fn rc_shutdown(all: &mut Vec<u64>, id: u64) {
    rsf_io::remote::remove_controllable(all, id);
}

/// port: RemoteControlEntity.InitShared — after the base's.
#[crate::probe::hit]
pub fn rc_init_shared(all: &mut Vec<u64>, id: u64) {
    rc_setup(all, id);
}

/// port: PoweredRemoteControlEntity.InitShared — after the base's (`RCSetup` is empty).
#[crate::probe::hit]
pub fn powered_rc_init_shared() {
    powered_rc_setup();
}

/// port: RemoteControlEntity.DestroyShared
/// port: PoweredRemoteControlEntity.DestroyShared
/// — `RCShutdown`, then the base's.
#[crate::probe::hit]
pub fn rc_destroy_shared(all: &mut Vec<u64>, id: u64) {
    rc_shutdown(all, id);
}

/// port: ComputerStation.GenerateControlBookmarkString — `string.Join(";", bookmarks)`.
#[crate::probe::hit]
pub fn computer_generate_control_bookmark_string(bookmarks: &[String]) -> String {
    bookmarks.join(";")
}

/// port: ComputerStation.SpawnIOEnt — a deployed station with a valid `ioSubEntityPrefab` spawns
/// it parented in place (world position stays) and keeps the ref: true = spawn.
#[crate::probe::hit]
pub fn computer_spawn_io_ent(is_static: bool, prefab_valid: bool) -> bool {
    !is_static && prefab_valid
}

/// port: ComputerStation.PostServerLoad — after the base's, `GatherStaticCameras()` (the caller's).
#[crate::probe::hit]
pub fn computer_post_server_load() {}

/// `ComputerStation`'s loaded refs and bookmarks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ComputerStation {
    pub is_static: bool,
    pub spawned_io: u64,
    pub currently_controlling_ent: u64,
    pub control_bookmarks: Vec<String>,
}

/// port: ComputerStation.Load — `simple_uid` = `simpleUID?.uid`, `io_ref1` = `ioEntity?.genericEntRef1`;
/// from disk the bookmarks append (`;`-split, empties dropped, valid identifiers only).
#[crate::probe::hit]
pub fn computer_load(
    c: &mut ComputerStation,
    from_disk: bool,
    simple_uid: Option<u64>,
    io_ref1: Option<u64>,
    msg: Option<&rsf_proto::generated::protobuf::ComputerStation>,
) {
    if !c.is_static
        && let Some(u) = simple_uid
    {
        c.spawned_io = u;
    }
    if !from_disk {
        if let Some(r) = io_ref1 {
            c.currently_controlling_ent = r;
        }
        return;
    }
    let Some(m) = msg else { return };
    // TODO(exact): a null `bookmarks` throws in vanilla's Split.
    for s in m.bookmarks.as_deref().unwrap_or_default().split(';').filter(|s| !s.is_empty()) {
        if rsf_deploy::cctv::valid(s) {
            c.control_bookmarks.push(s.to_owned());
        }
    }
}

/// port: CookingWorkbench.GetChildBbq — the first `CookingWorkbenchBbq` child (`children` order).
#[crate::probe::hit]
pub fn cooking_get_child_bbq(children: &[(u64, bool)]) -> Option<u64> {
    children.iter().find(|c| c.1).map(|c| c.0)
}

/// port: CookingWorkbench.SpawnOven — true = spawn `SubOvenPrefab` at the sub-oven pose (parented,
/// local pose re-set, the bench's `OwnerID`).
#[crate::probe::hit]
pub fn cooking_spawn_oven(children: &[(u64, bool)], prefab_valid: bool) -> bool {
    cooking_get_child_bbq(children).is_none() && prefab_valid
}

/// port: CookingWorkbench.ServerInit — after the base's: the oven outside a save load.
#[crate::probe::hit]
pub fn cooking_server_init(loading_save: bool, children: &[(u64, bool)], prefab_valid: bool) -> bool {
    !loading_save && cooking_spawn_oven(children, prefab_valid)
}

/// Collider states and flag changes `Shield.OnFlagsChanged` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShieldFlags {
    /// Broken toggled: the owner's held entity `UpdateShieldState(true)`, and on breaking
    /// `DestroyShield()` then `UpdateShieldState(false)`.
    pub broken_toggled: bool,
    /// `Reserved4` (raised) dropped: `Reserved6` (blocking) cleared, `serverWantsBlock = false`.
    pub lowered: bool,
    pub main_collider: bool,
    pub side_collider: bool,
}

/// port: Shield.OnFlagsChanged — server side; `Reserved6` is read from `next` (as vanilla, before
/// the lowered clear lands).
#[crate::probe::hit]
pub fn shield_on_flags_changed(old: i32, next: i32) -> ShieldFlags {
    use crate::base::flags::{BROKEN, RESERVED4, RESERVED6};
    let up = next & BROKEN != BROKEN && next & RESERVED4 == RESERVED4;
    let broken_toggled = (old & BROKEN == BROKEN) != (next & BROKEN == BROKEN);
    let lowered = !broken_toggled && old & RESERVED4 == RESERVED4 && next & RESERVED4 != RESERVED4;
    let blocking = next & RESERVED6 == RESERVED6;
    ShieldFlags {
        broken_toggled,
        lowered,
        main_collider: shield_set_main_collider_state(up && blocking),
        side_collider: shield_set_side_collider_state(up && !blocking),
    }
}

/// port: Shield.SetMainColliderState — `ShieldCollider.enabled`.
#[crate::probe::hit]
pub fn shield_set_main_collider_state(enable: bool) -> bool {
    enable
}

/// port: Shield.SetSideColliderState — `sideShieldCollider.enabled`.
#[crate::probe::hit]
pub fn shield_set_side_collider_state(enable: bool) -> bool {
    enable
}

/// port: Shield.SetHeld — after the base's: the owner stops blocking (`modelState.blocking` and
/// the 0x10000 model-state flag cleared). Returns the cleared flag word.
#[crate::probe::hit]
pub fn shield_set_held(model_state_flags: i32) -> i32 {
    model_state_flags & -65537
}

/// port: LargeShredder.Update — `ServerUpdate` every frame.
#[crate::probe::hit]
pub fn shredder_update(s: &mut Shredder, realtime: f32) -> (bool, ShredStep) {
    shredder_server_update(s, realtime)
}
