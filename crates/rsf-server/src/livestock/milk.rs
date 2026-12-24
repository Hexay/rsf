//! port: Cow.MilkCow (`IsVisible(3)`, `CallsPerSecond(5)`) → `TryMilk`, and the milk timer
//! (`PersistentTimer` id 5: `onStarted` clears `MilkReady`, `onElapsed` = `EnableMilking`).

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, PersistentTimer};

use super::Timer;
use super::genes::{self, Gene};
use super::herd::set_networked_flag;
use super::timers::Persistent;
use crate::base::flags;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::gather::give::{GiveReason, create, give_item};
use crate::truth::livestock::LivestockFields;
use crate::truth::{ItemDefinitions, Prefabs};

pub const MILK_COW: u32 = 3_387_078_280;
/// `Cow.MilkReady`.
const MILK_READY: i32 = flags::RESERVED9;
/// `Cow.MilkTimerId`.
const MILK_TIMER: i32 = 5;
pub(super) const TIMER: Persistent = Persistent { id: MILK_TIMER, fire: Timer::EnableMilking };

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if msg.name_id != MILK_COW {
        return Ok(false);
    }
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, target, msg.name_id) else { return Ok(false) };
    if crate::rpc_surface::dispatch::conditions(world, player, target, decl, msg)? {
        try_milk(world, player, target);
    }
    Ok(true)
}

/// A `Cow`'s livestock fields.
fn cow(world: &World, e: Entity) -> Option<&LivestockFields> {
    let info = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))?;
    info.fields.livestock.as_ref().filter(|_| info.is("Cow"))
}

/// `BaseCombatEntity.IsDead` of an animal (no `Combat` yet: never hurt, alive).
pub fn animal_dead(world: &World, e: Entity) -> bool {
    world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead)
}

/// port: Cow.CanBeMilked (the player is never null here).
#[crate::probe::hit]
fn can_be_milked(world: &World, e: Entity, f: &LivestockFields) -> bool {
    !animal_dead(world, e) && !f.infant && !super::sync::of(world, e).is_male && flags::has(world, e, MILK_READY)
}

/// Cow.TryMilk, Harmony-routed (`MilkCooldown` = what the prefixes left).
pub fn try_milk(world: &mut World, player: Entity, e: Entity) -> bool {
    let Some(cooldown) = cow(world, e).and_then(|f| f.milk.as_ref()).map(|m| m.2) else {
        return try_milk_with(world, player, e, None);
    };
    let mut milked = false;
    crate::plugins::route_entity::try_milk(world, e, player, cooldown, |w, c| milked = try_milk_with(w, player, e, Some(c)));
    milked
}

/// port: Cow.MilkedAmount — max(1, round(MilkAmount × Yield)); none for a cow without milk.
#[crate::probe::hit]
pub fn milked_amount_unrouted(world: &World, e: Entity) -> Option<i32> {
    let amount = cow(world, e)?.milk.as_ref()?.1;
    let scale = genes::scale(super::sync::of(world, e).genes, Gene::Yield, &super::convars::of(world));
    Some(super::husbandry::round_to_int(amount as f32 * scale).max(1))
}

/// port: Cow.TryMilk — an untrusting cow is grabbed instead (`OnGrabbedBy`: the FSM's, pinned);
/// the cooldown `MilkCooldown / Yield` (`cooldown`: the field's value, the prefab's when none).
/// `Analytics.Azure.OnLivestockCowMilked` is not ported.
#[crate::probe::hit]
pub fn try_milk_with(world: &mut World, player: Entity, e: Entity, cooldown: Option<f32>) -> bool {
    let Some(f) = cow(world, e).cloned() else { return false };
    if !can_be_milked(world, e, &f) {
        return false;
    }
    if !super::trust::trusts_to_handle(world, player, e) {
        super::lead::on_grabbed_by(world, player, e);
        return false;
    }
    let scale = genes::scale(super::sync::of(world, e).genes, Gene::Yield, &super::convars::of(world));
    let Some((item, _, prefab_cooldown)) = f.milk else { return false };
    let cooldown = cooldown.unwrap_or(prefab_cooldown);
    let native = milked_amount_unrouted(world, e).unwrap_or(1);
    let n = crate::plugins::route_entity::milked_amount(world, e, native);
    let itemid = world.resource::<ItemDefinitions>().by_name(&item).map(|d| d.itemid);
    if let Some(milk) = itemid.and_then(|id| create(world, id, n)) {
        give_item(world, player, milk, GiveReason::Generic);
        if let Some(fx) = &f.milk_effect {
            let zero = rsf_physics::v3(0.0, 0.0, 0.0);
            crate::combat::effects::run_on(world, fx, e, 0, zero, zero, 0, 0);
        }
    }
    start_timer(world, e, cooldown / scale);
    true
}

/// port: PersistentTimer.Start of the milk timer — `onStarted` = `SetMilkReady(false)`.
#[crate::probe::hit]
fn start_timer(world: &mut World, e: Entity, duration: f32) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    TIMER.start(world, e, now, duration);
    set_networked_flag(world, e, MILK_READY, false);
}

/// `PersistentTimerSet.CopyTo`'s milk timer (`ReplaceWith`): only between cows (the only ones that
/// register id 5); a start runs `onStarted`.
pub(super) fn copy_timer(world: &mut World, from: Entity, to: Entity, now: f32) {
    if cow(world, from).is_none() || cow(world, to).is_none() {
        return;
    }
    if TIMER.copy(world, from, to, now) {
        set_networked_flag(world, to, MILK_READY, false);
    }
}

/// port: Cow.EnableMilking (the timer's `onElapsed`).
#[crate::probe::hit]
pub fn enable_milking(world: &mut World, e: Entity) {
    set_networked_flag(world, e, MILK_READY, true);
}

/// port: PersistentTimerSet.Load of a cow's milk timer (`LivestockAnimal.Load`, fromDisk): a
/// running one starts again for what was left; flags load as saved, so `onStarted` changes nothing.
/// Only a cow registers timer id 5; `Prefabs` is out of the world during the load.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    let Some(t) = disk.livestock_animal.as_deref().and_then(|l| l.timers.iter().find(|t| t.id == MILK_TIMER)) else { return };
    if t.remaining > 0.0 {
        let now = world.resource::<crate::sim::SimTime>().seconds();
        TIMER.start(world, e, now, t.remaining);
    } else if let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(e)
        && let Some(b) = r.0.base_entity.as_mut()
    {
        b.flags |= MILK_READY;
    }
}

/// port: PersistentTimerSet.Save of the milk timer: running = its invoke pending, `RemainingFrom`
/// the save time; registered last (`Cow.ServerInit` after the base timers).
#[crate::probe::hit]
pub fn save(world: &World, uid: u64, time: f32, timers: &mut Vec<PersistentTimer>) {
    let Some(e) = world.resource::<NetIndex>().0.get(&NetId(uid)).copied() else { return };
    if cow(world, e).is_none() {
        return;
    }
    timers.retain(|t| t.id != MILK_TIMER);
    if let Some(at) = TIMER.due(world, e) {
        timers.push(PersistentTimer { id: MILK_TIMER, remaining: (at - time).max(0.0) });
    }
}
