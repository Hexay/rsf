//! `LootContainer`'s refresh countdown (`minSecondsBetweenRefresh`..`maxSecondsBetweenRefresh`):
//! started by `SpawnLoot` or a loaded record, `SpawnLoot` again when it runs out, saved as what is
//! left of it. The countdown is the pending `SpawnLoot` invoke itself (`isLootCountdownRunning` =
//! `IsInvoking`; its clock: `refresh_clock`): no component of its own, since a new archetype on
//! every loot container reorders other queries (bevy-query-order gotcha, `entity::net_cached`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LootContainer as ProtoLootContainer};

use super::LootInventory;
use super::refresh_clock::{SPAWN_LOOT, invoke_countdown};
use crate::entity::Networkable;
use crate::entity::invoke::{Invoke, Invokes};
use crate::entity::save::SaveInfo;
use crate::truth::loot::{LootTable, LootTables};

/// `timeAtLootCountdownStarted` / `currentLootCountdownLength`: what is left is `length − (now −
/// started)` in f32, as vanilla rounds it (a loaded one starts at the load with the saved rest).
/// `action` is the invoked method (`refresh_clock::SPAWN_LOOT` for a `LootContainer`). One per
/// container, so any two compare equal: the invoke matches by kind.
#[derive(Debug, Clone, Copy, Default)]
pub struct Countdown {
    pub started: f32,
    pub length: f32,
    pub action: &'static str,
}

impl PartialEq for Countdown {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Countdown {}

impl Countdown {
    pub fn left(self, now: f32) -> f32 {
        self.length - (now - self.started)
    }
}

pub fn running(world: &World, e: Entity) -> Option<Countdown> {
    world.get::<Invokes>(e)?.0.iter().find_map(|(_, k, _)| match k {
        Invoke::SpawnLoot(c) => Some(*c),
        _ => None,
    })
}

pub(super) fn table(world: &World, e: Entity) -> Option<LootTable> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<LootTables>().0.get(&prefab).cloned()
}

/// port: LootContainer.get_shouldRefreshContents
#[crate::probe::hit(vector = super::refresh_vector::should_refresh_contents)]
pub(super) fn refreshes(t: &LootTable) -> bool {
    t.min_refresh > 0.0 && t.max_refresh > 0.0
}

/// The tag of a refreshing container's pinned loot draws (`rand::with_scope`): vanilla's `loot`
/// record before its `SpawnLoot`, tools/replay draws.rs.
pub(super) fn draw_scope(world: &World, e: Entity) -> Option<u64> {
    table(world, e).filter(refreshes)?;
    let id = world.get::<Networkable>(e)?.id.0;
    Some(stand_in(world, id).unwrap_or(id))
}

/// How far from now (pins' clock) a vanilla container's `SpawnLoot` may be and still be this one.
const STAND_IN_REACH: f64 = 1.0;

/// A container ours spawned under an id of its own has no calls tagged with it: it takes those of
/// the nearest-in-time vanilla container that no loot container of ours holds the id of.
fn stand_in(world: &World, id: u64) -> Option<u64> {
    let d = world.get_resource::<crate::rand::Draws>().filter(|d| !d.tag_open(id))?;
    let now = crate::populate::pinned::clock(world)?;
    let times = &world.get_resource::<crate::gather::pins::SpawnPins>()?.clocks.draw_tag_times;
    let index = &world.resource::<crate::entity::NetIndex>().0;
    let ours = |tag: u64| index.get(&crate::entity::NetId(tag)).is_some_and(|&x| world.get::<LootInventory>(x).is_some());
    times
        .iter()
        .filter_map(|(k, &t)| Some((k.parse::<u64>().ok()?, (t - now).abs())))
        .filter(|&(tag, dt)| dt <= STAND_IN_REACH && d.tag_open(tag) && !ours(tag))
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
        .map(|(tag, _)| tag)
}

/// port: LootContainer.StartLootRefreshCountdown — `length` or a fresh `Random.Range(min, max)`.
#[crate::probe::hit]
fn start(world: &mut World, e: Entity, t: &LootTable, length: Option<f32>) {
    let length = length.unwrap_or_else(|| {
        let r = crate::rand::range_after_recorded(world, "LootContainer.StartLootRefreshCountdown", t.min_refresh, t.max_refresh);
        // Unity's Range lerps the bounds: equal ones (a hackable crate's ∞) come back as they are.
        if t.min_refresh == t.max_refresh { t.min_refresh } else { r }
    });
    let started = crate::determinism::start::time(world);
    invoke_countdown(world, e, Countdown { started, length, action: SPAWN_LOOT },length);
}

