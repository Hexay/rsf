//! The `entity::invoke` kinds that run on lockstep's `InvokeHandler` instead: queued there when
//! it exists, else on ours' clock; [`take_start_rows`] moves the ones ours' clock holds when the
//! handler starts (a fresh fill's, a loaded save's) onto its start list.

use bevy_ecs::prelude::*;

use super::invoke::{self, Invoke, Invokes};
use super::invoke_handler::{self, InvokeAction, InvokeHandler, Key};
use crate::determinism::boot_queue::{self, Row};

pub const SEND_ITEM_UPDATE: &str = "WorldItem.SendItemUpdate";
pub const SEND_SYNC_VARS: &str = "BaseEntity.SendPackedSyncVarQueue";
pub const UPDATED_VISIBLE_HOLSTERED: &str = "PlayerInventory.UpdatedVisibleHolsteredItems";
pub const DEFERRED_SERVER_UPDATE: &str = "PlayerInventory.DeferredServerUpdate";
pub const UPDATE_NETWORK_STAGE: &str = "StagedResourceEntity.UpdateNetworkStage";
pub const IDLE_DESTROY: &str = "DroppedItem.IdleDestroy";
pub const DELAYED_SERVER_FALL: &str = "BasePlayer.DelayedServerFall";
pub const REMOVE_CORPSE: &str = "BaseCorpse.RemoveCorpse";
pub const START_RAGDOLL: &str = "State_Dead.StartRagdoll";
pub const DROP_REMOVE_ME:&str = "DroppedItemContainer.RemoveMe";
pub const STOP_BONUS_GAME: &str = "TreeEntity.StopBonusGame";
pub const RESPAWN_BONUS: &str = "OreResourceEntity.RespawnBonus";

