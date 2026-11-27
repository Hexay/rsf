//! RespawnableLootFridge (the supermarket freezers): a `Fridge` whose `ContainerIOEntity` inventory
//! refills itself. Every refresh is a reduced spawn (only once opened since the last full one),
//! every `refreshesForFullRefresh`-th a full one. The countdown is a refresh `Countdown` with
//! action [`ELAPSED`] (`refresh_clock`); save/load: `fridge_disk`; power side: rsf-io `fridge`.

use bevy_ecs::prelude::*;

use super::LootInventory;
use super::refresh::{Countdown, running};
use crate::base::flags::{OPEN, RESERVED8, RESERVED10};
use crate::deployable::ctx;
use crate::entity::invoke::{self, Invoke};
use crate::entity::invoke_handler::{self, InvokeHandler};
use crate::item::container_flags::NO_ITEM_INPUT;

pub const ELAPSED: &str = "RespawnableLootFridge.OnLootRefreshElapsed";

/// `refreshesUntilFullSpawn`, `openedSinceFullSpawn`, `FirstLooterId`, the instance's
/// `min`/`maxSecondsBetweenRefresh` (the prefab's until set), and the last countdown's
/// `timeAtLootCountdownStarted`/`currentLootCountdownLength` (kept after it ends, as vanilla's).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Fridge {
    pub refreshes_until_full: i32,
    pub opened_since_full: bool,
    pub first_looter: u64,
    pub min: f32,
    pub max: f32,
    pub started: f32,
    pub length: f32,
}

impl Fridge {
    /// `shouldRefreshContents`.
    pub fn refreshes(&self) -> bool {
        self.min > 0.0 && self.max > 0.0
    }
}

/// The prefab's serialized settings.
pub(crate) struct Settings {
    pub min: f32,
    pub max: f32,
    pub refreshes_for_full: i32,
    pub initial: bool,
    pub block_input: bool,
    pub requires_power: bool,
}

impl Settings {
    /// `FullRefreshInterval`.
    pub fn interval(&self) -> i32 {
        self.refreshes_for_full.max(1)
    }
}

pub(crate) fn settings(world: &World, e: Entity) -> Option<Settings> {
    let f = ctx::prefab(world, e).filter(|p| p.is(rsf_io::fridge::TYPE))?.io.clone()?;
    let n = |k: &str| f.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
    let b = |k: &str| f.get(k).and_then(serde_json::Value::as_bool).unwrap_or(false);
    Some(Settings {
        min: n("minSecondsBetweenRefresh") as f32,
        max: n("maxSecondsBetweenRefresh") as f32,
        refreshes_for_full: n("refreshesForFullRefresh") as i32,
        initial: b("initialLootSpawn"),
        block_input: b("blockPlayerItemInput"),
        requires_power: b("requiresPowerToOpen"),
    })
}

pub(crate) fn state(world: &World, e: Entity) -> Fridge {
    world.get::<Fridge>(e).copied().unwrap_or_else(|| {
        let (min, max) = settings(world, e).map_or((0.0, 0.0), |s| (s.min, s.max));
        Fridge { min, max, ..Default::default() }
    })
}

pub(crate) fn update(world: &mut World, e: Entity, f: impl FnOnce(&mut Fridge)) {
    let mut s = state(world, e);
    f(&mut s);
    world.entity_mut(e).insert(s);
}

/// A restore of a live snapshot (the bench, window replays), not a reload.
pub(super) fn live_save(world: &World) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save)
}

/// The countdown again from the component's `started`/`length` (vector fields).
pub(super) fn rearm(world: &mut World, e: Entity) {
    let f = state(world, e);
    cancel_countdown(world, e);
    let left = f.length - (world.resource::<crate::sim::SimTime>().seconds() - f.started);
    super::refresh_clock::invoke_countdown(world, e, Countdown { started: f.started, length: f.length, action: ELAPSED }, left);
}