/// port: LootContainer.Load (fromDisk) — a refreshing container resumes its saved countdown, else
/// (`initialLootSpawn`) starts one. A running server's save (`SpawnPins::live_save`) without one had
/// none running.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    let Some(t) = table(world, e).filter(refreshes) else {
        return;
    };
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|s| s.live_save);
    match disk.loot_container.as_deref() {
        Some(lc) if resume_recorded(world, e, lc.countdown_time_remaining) => {}
        Some(lc) => start(world, e, &t, Some(lc.countdown_time_remaining)),
        None if t.initial_loot_spawn && !live => start(world, e, &t, None),
        None => {}
    }
}

/// A live save's countdown as vanilla kept running it, when its save was recorded (`save_loot`,
/// matched by the saved remainder): its unsaved start and length, not a restart at the load, so
/// what is left later rounds as vanilla's `length − (now − started)`.
fn resume_recorded(world: &mut World, e: Entity, saved: f32) -> bool {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else {
        return false;
    };
    let rec = world.get_resource::<crate::gather::pins::SpawnPins>().filter(|_| crate::entity::id_pins::vanilla_rows(world, id)).and_then(|p| {
        let u = p.clocks.save_loot.get(&id.to_string())?.iter().find_map(|t| t.unsaved.filter(|u| u[2] == saved.to_bits()))?;
        Some((f32::from_bits(u[0]), f32::from_bits(u[1])))
    });
    let Some((started, length)) = rec else {
        return false;
    };
    let delay = started + length - world.resource::<crate::sim::SimTime>().seconds();
    invoke_countdown(world, e, Countdown { started, length, action: SPAWN_LOOT },delay);
    true
}

/// The countdown `SpawnLoot` starts after populating a new container (`LootContainer.ServerInit`);
/// one refreshed on vanilla's ticks takes the recorded one (ours' ids are vanilla's there).
pub fn after_spawn_loot(world: &mut World, e: Entity) {
    match table(world, e).filter(refreshes) {
        Some(t) if crate::clocks::loot_by_ticks(world, e) => restart(world, e, &t),
        Some(t) => start(world, e, &t, None),
        None => {}
    }
}

/// The invoke's end: `SpawnLoot`, unless the container refreshes on vanilla's ticks only
/// (`clocks::loot_by_ticks`).
pub fn countdown_ran_out(world: &mut World, e: Entity) {
    if !crate::clocks::loot_by_ticks(world, e) {
        spawn_loot(world, e);
    }
}

/// The countdown restart: as long as vanilla's when recorded (`clocks::loot_countdown`).
fn restart(world: &mut World, e: Entity, t: &LootTable) {
    if !start_recorded(world, e, t) {
        start(world, e, t, None);
    }
}

/// Vanilla's countdown that started at about this time, when recorded; whether there was one.
fn start_recorded(world: &mut World, e: Entity, t: &LootTable) -> bool {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else {
        return false;
    };
    let Some((started, length)) = crate::clocks::loot_countdown(world, id, t.min_refresh, t.max_refresh).filter(|_| t.min_refresh != t.max_refresh) else {
        return false;
    };
    let delay = started + length - world.resource::<crate::sim::SimTime>().seconds();
    invoke_countdown(world, e, Countdown { started, length, action: SPAWN_LOOT },delay);
    true
}

/// A container placed by a pin and then unsaved (`populate::pinned`): its `ServerInit` countdown
/// is vanilla's recorded one, which would otherwise read as a refresh (`clocks::loot_by_ticks`).
pub fn take_recorded_countdown(world: &mut World, e: Entity) {
    if let Some(t) = table(world, e).filter(refreshes) {
        start_recorded(world, e, &t);
    }
}