/// The handler's method for `kind`, when it runs there.
fn method(kind: Invoke) -> Option<&'static str> {
    match kind {
        Invoke::SpawnLoot(c) => Some(c.action),
        Invoke::SendItemUpdate => Some(SEND_ITEM_UPDATE),
        Invoke::ForceUpdateOutputs => Some(crate::io::force_update::METHOD),
        Invoke::SendSyncVars => Some(SEND_SYNC_VARS),
        Invoke::EnvSyncUpdateNetwork => Some(crate::metabolism::env_sync::UPDATE_NETWORK),
        Invoke::CraneUpdateParams => Some(crate::vehicle::crane_params::UPDATE_PARAMS),
        Invoke::UpdatedVisibleHolsteredItems => Some(UPDATED_VISIBLE_HOLSTERED),
        Invoke::DeferredServerUpdate => Some(DEFERRED_SERVER_UPDATE),
        Invoke::UpdateNetworkStage => Some(UPDATE_NETWORK_STAGE),
        Invoke::IdleDestroy => Some(IDLE_DESTROY),
        Invoke::DelayedServerFall => Some(DELAYED_SERVER_FALL),
        Invoke::Kill(m) if !m.is_empty() => Some(m),
        Invoke::KillMessage => Some(kill::KILL_MESSAGE),
        Invoke::RemoveCorpse => Some(REMOVE_CORPSE),
        Invoke::StartRagdoll => Some(START_RAGDOLL),
        Invoke::DropRemoveMe => Some(DROP_REMOVE_ME),
        Invoke::Event(t) => crate::events::lockstep::method(t),
        Invoke::StopBonusGame => Some(STOP_BONUS_GAME),
        Invoke::RespawnBonus => Some(RESPAWN_BONUS),
        Invoke::Deployable(t) => t.method(),
        Invoke::Door(t) => t.method(),
        Invoke::Bow(t) => Some(t.method()),
        Invoke::Vine(t) => Some(t.method()),
        Invoke::Zipline(t) => Some(t.method()),
        Invoke::SetFullySpun => Some(crate::autoturret::spin::SET_FULLY_SPUN),
        Invoke::StopMainTrigger => Some(crate::autoturret::spin::STOP_MAIN_TRIGGER),
        Invoke::AdminBonus => Some(crate::vehicle::modular_car::ADMIN_BONUS),
        Invoke::HorseEat => Some(crate::vehicle::horse_hitch::EAT),
        Invoke::CarCodeEntryUnblock => Some(crate::vehicle::modular_car::lock::CLEAR_CODE_ENTRY_BLOCKED),
        Invoke::DelayedModsChanged => Some(crate::guns::mods_changed::CHANGED),
        Invoke::ClearRecentDriver => Some(crate::vehicle::base_vehicle::CLEAR_RECENT_DRIVER),
        Invoke::ParachuteDismount => Some(crate::vehicle::parachute_end::DELAYED_DISMOUNT),
        Invoke::ItemSleepCheck => Some(crate::item_physics::parented::SLEEP_CHECK),
        Invoke::CheckInvalidBoat => Some(crate::vehicle::boat_load::CHECK_INVALID),
        Invoke::BoatActualDeath => Some(crate::vehicle::boat_load::ACTUAL_DEATH),
        Invoke::DismountAllPlayers => Some(crate::vehicle::boat_load::DISMOUNT_ALL),
        Invoke::SiegeExplode => Some(crate::vehicle::siege_explosive::ACTUALLY_EXPLODE),
        Invoke::ExplosiveWaterCheck => Some(crate::weapons::explosive::water::CHECK),
        Invoke::AttachWeapons => Some(crate::vehicle::mounted_weapon::ATTACH),
        Invoke::MountedWeaponUpdateClient => Some(crate::vehicle::mounted_weapon::UPDATE_CLIENT),
        Invoke::SpinConditionLoss => Some(crate::autoturret::spin::UPDATE_CONDITION_LOSS),
        Invoke::ForceUpdateTriggers => Some(super::force_triggers::ACTION),
        Invoke::ResetEngineToNormal => Some(crate::vehicle::engine::train_damage::RESET_ENGINE_TO_NORMAL),
        Invoke::RhibCentreBack => Some(crate::vehicle::engine::rhib_release::CENTRE_BACK),
        Invoke::DestroyThisBarrier => Some(crate::vehicle::engine::train_barricade::DESTROY_THIS_BARRIER),
        Invoke::PushForceTick => Some(crate::vehicle::engine::train_barricade::PUSH_FORCE_TICK),
        #[cfg(feature = "physx")]
        Invoke::DelayedImpactDamage => Some(crate::item_physics::physx::heli_collision::DELAYED_IMPACT_DAMAGE),
        Invoke::InflictRads => Some(super::loot_rads::INFLICT),
        Invoke::CheckRads => Some(super::loot_rads::CHECK),
        Invoke::DungeonCheckBlocked => Some(crate::spawn_group::dungeon_fresh::CHECK_BLOCKED),
        Invoke::BagPlayerNotify => Some(crate::base::bag::DELAYED_PLAYER_NOTIFY),
        Invoke::DetectLongRange => Some(crate::weapons::metal_detector::DETECT_LONG_RANGE),
        Invoke::SendNearestDistance => Some(crate::weapons::metal_detector::SEND_NEAREST_DISTANCE),
        Invoke::CatchProcess => Some(crate::weapons::fishing::CATCH_PROCESS),
        Invoke::ProcessInitialCast => Some(crate::weapons::fishing::PROCESS_INITIAL_CAST),
        Invoke::FishingResetLine => Some(crate::weapons::fishing::RESET_LINE),
        Invoke::DoBoomerangMove => Some(crate::weapons::boomerang_flight::DO_BOOMERANG_MOVE),
        Invoke::CheckReturnToHand => Some(crate::weapons::boomerang_flight::CHECK_RETURN_TO_HAND),
        Invoke::BoomerangLateRpc => Some(crate::weapons::boomerang_flight::LATE_RPC),
        Invoke::ShieldBlockTick => Some(super::shield::BLOCK_TICK),
        Invoke::ChainsawEngineTick => Some(crate::weapons::chainsaw::ENGINE_TICK),
        Invoke::ChainsawAttackTick => Some(crate::weapons::chainsaw::ATTACK_TICK),
        Invoke::ChainsawDisableHitEffects => Some(crate::weapons::chainsaw::DISABLE_HIT_EFFECTS),
        Invoke::ChainsawDelayedStopAttack => Some(crate::weapons::chainsaw::DELAYED_STOP_ATTACK),
        _ => None,
    }
}

