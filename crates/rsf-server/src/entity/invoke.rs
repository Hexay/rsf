//! `MonoBehaviour.Invoke` / `InvokeRepeating` for world and held entities: delayed calls,
//! run when due by `schedule::invokes::run_late_invokes`, in `InvokeHandler.LateUpdate`'s slot.

mod repeat;

use bevy_ecs::prelude::*;

pub use self::repeat::{repeat_at, repeat_in, schedule_repeating};
use super::net_cached::with_query;
use crate::sim::SimTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invoke {
    /// A delayed `Kill` under its vanilla method (`TreeEntity.DelayedKill`, `SurveyCrater.RemoveMe`,
    /// …; `""` = unknown, never on lockstep's handler: `invoke_lockstep::method`).
    Kill(&'static str),
    /// A dead unconnected player's `Invoke(KillMessage, 0)`: LateUpdate's slot, after the frame's other work.
    KillMessage,
    Door(crate::base::gesture_door::DoorTimer),
    Bow(crate::guns::compound_bow::BowTick),
    Vine(crate::vehicle::vine::VineTimer),
    Zipline(crate::vehicle::zipline::ZiplineTimer),
    /// `TreeEntity.StopBonusGame`
    StopBonusGame,
    /// `OreResourceEntity.RespawnBonus`
    RespawnBonus,
    /// `StagedResourceEntity.UpdateNetworkStage`
    UpdateNetworkStage,
    /// `WorldItem.SendItemUpdate`
    SendItemUpdate,
    /// `TorchWeapon.UseFuel` (repeating every second)
    UseFuel,
    /// `FlameThrower.FlameTick` (repeating every 0.15 s)
    FlameTick,
    /// `FlameThrower.StopFlameState` (an NPC's `ServerUse`, 1.25 s on)
    StopFlameState,
    /// `Chainsaw.EngineTick` / `AttackTick` (repeating every second), `DisableHitEffects`
    ChainsawEngineTick,
    ChainsawAttackTick,
    ChainsawDisableHitEffects,
    /// `Chainsaw.DelayedStopAttack` (an NPC's `ServerUse`, `attackSpacing + 0.5` on)
    ChainsawDelayedStopAttack,
    /// `BaseLiquidVessel.FillCheck` (repeating every 0.3 s while filling)
    FillCheck,
    /// `LiquidWeapon.FireTick` (repeating every `FireRate` while firing)
    LiquidFireTick,
    /// `MiningQuarry.ProcessResources` (repeating every `processRate` while on)
    ProcessResources,
    /// `WaterBall.OnCollisionEnter` (at its swept landing time)
    WaterBallLand,
    /// `GroundWatch.OnPhysicsNeighbourChanged` (a retry)
    GroundWatch,
    /// `BasePlayer.DelayedServerFall`
    DelayedServerFall,
    /// `DroppedItem.IdleDestroy`
    IdleDestroy,
    /// `DroppedItem.SleepCheck` (`item_physics::parented`)
    ItemSleepCheck,
    /// `PlayerInventory.UpdatedVisibleHolsteredItems` (on the player)
    UpdatedVisibleHolsteredItems,
    /// `Locker.ClearEquipping`
    ClearEquipping,
    /// A deployable family's delayed call (`crate::deployable::Timer`).
    Deployable(crate::deployable::Timer),
    /// `LootContainer.SpawnLoot` (the refresh countdown)
    SpawnLoot(crate::loot::refresh::Countdown),
    /// `MountedWeapon.ServerInit`'s `UpdateAttachedWeapon` call
    AttachWeapons,
    /// `MountedWeapon.ServerInit`'s `UpdateClient(force: true)` call
    MountedWeaponUpdateClient,
    /// `ModularCar.SpawnPreassignedModules`' `HandleAdminBonus` call
    AdminBonus,
    /// `ModularCarCodeLock.ClearCodeEntryBlocked` (on the car)
    CarCodeEntryUnblock,
    /// A livestock animal's delayed call (`crate::livestock::Timer`).
    Livestock(crate::livestock::Timer),
    /// `State_Dead.StartRagdoll` / `KillOwner`, the death clip played (`animal::death_clip`)
    StartRagdoll,
    /// `BaseEntity.SendPackedSyncVarQueue` (`super::sync_vars`)
    SendSyncVars,
    /// `EnvSync.UpdateNetwork`, repeating (`metabolism::env_sync`)
    EnvSyncUpdateNetwork,
    /// `MagnetCrane.UpdateParams`, repeating (`vehicle::crane_params`)
    CraneUpdateParams,
    /// `SpinUpWeapon`'s, `UpdateConditionLoss` repeating every second while held (`autoturret::spin`)
    SetFullySpun,
    StopMainTrigger,
    SpinConditionLoss,
    /// `HelicopterDebris.OnCooledDown` (`item_physics::gib`)
    DebrisCooledDown,
    /// `BaseProjectile.ServerUse`'s delayed `ProcessHit` (`guns::server_use::DelayedHits`)
    DelayedHits,
    /// A scheduled event entity's delayed call (`crate::events::Timer`).
    Event(crate::events::Timer),
    /// `VehicleEngineController.FinishStartingEngine` (`vehicle::engine`)
    FinishStartingEngine,
    /// `BaseSiegeWeapon.EnablePhysics` (`vehicle::engine::siege`)
    EnableSiegePhysics,
    /// `MotorRowboat.CheckInvalidBoat` / `ActualDeath` (`vehicle::boat_load`)
    CheckInvalidBoat,
    BoatActualDeath,
    /// `MotorRowboat.OnDied`'s `BaseVehicle.DismountAllPlayers` (`vehicle::boat_load`)
    DismountAllPlayers,
    /// `HotAirBalloon.ScheduleOff` (`vehicle::engine::boat`)
    BalloonScheduleOff,
    /// `DeployableSiegeExplosive.ActuallyExplode` (`vehicle::siege_explosive`)
    SiegeExplode,
    /// `TimedExplosive.WaterCheck` (`weapons::explosive::water`)
    ExplosiveWaterCheck,
    /// `AttackHelicopterTurret.RefreshGunState` outside lockstep (`vehicle::engine::turret`)
    HeliTurretRefresh,
    /// `DroppedItemContainer.RemoveMe` (`combat::drop_loot`)
    DropRemoveMe,
    /// `BaseVehicle.ClearRecentDriver` (`vehicle::base_vehicle`)
    ClearRecentDriver,
    /// `Parachute.DelayedDismount` (`vehicle::parachute_end`)
    ParachuteDismount,
    /// `BaseProjectile.DelayedModsChanged` (`guns::mods_changed`)
    DelayedModsChanged,
    /// `BaseCorpse.RemoveCorpse` (`combat::corpse`)
    RemoveCorpse,
    /// IOEntity.Init's `MarkDirtyForceUpdateOutputs` for a root, moved off rsf-io's handler
    /// (`io::force_update`)
    ForceUpdateOutputs,
    /// `TrainSignal.RefreshLightState` off lockstep (`vehicle::engine::train_signal`)
    TrainSignalRefresh,
    /// `BaseEntity.ForceUpdateTriggersAction` (`entity::force_triggers`)
    ForceUpdateTriggers,
    /// `TrainEngine.ResetEngineToNormal` (`vehicle::engine::train_damage`)
    ResetEngineToNormal,
    /// `RHIB.Server_Release`'s delayed call (`vehicle::engine::rhib_release`)
    RhibCentreBack,
    /// `HittableByTrains`' two (`vehicle::engine::train_barricade`)
    DestroyThisBarrier,
    PushForceTick,
    /// `BaseHelicopter.DelayedImpactDamage` (`item_physics::physx::heli_collision`)
    #[cfg(feature = "physx")]
    DelayedImpactDamage,
    /// `BasePlayer.InflictRadsFromContainer` / `CheckRadsInContainer`, repeating (`entity::loot_rads`)
    InflictRads,
    CheckRads,
    /// `PlayerInventory.DeferredServerUpdate` (on the player; `entity::player_inv_events`)
    DeferredServerUpdate,
    /// `HalloweenDungeon.CheckBlocked` (`spawn_group::dungeon_fresh`)
    DungeonCheckBlocked,
    /// `SleepingBag.DelayedPlayerNotify` (`base::bag`)
    BagPlayerNotify,
    /// `BaseMetalDetector.DetectLongRange` / `SendNearestDistance`, repeating (`weapons::metal_detector`)
    DetectLongRange,
    SendNearestDistance,
    /// `BaseFishingRod.CatchProcess` / `FishingBobber.ProcessInitialCast`, every frame (`weapons::fishing`)
    CatchProcess,
    ProcessInitialCast,
    /// `ThrownBoomerang`'s: the first two every frame, `LateRPC` once (`weapons::boomerang_flight`)
    DoBoomerangMove,
    CheckReturnToHand,
    BoomerangLateRpc,
    /// `BaseFishingRod.ResetLine`, after a catch
    FishingResetLine,
    /// `Shield.ShieldBlockTick`, every frame (`entity::shield`)
    ShieldBlockTick,
    /// `NPCShopKeeper.Greeting`, repeating off lockstep's handler (`npc::shopkeeper`)
    ShopkeeperGreeting,
    /// `NPCVendingMachine.Refill`, repeating off lockstep's handler (`deployable::display`)
    MachineRefill,
    /// `RidableHorse.EatFromHitch`, repeating (`vehicle::horse_hitch`)
    HorseEat,
    HorseFood(crate::vehicle::horse_food::FoodTimer),
    /// `BlackboardComponent.CleanExpiredFacts`, repeating off lockstep's handler (`animal::brain`)
    CleanExpiredFacts,
    /// `RidableHorse.towingTrigger.SetActive` (`vehicle::horse_tow`)
    #[cfg(feature = "physx")]
    TowTrigger(bool),
}

impl Invoke {
    /// Callers that guard with `IsInvoking` / a pending flag keep the first call.
    pub fn keeps_first(self) -> bool {
        matches!(self, Self::UpdateNetworkStage | Self::SendItemUpdate | Self::DeferredServerUpdate)
    }

    /// Due only on vanilla's frames ([`crate::clocks::grid::invoke_frame_reached`]), not on a free step
    /// between them. TODO: every InvokeHandler kind (out/clocks/earlyinv.txt).
    pub fn on_vanilla_frame(self) -> bool {
        matches!(self, Self::EnvSyncUpdateNetwork)
    }
}

/// Pending calls as `(due, kind, seq)`; `seq` is the scheduling order ([`take_due`]'s run order).
#[derive(Component, Debug, Clone, Default)]
pub struct Invokes(pub Vec<(f32, Invoke, u64)>, Next, Fired, Repeating);

/// The calls `take_due` last fired on the entity (`invoke_lockstep::rearm`'s phase).
#[derive(Debug, Clone, Default)]
struct Fired(Vec<repeat::Run>);

/// The pending kinds with an `InvokeAction.repeat >= 0`.
#[derive(Debug, Clone, Default)]
struct Repeating(Vec<Invoke>);

/// A lower bound on the earliest due time (`take_due` skips the entity while it is later than
/// now); NaN times never fire, so `refresh` drops them.
#[derive(Debug, Clone, Copy)]
struct Next(f32);

impl Default for Next {
    fn default() -> Self {
        Self(f32::NEG_INFINITY)
    }
}

impl Invokes {
    fn refresh(&mut self) {
        self.1 = Next(self.0.iter().fold(f32::INFINITY, |n, &(at, _, _)| n.min(at)));
    }
}

/// Scheduling order across entities: vanilla's `curList` slot order, approximated (see [`take_due`]).
static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `Invoke(action, delay)`. The callers that `CancelInvoke` first (`DelayedBonusSpawn`,
/// `StartBonusGame`) replace a pending call.
pub fn schedule(world: &mut World, e: Entity, kind: Invoke, delay: f32) {
    let at = world.resource::<SimTime>().seconds() + delay;
    schedule_at(world, e, kind, at, false, next_seq());
}

/// [`schedule`] from a caller's `Time.time` `now` (a pinned tick's `tt`, not this step's clock):
/// due at `now + delay`.
pub fn schedule_from(world: &mut World, e: Entity, kind: Invoke, now: f32, delay: f32) {
    schedule_at(world, e, kind, now + delay, false, next_seq());
}

fn next_seq() -> u64 {
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

fn schedule_at(world: &mut World, e: Entity, kind: Invoke, at: f32, repeating: bool, seq: u64) {
    let mut inv = world.get::<Invokes>(e).cloned().unwrap_or_default();
    if kind.keeps_first() && inv.0.iter().any(|(_, k, _)| *k == kind) {
        return;
    }
    inv.0.retain(|(_, k, _)| *k != kind);
    inv.2.0.iter_mut().filter(|f| f.kind == kind).for_each(|f| f.cancelled = false);
    inv.0.push((at, kind, seq));
    inv.3.0.retain(|k| *k != kind);
    if repeating {
        inv.3.0.push(kind);
    }
    inv.refresh();
    // Gotcha: a weapon its own use broke is already gone; Unity drops a destroyed behaviour's invokes.
    if let Ok(mut e) = world.get_entity_mut(e) {
        e.insert(inv);
    }
}

/// `CancelInvoke(action)`.
pub fn cancel(world: &mut World, e: Entity, kind: Invoke) {
    if let Some(mut inv) = world.get_mut::<Invokes>(e) {
        inv.0.retain(|(_, k, _)| *k != kind);
        inv.2.0.iter_mut().filter(|f| f.kind == kind).for_each(|f| f.cancelled = true);
    }
}

/// `DoTick` before a due `kind` of [`take_due`] runs: not when an earlier call of the tick cancelled it. One started again
/// by then runs now all the same, and its `QueueRemove` drops the new start; a repeating one has none and keeps it.
/// TODO(exact): cancelled or started again in its due frame but before the tick (an RPC), it is no longer due here.
pub fn begin(world: &mut World, e: Entity, kind: Invoke) -> bool {
    let Some(mut inv) = world.get_mut::<Invokes>(e) else { return true };
    let fired = inv.2.0.iter().find(|f| f.kind == kind);
    if fired.is_some_and(|f| f.cancelled) {
        return false;
    }
    if !fired.is_some_and(|f| f.repeating) && inv.0.iter().any(|(_, k, _)| *k == kind) {
        inv.0.retain(|(_, k, _)| *k != kind);
    }
    true
}

/// When `kind` is next due on `e` (`IsInvoking`), if pending.
pub fn due_at(world: &World, e: Entity, kind: Invoke) -> Option<f32> {
    world.get::<Invokes>(e)?.0.iter().find(|(_, k, _)| *k == kind).map(|(at, _, _)| *at)
}

/// The due `kind` last fired at on `e`, while its run re-arms it.
pub fn fired_at(world: &World, e: Entity, kind: Invoke) -> Option<f32> {
    world.get::<Invokes>(e)?.2.0.iter().find(|f| f.kind == kind).map(|f| f.at)
}

/// Takes every invoke due at `now`: `(due time, entity, kind)` in scheduling order. Vanilla's
/// DoTick runs its `curList` in slot order, which is add order until a swap-remove moves the
/// last slot; ours lacks vanilla's other invokes, so add order is as close as it gets.
pub fn take_due(world: &mut World) -> Vec<(f32, Entity, Invoke)> {
    let now = world.resource::<SimTime>().seconds();
    let mut due = Vec::new();
    let maybe: Vec<Entity> = with_query::<(Entity, &Invokes), With<super::Networkable>, _>(world, |q, world| {
        q.iter(world).filter(|(_, inv)| inv.1.0 <= now).map(|(e, _)| e).collect()
    });
    for e in maybe {
        let held: Vec<f32> = world.get::<Invokes>(e).map_or(Vec::new(), |inv| {
            inv.0.iter().filter(|&&(at, kind, _)| kind.on_vanilla_frame() && at <= now && !crate::clocks::grid::invoke_frame_reached(world, at)).map(|&(at, _, _)| at).collect()
        });
        let Some(mut inv) = world.get_mut::<Invokes>(e) else { continue };
        if inv.0.iter().all(|&(at, _, _)| at > now) {
            inv.bypass_change_detection().refresh();
            continue;
        }
        let mut fired = Vec::new();
        let repeating = std::mem::take(&mut inv.3);
        inv.0.retain(|&(at, kind, seq)| {
            let fire = at <= now && !(kind.on_vanilla_frame() && held.contains(&at));
            if fire {
                due.push((seq, at, e, kind));
                fired.push(repeat::Run { kind, at, seq, cancelled: false, repeating: repeating.0.contains(&kind) });
            }
            !fire
        });
        inv.2 = Fired(fired);
        inv.3 = repeating;
        inv.refresh();
    }
    due.sort_by_key(|d| d.0);
    due.into_iter().map(|(_, at, e, kind)| (at, e, kind)).collect()
}