/// `inventory.SetFlag(NoItemInput, true)`.
pub(super) fn block_item_input(world: &mut World, e: Entity) {
    if let Some(mut c) = world.get_mut::<LootInventory>(e) {
        c.0.flags |= NO_ITEM_INPUT;
        c.0.dirty = true;
    }
}

/// port: RespawnableLootFridge.ServerInit — after Fridge's and ContainerIOEntity's
/// (`loot::container_io`, `io::spawn`) and a restored one's Load (`fridge_disk::load`). Gotcha:
/// it resets `refreshesUntilFullSpawn` after Load, as vanilla does; a live snapshot keeps it.
#[crate::probe::hit(vector = super::fridge_vector::server_init)]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(s) = settings(world, e) else { return };
    let restoring = world.contains_resource::<crate::stability::LoadingSave>();
    ctx::set_local(world, e, RESERVED10, s.requires_power);
    crate::io::mirror_flags(world, e, ctx::flags(world, e));
    if !live_save(world) {
        update(world, e, |f| f.refreshes_until_full = s.interval());
    }
    if s.initial && !restoring {
        refresh_loot(world, e, true);
    }
    if s.block_input && !restoring {
        block_item_input(world, e);
    }
}

/// port: RespawnableLootFridge.OnLootRefreshElapsed — its countdown's record already ended.
#[crate::probe::hit]
pub fn on_loot_refresh_elapsed(world: &mut World, e: Entity) {
    let full = state(world, e).refreshes_until_full <= 1;
    refresh_loot(world, e, full);
}

/// port: RespawnableLootFridge.RefreshLoot — a reduced spawn of a fridge unopened since its full
/// one (or with no reduced slots) only advances the cycle.
/// port: RespawnableLootFridge.PopulateLoot
#[crate::probe::hit]
pub fn refresh_loot(world: &mut World, e: Entity, full_spawn: bool) {
    let Some(t) = super::refresh::table(world, e) else { return };
    if world.get::<LootInventory>(e).is_none() {
        return;
    }
    if !full_spawn && (!state(world, e).opened_since_full || t.reduced_slots.is_empty()) {
        return advance_refresh_cycle(world, e, false);
    }
    let Some(LootInventory(mut c)) = world.entity_mut(e).take::<LootInventory>() else { return };
    for item in std::mem::take(&mut c.items) {
        crate::building::pay::remove_item(world, &item);
    }
    c.dirty = true;
    let slots = if full_spawn { t.slots.clone() } else { t.reduced_slots.clone() };
    let table = crate::truth::loot::LootTable { slots, ..Default::default() };
    super::fill::fill_loot(world, &table, &mut c, "RespawnableLootFridge.PopulateLoot");
    crate::clocks::refrigerate_food(world, e, &mut c);
    world.entity_mut(e).insert(LootInventory(c));
    let open = ctx::flags(world, e) & OPEN != 0;
    update(world, e, |f| {
        f.first_looter = 0;
        if full_spawn {
            f.opened_since_full = open;
        }
    });
    advance_refresh_cycle(world, e, full_spawn);
}

/// port: RespawnableLootFridge.AdvanceRefreshCycle
#[crate::probe::hit]
pub fn advance_refresh_cycle(world: &mut World, e: Entity, full_spawn: bool) {
    let Some(s) = settings(world, e) else { return };
    update(world, e, |f| f.refreshes_until_full = if full_spawn { s.interval() } else { (f.refreshes_until_full - 1).max(1) });
    cancel_countdown(world, e);
    if state(world, e).refreshes() {
        start_countdown(world, e, None);
    }
}

/// port: RespawnableLootFridge.StartLootRefreshCountdown — `countdownLength` or `Random.Range(min, max)`.
#[crate::probe::hit]
pub fn start_countdown(world: &mut World, e: Entity, countdown_length: Option<f32>) {
    if settings(world, e).is_none() {
        return;
    }
    let s = state(world, e);
    cancel_countdown(world, e);
    let started = world.resource::<crate::sim::SimTime>().seconds();
    let length = countdown_length.unwrap_or_else(|| crate::rand::range(world, "RespawnableLootFridge.StartLootRefreshCountdown", s.min, s.max));
    update(world, e, |f| (f.started, f.length) = (started, length));
    invoke_refresh_loot(world, e, length);
}