/// `InvokeRepeating`'s period for a repeating handled kind, else -1 (ours' clock re-arms those).
fn repeat(kind: Invoke) -> f32 {
    match kind {
        Invoke::Event(t) => crate::events::lockstep::repeat(t),
        Invoke::SpinConditionLoss => 1.0,
        Invoke::HorseEat => crate::vehicle::horse_hitch::EAT_PERIOD,
        Invoke::Bow(t) => t.period(),
        Invoke::EnvSyncUpdateNetwork => crate::metabolism::env_sync::PERIOD,
        Invoke::CraneUpdateParams => crate::vehicle::crane_params::PERIOD,
        Invoke::InflictRads => super::loot_rads::INFLICT_PERIOD,
        Invoke::CheckRads => super::loot_rads::CHECK_PERIOD,
        Invoke::DetectLongRange => crate::weapons::metal_detector::DETECT_TICK,
        Invoke::SendNearestDistance => crate::weapons::metal_detector::NEAREST_TICK,
        Invoke::ShieldBlockTick | Invoke::CatchProcess | Invoke::ProcessInitialCast => 0.0,
        Invoke::DoBoomerangMove | Invoke::CheckReturnToHand => 0.0,
        Invoke::Vine(crate::vehicle::vine::VineTimer::ProcessMovement) => 0.0,
        Invoke::Zipline(crate::vehicle::zipline::ZiplineTimer::MovePlayerToPosition) => 0.0,
        Invoke::ChainsawEngineTick | Invoke::ChainsawAttackTick => crate::weapons::chainsaw::TICK,
        _ => -1.0,
    }
}

/// `Invoke::Kill`'s vanilla methods: each ends in `Kill()`.
pub mod kill {
    pub const KILL_MESSAGE: &str = "BaseNetworkable.KillMessage";
    pub const DEPLETED_AREA: &str = "DepletedArea.KillMe";
    pub const DEBRIS: &str = "DebrisEntity.RemoveCorpse";
    pub const SURVEY_CRATER: &str = "SurveyCrater.RemoveMe";
    pub const TREE: &str = "TreeEntity.DelayedKill";
    pub const WATER_BALL: &str = "WaterBall.Extinguish";
    pub const HACKABLE_CRATE: &str = "HackableLockedCrate.DelayedDestroy";
    pub const STASH_DECAY: &str = "StashContainer.Decay";
    pub const BOBBER_TIME_OUT: &str = "FishingBobber.TimeOutBobber";
    pub(super) const ALL: [&str; 9] =
        [KILL_MESSAGE, DEPLETED_AREA, DEBRIS, SURVEY_CRATER, TREE, WATER_BALL, HACKABLE_CRATE, STASH_DECAY, BOBBER_TIME_OUT];
}

/// A delayed `Kill`'s handler method.
pub fn is_kill(method: &str) -> bool {
    kill::ALL.contains(&method)
}

/// Whether lockstep's handler runs the invokes queued now: it exists, or a fresh boot is filling
/// the world it will start on.
pub fn on_handler(world: &World) -> bool {
    world.contains_resource::<InvokeHandler>() || boot_queue::is_open(world)
}

/// `Invoke(kind, delay)` on the running clock: a pending one is replaced, except for
/// [`Invoke::keeps_first`]'s callers (their `IsInvoking` guard).
pub fn invoke(world: &mut World, e: Entity, kind: Invoke, delay: f32) {
    match method(kind).filter(|_| world.contains_resource::<InvokeHandler>()) {
        Some(m) if kind.keeps_first() && invoke_handler::is_invoking(world, e, m) => {}
        Some(m) => invoke_handler::invoke_randomized(world, e, m, delay, repeat(kind), 0.0),
        None => schedule(world, e, kind, delay, repeat(kind)),
    }
}

fn schedule(world: &mut World, e: Entity, kind: Invoke, delay: f32, repeat: f32) {
    let start = if repeat >= 0.0 { invoke::schedule_repeating } else { invoke::schedule };
    start(world, e, kind, delay);
}

/// [`invoke`] from a `ServerInit` or `Load`: held for the start list while a boot fills its world.
pub fn invoke_spawning(world: &mut World, e: Entity, kind: Invoke, delay: f32) {
    match method(kind).filter(|_| on_handler(world)) {
        Some(m) => invoke_handler::invoke_randomized(world, e, m, delay, repeat(kind), 0.0),
        None => schedule(world, e, kind, delay, repeat(kind)),
    }
}

