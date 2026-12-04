//! `MonoBehaviour.Invoke` / `InvokeRepeating` for world and held entities: delayed calls,
//! run when due by `schedule::invokes::run_invokes`.

use bevy_ecs::prelude::*;

use super::net_cached::with_query;
use crate::sim::SimTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invoke {
    /// A delayed `Kill` under its vanilla method (`TreeEntity.DelayedKill`, `SurveyCrater.RemoveMe`,
    /// …; `""` = unknown, never on lockstep's handler: `invoke_lockstep::method`).
    Kill(&'static str),
    /// A dead unconnected player's `Invoke(KillMessage, 0)`: LateUpdate's slot, after the
    /// frame's other work (the heli strafe check's bot stays in that frame's dump).
    KillMessage,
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
    /// `DroppedItem.IdleDestroy`
    IdleDestroy,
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
    /// A livestock animal's delayed call (`crate::livestock::Timer`).
    Livestock(crate::livestock::Timer),
    /// `BaseEntity.SendPackedSyncVarQueue` (`super::sync_vars`)
    SendSyncVars,
    /// `EnvSync.UpdateNetwork`, repeating (`metabolism::env_sync`)
    EnvSyncUpdateNetwork,
    /// `SpinUpWeapon.SetFullySpun` / `StopMainTrigger` / `UpdateConditionLoss` (repeating every
    /// second while held) (`autoturret::spin`)
    SetFullySpun,
    StopMainTrigger,
    SpinConditionLoss,
    /// `HelicopterDebris.OnCooledDown` (`item_physics::gib`)
    DebrisCooledDown,
    /// `BaseProjectile.ServerUse`'s delayed `ProcessHit` (`autoturret::fire::DelayedHits`)
    DelayedHits,
    /// A scheduled event entity's delayed call (`crate::events::Timer`).
    Event(crate::events::Timer),
    /// `VehicleEngineController.FinishStartingEngine` (`vehicle::engine`)
    FinishStartingEngine,
    /// `MotorRowboat.CheckInvalidBoat` / `ActualDeath` (`vehicle::boat_load`)
    CheckInvalidBoat,
    BoatActualDeath,
    /// `MotorRowboat.OnDied`'s `BaseVehicle.DismountAllPlayers` (`vehicle::boat_load`)
    DismountAllPlayers,
    /// `HotAirBalloon.ScheduleOff` (`vehicle::engine::boat`)
    BalloonScheduleOff,
    /// `DeployableSiegeExplosive.ActuallyExplode` (`vehicle::siege_explosive`)
    SiegeExplode,
    /// `AttackHelicopterTurret.RefreshGunState` outside lockstep (`vehicle::engine::turret`)
    HeliTurretRefresh,
    /// `DroppedItemContainer.RemoveMe` (`combat::drop_loot`)
    DropRemoveMe,
    /// `BaseVehicle.ClearRecentDriver` (`vehicle::base_vehicle`)
    ClearRecentDriver,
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
    /// `BasePlayer.InflictRadsFromContainer` / `CheckRadsInContainer`, repeating (`entity::loot_rads`)
    InflictRads,
    CheckRads,
}

impl Invoke {
    /// Callers that guard with `IsInvoking` / a pending flag keep the first call.
    pub fn keeps_first(self) -> bool {
        matches!(self, Self::UpdateNetworkStage | Self::SendItemUpdate)
    }

    /// Due only on vanilla's frames ([`crate::clocks::grid::invoke_frame_reached`]), not on a free step
    /// between them. TODO: every InvokeHandler kind, with the late-slot migration (out/clocks/earlyinv.txt).
    pub fn on_vanilla_frame(self) -> bool {
        matches!(self, Self::EnvSyncUpdateNetwork)
    }

    /// Run in `InvokeHandler.LateUpdate`'s slot (`schedule::invokes::run_late_invokes`), after the
    /// frame's Update work, as vanilla's are; the rest still run early in the frame.
    pub fn late(self) -> bool {
        matches!(
            self,
            Self::KillMessage
                | Self::FinishStartingEngine
                | Self::CheckInvalidBoat
                | Self::BoatActualDeath
                | Self::DismountAllPlayers
                | Self::BalloonScheduleOff
                | Self::SiegeExplode
                | Self::Deployable(crate::deployable::Timer::Elevator(_))
                | Self::Event(crate::events::Timer::Hunt(_))
                | Self::FlameTick
                | Self::StopFlameState
                | Self::ClearRecentDriver
                | Self::EnvSyncUpdateNetwork
        )
    }
}

#[derive(Component, Debug, Clone, Default)]
pub struct Invokes(pub Vec<(f32, Invoke)>, Next, Fired);

/// The due times of the kinds `take_due` last fired on the entity (`invoke_lockstep::rearm`'s phase).
#[derive(Debug, Clone, Default)]
struct Fired(Vec<(Invoke, f32)>);

/// Per [`Invoke::late`] class, a lower bound on the earliest due time (`take_due` skips the
/// entity while it is later than now); NaN times never fire, so `refresh` drops them.
#[derive(Debug, Clone, Copy)]
struct Next([f32; 2]);

impl Default for Next {
    fn default() -> Self {
        Self([f32::NEG_INFINITY; 2])
    }
}

impl Invokes {
    fn refresh(&mut self) {
        let mut next = [f32::INFINITY; 2];
        for &(at, kind) in &self.0 {
            let n = &mut next[kind.late() as usize];
            *n = n.min(at);
        }
        self.1 = Next(next);
    }
}

/// `Invoke(action, delay)`. The callers that `CancelInvoke` first (`DelayedBonusSpawn`,
/// `StartBonusGame`) replace a pending call.
pub fn schedule(world: &mut World, e: Entity, kind: Invoke, delay: f32) {
    let at = world.resource::<SimTime>().seconds() + delay;
    schedule_at(world, e, kind, at);
}

/// [`schedule`] from a caller's `Time.time` `now` (a pinned tick's `tt`, not this step's clock):
/// due at `now + delay`.
pub fn schedule_from(world: &mut World, e: Entity, kind: Invoke, now: f32, delay: f32) {
    schedule_at(world, e, kind, now + delay);
}

fn schedule_at(world: &mut World, e: Entity, kind: Invoke, at: f32) {
    let mut inv = world.get::<Invokes>(e).cloned().unwrap_or_default();
    if kind.keeps_first() && inv.0.iter().any(|(_, k)| *k == kind) {
        return;
    }
    inv.0.retain(|(_, k)| *k != kind);
    inv.0.push((at, kind));
    inv.refresh();
    world.entity_mut(e).insert(inv);
}

/// `CancelInvoke(action)`.
pub fn cancel(world: &mut World, e: Entity, kind: Invoke) {
    if let Some(mut inv) = world.get_mut::<Invokes>(e) {
        inv.0.retain(|(_, k)| *k != kind);
    }
}

/// When `kind` is next due on `e` (`IsInvoking`), if pending.
pub fn due_at(world: &World, e: Entity, kind: Invoke) -> Option<f32> {
    world.get::<Invokes>(e)?.0.iter().find(|(_, k)| *k == kind).map(|(at, _)| *at)
}

/// The due `kind` last fired at on `e`, while its run re-arms it.
pub fn fired_at(world: &World, e: Entity, kind: Invoke) -> Option<f32> {
    world.get::<Invokes>(e)?.2.0.iter().find(|(k, _)| *k == kind).map(|&(_, at)| at)
}

/// Takes every invoke due at `now` whose [`Invoke::late`] is `late`: `(net id, due time, entity,
/// kind)` in entity-id then time order.
pub fn take_due(world: &mut World, late: bool) -> Vec<(u64, f32, Entity, Invoke)> {
    let now = world.resource::<SimTime>().seconds();
    let mut due = Vec::new();
    let maybe: Vec<(Entity, u64)> = with_query::<(Entity, &super::Networkable, &Invokes), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, _, inv)| inv.1.0[late as usize] <= now).map(|(e, net, _)| (e, net.id.0)).collect()
    });
    for (e, id) in maybe {
        let held: Vec<f32> = world.get::<Invokes>(e).map_or(Vec::new(), |inv| {
            inv.0.iter().filter(|&&(at, kind)| kind.on_vanilla_frame() && at <= now && !crate::clocks::grid::invoke_frame_reached(world, at)).map(|&(at, _)| at).collect()
        });
        let Some(mut inv) = world.get_mut::<Invokes>(e) else { continue };
        if inv.0.iter().all(|&(at, kind)| at > now || kind.late() != late) {
            inv.bypass_change_detection().refresh();
            continue;
        }
        let mut fired = Vec::new();
        inv.0.retain(|&(at, kind)| {
            let fire = at <= now && kind.late() == late && !(kind.on_vanilla_frame() && held.contains(&at));
            if fire {
                due.push((id, at, e, kind));
                fired.push((kind, at));
            }
            !fire
        });
        inv.2 = Fired(fired);
        inv.refresh();
    }
    // Entities are unique per net id, so the query's order does not reach the result.
    due.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    due
}