/// `Invoke(actionRefreshLoot, delay)`: the countdown of the component's `started`/`length`.
pub fn invoke_refresh_loot(world: &mut World, e: Entity, delay: f32) {
    let f = state(world, e);
    super::refresh_clock::invoke_countdown(world, e, Countdown { started: f.started, length: f.length, action: ELAPSED }, delay);
}

/// port: RespawnableLootFridge.CancelLootRefreshCountdown
#[crate::probe::hit]
pub fn cancel_countdown(world: &mut World, e: Entity) {
    cancel_refresh_loot(world, e);
}

/// `CancelInvoke(actionRefreshLoot)` (a no-op when not invoking).
pub fn cancel_refresh_loot(world: &mut World, e: Entity) {
    if running(world, e).is_some() {
        invoke::cancel(world, e, Invoke::SpawnLoot(Countdown::default()));
    }
    if world.contains_resource::<InvokeHandler>() {
        invoke_handler::cancel_invoke(world, e, ELAPSED);
    }
}

/// port: RespawnableLootFridge.DoServerDestroy — the countdown cancelled (then ContainerIOEntity's).
#[crate::probe::hit(vector = super::fridge_vector::do_server_destroy)]
pub fn do_server_destroy(world: &mut World, e: Entity) {
    if settings(world, e).is_some() {
        cancel_countdown(world, e);
    }
}

/// port: RespawnableLootFridge.CanBeLooted — not while it needs power and has none (then
/// ContainerIOEntity's, which passes). Other classes pass: Reserved10 means something else on
/// them (a SAM site's).
#[crate::probe::hit]
pub fn can_be_looted(world: &World, e: Entity) -> bool {
    if !ctx::is(world, e, rsf_io::fridge::TYPE) {
        return true;
    }
    let f = ctx::flags(world, e);
    !(f & RESERVED10 != 0 && f & RESERVED8 == 0)
}

/// `ItemOwnershipPhrases.LootedPhrase`.
const LOOTED: &str = "ownership.looted";

/// port: RespawnableLootFridge.OnStartBeingLooted — opened since the full spawn; the first looter
/// takes the items' ownership; then BaseEntity's (`true`). Ours has no invisible players.
#[crate::probe::hit]
pub fn on_start_being_looted(world: &mut World, e: Entity, player: Entity) -> bool {
    if settings(world, e).is_some() {
        take_first_looter(world, e, player);
    }
    true
}

fn take_first_looter(world: &mut World, e: Entity, player: Entity) {
    let first = state(world, e).first_looter == 0;
    let userid = ctx::userid(world, player);
    update(world, e, |f| {
        f.opened_since_full = true;
        if first {
            f.first_looter = userid;
        }
    });
    if !first {
        return;
    }
    let Some(mut items) = world.get_mut::<LootInventory>(e).map(|mut l| std::mem::take(&mut l.0.items)) else { return };
    for item in &mut items {
        crate::item_create::set_ownership_by(world, item, player, LOOTED);
    }
    if let Some(mut l) = world.get_mut::<LootInventory>(e) {
        l.0.items = items;
    }
}

/// port: RespawnableLootFridge.CloseAllLooters — every player looting it `EndLooting`.
#[crate::probe::hit]
pub fn close_all_looters(world: &mut World, e: Entity) {
    let looters: Vec<Entity> = world
        .query::<(Entity, &super::panel::Looting)>()
        .iter(world)
        .filter(|(_, l)| l.source == Some(e))
        .map(|(p, _)| p)
        .collect();
    for p in looters {
        super::panel::clear(world, p);
    }
}