/// The window save's next due of `e`'s `method` on vanilla's default handler (JitterTap
/// `invoke_at`), as a delay from vanilla's now; none outside a pinned replay.
pub fn saved_delay(world: &World, e: Entity, method: &str) -> Option<f32> {
    let id = world.get::<super::Networkable>(e)?.id.0;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    let pin = pins.clocks.invoke_at.get(&format!("default/{id}/{method}"))?;
    let now = crate::clocks::vanilla::time(world) as f32;    pin.at.map(|at| f32::from_bits(at) - now).or(pin.initial.map(f32::from_bits))
}

/// The `random` [`saved_delay`]'s invoke was registered with.
pub fn saved_random(world: &World, e: Entity, method: &str) -> Option<f32> {
    let id = world.get::<super::Networkable>(e)?.id.0;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    pins.clocks.invoke_at.get(&format!("default/{id}/{method}"))?.random.map(f32::from_bits)
}

/// `InvokeRepeating(kind, delay, repeat)`: one repeating action on lockstep's handler (or the
/// fill it starts on); on ours' clock a one-shot the kind's run re-arms ([`rearm`]).
pub fn invoke_repeating(world: &mut World, e: Entity, kind: Invoke, delay: f32, repeat: f32) {
    match method(kind).filter(|_| on_handler(world)) {
        Some(m) => invoke_handler::invoke_randomized(world, e, m, delay, repeat, 0.0),
        None => schedule(world, e, kind, delay, repeat),
    }
}

/// An [`invoke_repeating`] kind's next run, from its run: ours' clock only (the handler repeats).
/// On the fired due's phase, as `InvokeHandlerBase.DoTick`'s `time + repeat - (time - due) % repeat`.
pub fn rearm(world: &mut World, e: Entity, kind: Invoke, repeat: f32) {
    if method(kind).filter(|_| world.contains_resource::<InvokeHandler>()).is_some() {
        return;
    }
    let late = invoke::fired_at(world, e, kind).map_or(0.0, |due| world.resource::<crate::sim::SimTime>().seconds() - due);
    // repeat 0 runs every frame (vanilla's `% 0` is NaN, which never holds a due back)
    let delay = if repeat > 0.0 { repeat - late % repeat } else { repeat };
    invoke::repeat_in(world, e, kind, delay);
}

/// `InvokeRandomized(kind, delay, repeat, random)`: the first run is at `delay` sharp, as `InvokeHandlerBase` adds the
/// random only to a repeat ([`rearm_randomized`]).
pub fn invoke_randomized(world: &mut World, e: Entity, kind: Invoke, delay: f32, repeat: f32, random: f32) {
    match method(kind).filter(|_| on_handler(world)) {
        Some(m) => invoke_handler::invoke_randomized(world, e, m, delay, repeat, random),
        None => schedule(world, e, kind, delay, repeat),
    }
}

/// The next run of a kind only ours' clock runs (`method` has its own row on the handler), with vanilla's recorded jitter.
pub fn rearm_jittered(world: &mut World, e: Entity, kind: Invoke, method: &str, every: (f32, f32)) {
    let due = invoke::fired_at(world, e, kind).unwrap_or_else(|| world.resource::<crate::sim::SimTime>().seconds());
    let next = next_jittered(world, e, method, due, every);
    invoke::repeat_at(world, e, kind, next);
}

/// When `method`, due at `due` and run now, runs next: `repeat` on, moved by vanilla's recorded `Range(-random, random)`.
pub fn next_jittered(world: &mut World, e: Entity, method: &str, due: f32, (repeat, random): (f32, f32)) -> f32 {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let id = crate::deployable::ctx::net_id(world, e);
    let jitter = match crate::rand::jitter::pinned(world, method, id, random) {
        Some(j) => j,
        // TODO(exact): past the recorded draws ours' own stream stands in
        None => crate::rand::unpinned_range(world, method, -random, random),
    };
    super::invoke_tick::reschedule(now, due, repeat) + jitter
}