/// port: LootContainer.SpawnLoot (the countdown's invoke) — the inventory cleared and its items
/// removed, `PopulateLoot`, the countdown restarted: in a replay, as long as vanilla's was
/// (`clocks::loot_countdown`; ids of in-window spawns are ours, so only for this path).
#[crate::probe::hit]
pub fn spawn_loot(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else {
        return;
    };
    if world.get::<LootInventory>(e).is_none() || crate::plugins::player_hooks::loot_spawn(world, e) {
        return;
    }
    let Some(LootInventory(mut c)) = world.entity_mut(e).take::<LootInventory>() else {
        return;
    };
    for item in std::mem::take(&mut c.items) {
        crate::building::pay::remove_item(world, &item);
    }
    c.dirty = true;
    crate::item::removes::do_removes(world);
    let vanilla = world.get::<Networkable>(e).map(|n| crate::clocks::loot_items(world, n.id.0)).unwrap_or_default();
    if let Some(&(uid, _)) = vanilla.first() {
        world.resource_mut::<crate::entity::NetIds>().take_next_as(uid);
    }
    let scope = draw_scope(world, e);
    let rest = crate::rand::with_scope(world, scope, |w| super::spawn_loot(w, prefab, &mut c));
    super::drop_overflow(world, e, rest);
    super::first_looter::clear(world, e);
    // Vanilla's spoil jobs key on its uids: only an item-for-item match takes them over.
    if c.items.iter().map(|i| i.itemid).eq(vanilla.iter().map(|v| v.1)) {
        let pairs: Vec<(u64, u64)> = vanilla.iter().zip(&c.items).map(|(v, i)| (v.0, i.uid)).collect();
        pairs.into_iter().for_each(|(v, o)| crate::clocks::alias_spoil(world, v, o));
    }
    crate::clocks::refrigerate_food(world, e, &mut c);
    // Item.SetParent: loot of a container with saving off never saves its held entities
    if world.get::<crate::persist::save_list::Unsaved>(e).is_some() {
        crate::persist::held_saving::forbid(world, &c.items);
    }
    world.entity_mut(e).insert(LootInventory(c));
    if let Some(t) = table(world, e).filter(refreshes) {
        restart(world, e, &t);
    }
}

/// port: LootContainer.GetLootCountdownTimeRemaining — −1 when no countdown runs.
#[crate::probe::hit]
fn countdown_remaining(world: &World, e: Entity) -> f32 {
    running(world, e).map_or(-1.0, |c| c.left(crate::determinism::start::time(world)).max(0.0))
}

/// StringPool id of `Client_ReceiveLootCountdowns`.
const CLIENT_RECEIVE_LOOT_COUNTDOWNS: u32 = 1_384_817_453;
/// `Mathf.Min(count, 32)`.
const MAX_COUNTDOWNS: u16 = 32;

/// port: BasePlayer.Server_RequestLootCountdowns — admins and developers only: up to 32 entity
/// ids, each loot container's remaining countdown (truncated to int) back to the sender.
#[crate::probe::hit]
pub fn request_loot_countdowns(world: &mut World, player: Entity, args: &[u8]) -> Result<(), rsf_net::NetError> {
    use crate::entity::player::{Player, flags};
    let Some((conn, net, admin)) = world.get::<Player>(player).and_then(|p| {
        let net = world.get::<Networkable>(player)?.id;
        Some((p.owner?, net, p.has(flags::IS_ADMIN) || p.has(flags::IS_DEVELOPER)))
    }) else {
        return Ok(());
    };
    if !admin {
        return Ok(());
    }
    let mut r = rsf_net::NetReader::new(args);
    let n = r.u16()?.min(MAX_COUNTDOWNS);
    let mut found = Vec::new();
    for _ in 0..n {
        let id = crate::entity::NetId(r.u64()?);
        if let Some(&e) = world.resource::<crate::entity::NetIndex>().0.get(&id)
            && table(world, e).is_some()
        {
            found.push((id.0, crate::math::cast::f32_i32(countdown_remaining(world, e))));
        }
    }
    let mut out = (found.len() as u16).to_le_bytes().to_vec();
    for (id, secs) in found {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&secs.to_le_bytes());
    }
    crate::entity::rpc::client_rpc(&mut world.resource_mut::<crate::net::Outbox>(), conn, net, CLIENT_RECEIVE_LOOT_COUNTDOWNS, out);
    Ok(())
}

/// port: LootContainer.Save (forDisk) — the countdown's remaining time while it runs.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    crate::entity::save_chain::base(world, e, info, msg, "LootContainer");
    if !info.for_disk || world.get::<LootInventory>(e).is_none() {
        return;
    }
    msg.loot_container = running(world, e).map(|c| {
        Box::new(ProtoLootContainer {
            countdown_time_remaining: c.left(info.game_time(world)),
            ..Default::default()
        })
    });
}

crate::probe::inventory::submit! { crate::entity::save_chain::SaveLink { class: "LootContainer", run: save } }