/// [`rearm`] for an [`invoke_randomized`] kind: `Range(-random, random)` on top, drawn at `site`.
pub fn rearm_randomized(world: &mut World, e: Entity, kind: Invoke, repeat: f32, (site, random): (&str, f32)) {
    if method(kind).filter(|_| world.contains_resource::<InvokeHandler>()).is_some() {
        return;
    }
    let late = invoke::fired_at(world, e, kind).map_or(0.0, |due| world.resource::<crate::sim::SimTime>().seconds() - due);
    let jitter = crate::rand::range(world, site, -random, random);
    invoke::repeat_in(world, e, kind, repeat - late % repeat + jitter);
}

/// `CancelInvoke(kind)` on the running clock.
pub fn cancel(world: &mut World, e: Entity, kind: Invoke) {
    match method(kind).filter(|_| world.contains_resource::<InvokeHandler>()) {
        Some(m) => invoke_handler::cancel_invoke(world, e, m),
        None => invoke::cancel(world, e, kind),
    }
}

/// `IsInvoking(kind)` on the running clock.
pub fn pending(world: &World, e: Entity, kind: Invoke) -> bool {
    match method(kind).filter(|_| world.contains_resource::<InvokeHandler>()) {
        Some(m) => invoke_handler::is_invoking(world, e, m),
        None => invoke::due_at(world, e, kind).is_some(),
    }
}

/// `Invoke(SendItemUpdate, 0.1)` unless pending (`WorldItem.DoItemNetworking`'s
/// `_isInvokingSendItemUpdate`).
pub fn send_item_update(world: &mut World, e: Entity) {
    if world.contains_resource::<InvokeHandler>() {
        if !invoke_handler::is_invoking(world, e, SEND_ITEM_UPDATE) {
            invoke_handler::invoke_randomized(world, e, SEND_ITEM_UPDATE, 0.1, -1.0, 0.0);
        }
    } else {
        invoke::schedule(world, e, Invoke::SendItemUpdate, 0.1);
    }
}

/// `WarmupSyncVars`' `Invoke(SendPackedSyncVarQueue, 0.0333)` unless pending.
pub fn send_sync_vars(world: &mut World, e: Entity) {
    if world.contains_resource::<InvokeHandler>() {
        if !invoke_handler::is_invoking(world, e, SEND_SYNC_VARS) {
            invoke_handler::invoke_randomized(world, e, SEND_SYNC_VARS, super::sync_vars::SEND_DELAY, -1.0, 0.0);
        }
    } else if invoke::due_at(world, e, Invoke::SendSyncVars).is_none() {
        invoke::schedule(world, e, Invoke::SendSyncVars, super::sync_vars::SEND_DELAY);
    }
}

/// `IsInvoking(SendPackedSyncVarQueue)` → `CancelInvoke`.
pub fn stop_sync_vars(world: &mut World, e: Entity) {
    if world.contains_resource::<InvokeHandler>() {
        if invoke_handler::is_invoking(world, e, SEND_SYNC_VARS) {
            invoke_handler::cancel_invoke(world, e, SEND_SYNC_VARS);
        }
    } else if invoke::due_at(world, e, Invoke::SendSyncVars).is_some() {
        invoke::cancel(world, e, Invoke::SendSyncVars);
    }
}

/// The handled kinds ours' clock holds as lockstep starts, as one-shot start-list rows due when
/// they would have run. A refresh countdown's entry stays as its record (`loot::refresh_clock`),
/// parked; the rest leave ours' clock.
pub fn take_start_rows(world: &mut World) -> Vec<Row> {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let pending: Vec<(Entity, f32, Invoke, &'static str)> = world
        .query::<(Entity, &Invokes)>()
        .iter(world)
        .flat_map(|(e, inv)| inv.0.iter().filter_map(move |&(at, k, _)| Some((e, at, k, method(k)?))))
        .collect();
    let mut rows = Vec::new();
    for (e, at, kind, method) in pending {
        let Some(id) = world.get::<super::Networkable>(e).map(|n| n.id.0) else { continue };
        if matches!(kind, Invoke::SpawnLoot(_)) {
            invoke::schedule(world, e, kind, f32::INFINITY);
        } else {
            invoke::cancel(world, e, kind);
        }
        let a = InvokeAction { key: Key::named(e, method), id, initial: at - now, repeat: repeat(kind), random: 0.0 };
        rows.extend(boot_queue::row(world, a));
    }
    rows
}
