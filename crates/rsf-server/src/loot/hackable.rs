//! `HackableLockedCrate` (codelockedhackablecrate, _oilrig, _ghostship): `RPC_Hack`, the 1 s
//! `HackProgress` invoke and its `UpdateHackProgress` broadcast, the unlock, the decay timer and
//! the disk record. A replay snaps the invoke onto vanilla's runs (`rsf.pins` `hack_ticks`): the
//! save does not carry its phase. A CH47's dropped crate lands by `events::fall` (`land`). Not
//! ported: the land check's effect, achievements, clan
//! score, the laptop hit (`OnAttacked` on `laptopcollision`), `OnItemAddedOrRemoved`'s marker kill.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, HackableLockedCrate as ProtoHack};

use crate::base::flags::{RESERVED1, RESERVED3};
use crate::deployable::ctx::{self, Args, Rpc};
use crate::entity::invoke::Invoke;
use crate::entity::net_cached::with_query;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::Networkable;
use crate::persist::load::SavedRecord;

const HACKING: i32 = RESERVED1;
const FULLY_HACKED: i32 = RESERVED3;
/// `hackablelockedcrate.requiredhackseconds`
#[derive(Resource, Debug, Clone, Copy)]
pub struct RequiredHackSeconds(pub f32);

impl Default for RequiredHackSeconds {
    fn default() -> Self {
        Self(900.0)
    }
}

pub fn required_hack_seconds(world: &World) -> f32 {
    world.get_resource::<RequiredHackSeconds>().copied().unwrap_or_default().0
}

/// `hackablelockedcrate.requiredhackseconds <v>`: whether `name` is it.
pub fn set_convar(world: &mut World, name: &str, value: &str) -> bool {
    if name != "hackablelockedcrate.requiredhackseconds" {
        return false;
    }
    if let Ok(v) = value.parse() {
        world.insert_resource(RequiredHackSeconds(v));
    }
    true
}

/// `decaySeconds` (server var, default).
const DECAY_SECONDS: f32 = 7200.0;
const PERIOD: f32 = 1.0;

#[derive(Component, Debug, Clone, Default)]
pub struct HackCrate {
    hack_seconds: f32,
    original_hacker: u64,
    /// `isLootable`
    lootable: bool,
    /// The `HackProgress` invoke's next run (sim seconds) while it repeats.
    next: Option<f32>,
    /// `next` was set while the pins' clock ran (a loaded crate's first run is set before).
    snapped: bool,
    /// Runs made before the pins' clock started (see `snap_loaded`).
    gap_done: u32,
    was_dropped: bool,
    has_landed: bool,
}

/// `SetWasDropped`'s mark, set before `Spawn` (a CH47's crate).
#[derive(Component, Debug, Clone, Copy)]
struct WasDropped;

/// port: HackableLockedCrate.SetWasDropped
#[crate::probe::hit]
pub fn set_was_dropped(world: &mut World, e: Entity) {
    world.entity_mut(e).insert(WasDropped);
    crate::plugins::interact_hooks::answer_one(world, rsf_plugins::Hook::OnCrateDropped, e);
}

pub fn was_dropped(world: &World, e: Entity) -> bool {
    world.get::<WasDropped>(e).is_some()
}

/// port: HackableLockedCrate.LandCheck's hit — `hasLanded` (its effect has no subject here). The
/// fall stands in for the 0.015 s ray: it lands where the ray would hit.
#[crate::probe::hit]
pub fn land(world: &mut World, e: Entity) {
    if let Some(mut h) = world.get_mut::<HackCrate>(e) {
        h.has_landed = true;
    }
}

/// `(isLootable, wasDropped, hasLanded, hackSeconds)` for the events dump.
pub fn dump_state(world: &World, e: Entity) -> Option<(bool, bool, bool, f32)> {
    world.get::<HackCrate>(e).map(|h| (h.lootable, h.was_dropped, h.has_landed, h.hack_seconds))
}

/// `isLootable` of a hackable crate; `None` for anything else.
pub fn is_lootable(world: &World, e: Entity) -> Option<bool> {
    world.get::<HackCrate>(e).map(|h| h.lootable)
}

/// A crate's `Load` (a restored record) and `ServerInit`; nothing for anything else.
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "HackableLockedCrate") {
        return;
    }
    if let Some(saved) = world.get::<SavedRecord>(e).and_then(|r| r.0.hackable_locked_crate.as_deref()).cloned() {
        load(world, e, &saved);
    }
    crate_server_init(world, e);
}

/// port: HackableLockedCrate.Load — fromDisk `hackSeconds` / `originalHackerPlayerId`.
#[crate::probe::hit]
fn load(world: &mut World, e: Entity, saved: &ProtoHack) {
    world.entity_mut(e).insert(HackCrate { hack_seconds: saved.hack_seconds, original_hacker: saved.original_hacker_player_id, ..Default::default() });
}

/// port: HackableLockedCrate.ServerInit — `Init`; a loading save's crate too (ours runs each
/// restored entity's ServerInit after its Load: the PostServerLoad `Init` happens here).
/// port: HackableLockedCrate.PostServerLoad
#[crate::probe::hit]
fn crate_server_init(world: &mut World, e: Entity) {
    init(world, e);
}

/// port: HackableLockedCrate.Init — `events::fall` stands in for the dropped crate's LandCheck
/// invoke; the map marker is a children.json child.
#[crate::probe::hit]
fn init(world: &mut World, e: Entity) {
    let next = is_being_hacked(world, e).then(|| first_run(world, e));
    let lootable = is_fully_hacked(world, e);
    let was_dropped = world.get::<WasDropped>(e).is_some();
    let loaded = world.get::<HackCrate>(e).cloned().unwrap_or_default();
    world.entity_mut(e).insert(HackCrate { lootable, next, snapped: false, was_dropped, has_landed: false, ..loaded });
    refresh_decay(world, e);
}

/// port: HackableLockedCrate.IsBeingHacked
#[crate::probe::hit]
fn is_being_hacked(world: &World, e: Entity) -> bool {
    ctx::has(world, e, HACKING)
}

/// port: HackableLockedCrate.IsFullyHacked
#[crate::probe::hit]
fn is_fully_hacked(world: &World, e: Entity) -> bool {
    ctx::has(world, e, FULLY_HACKED)
}

/// port: HackableLockedCrate.RPC_Hack (guard IsVisible(3)).
#[crate::probe::hit]
pub fn rpc_hack(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if is_being_hacked(world, e) || is_fully_hacked(world, e) {
        return Ok(());
    }
    if crate::plugins::world_hooks::can_hack_crate(world, rpc.player, e) {
        return Ok(());
    }
    let userid = ctx::userid(world, rpc.player);
    if let Some(mut h) = world.get_mut::<HackCrate>(e) {
        h.original_hacker = userid;
    }
    start_hacking(world, e);
    Ok(())
}

/// port: HackableLockedCrate.StartHacking — `BroadcastEntityMessage("HackingStarted")` reaches
/// server-side listeners only (`radiation_sphere`, the oil rigs' CH47 reinforcements).
#[crate::probe::hit]
pub(crate) fn start_hacking(world: &mut World, e: Entity) {
    crate::plugins::world_hooks::single(world, rsf_plugins::Hook::OnCrateHack, e);
    ctx::set(world, e, HACKING, true);
    crate::radiation_sphere::hacking_started(world, e);
    if let Some(at) = crate::entity::bounds::position(world, e) {
        crate::events::ch47::reinforce::entity_message(world, at, "HackingStarted");
    }
    let next = first_run(world, e);
    let snapped = crate::populate::pinned::clock(world).is_some();
    if let Some(mut h) = world.get_mut::<HackCrate>(e) {
        h.next = Some(next);
        h.snapped = snapped;
    }
    let required = required_hack_seconds(world);
    ctx::rpc_group(world, e, "UpdateHackProgress", Args::new().i32(0).i32(crate::math::cast::f32_i32(required)));
    refresh_decay(world, e);
}

/// `InvokeRepeating(HackProgress, 1f, 1f)`'s first run.
fn first_run(world: &World, e: Entity) -> f32 {
    pinned(world, e, ctx::now(world) + PERIOD)
}

/// The recorded run nearest `next` (half a period), when the replay pins this crate's.
fn pinned(world: &World, e: Entity, next: f32) -> f32 {
    recorded_run(world, e, next).unwrap_or(next)
}

fn recorded_run(world: &World, e: Entity, next: f32) -> Option<f32> {
    let uid = ctx::net_id(world, e);
    world
        .get_resource::<crate::gather::pins::SpawnPins>()
        .and_then(|p| p.hack_ticks.get(&uid))
        .and_then(|ticks| crate::populate::pinned::nearest_tick(world, ticks, next, PERIOD / 2.0))
}

/// port: HackableLockedCrate.RefreshDecay — `Invoke(DelayedDestroy, decaySeconds)` anew when
/// `shouldDecay`.
#[crate::probe::hit]
fn refresh_decay(world: &mut World, e: Entity) {
    let kind = Invoke::Kill(crate::entity::invoke_lockstep::kill::HACKABLE_CRATE);
    crate::entity::invoke_lockstep::cancel(world, e, kind);
    if !ctx::prefab(world, e).is_some_and(|p| p.fields.base.hackable_no_decay) {
        crate::entity::invoke_lockstep::invoke(world, e, kind, DECAY_SECONDS);
    }
}

/// The due `HackProgress` runs (every frame: Inbound), in net id order.
pub fn frame(world: &mut World) {
    let now = ctx::now(world);
    snap_loaded(world);
    let mut due: Vec<(u64, Entity, f32)> = with_query::<(Entity, &Networkable, &HackCrate), (), _>(world, |q, world| {
        q.iter(world).filter_map(|(e, n, h)| Some((n.id.0, e, h.next.filter(|&t| t <= now)?))).collect()
    });
    due.sort_unstable_by_key(|d| d.0);
    for (_, e, at) in due {
        // InvokeHandlerBase.DoTick: the next run stays on the invoke's grid.
        let next = pinned(world, e, now + PERIOD - (now - at) % PERIOD);
        let snapped = crate::populate::pinned::clock(world).is_some();
        if let Some(mut h) = world.get_mut::<HackCrate>(e) {
            h.next = Some(next);
            h.snapped = snapped;
            h.gap_done += u32::from(!snapped);
        }
        hack_progress(world, e);
    }
}

/// A run set before the pins' clock started (a crate loaded hacking: `Init` at load, while a
/// replay's window opens after the save gap) snaps onto vanilla's recorded runs once it starts.
fn snap_loaded(world: &mut World) {
    if crate::populate::pinned::clock(world).is_none() {
        return;
    }
    let pending: Vec<(Entity, f32)> = with_query::<(Entity, &HackCrate), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, h)| !h.snapped).filter_map(|(e, h)| Some((e, h.next?))).collect()
    });
    for (e, next) in pending {
        let recorded = recorded_run(world, e, next);
        let vanilla = gap_runs(world, e);
        if let Some(mut h) = world.get_mut::<HackCrate>(e) {
            // a run with no recorded one near it still fires before vanilla's next: it stands for the latest gap run
            let ours = h.gap_done + u32::from(recorded.is_none());
            let next = recorded.unwrap_or(next);
            let missed = vanilla.saturating_sub(ours);
            tracing::debug!("hack: crate {e:?} snapped, vanilla gap runs {vanilla}, ours {ours}, +{missed}");
            h.next = Some(next);
            h.snapped = true;
            h.hack_seconds += f32::from(u16::try_from(missed).unwrap_or(u16::MAX));
        }
    }
}

/// The recorded runs between the load and the pins' clock start: vanilla's invoke kept running
/// through the save gap (a live snapshot), ours' `Init` restarted it a period after the load;
/// the caller subtracts ours' own runs in that gap (`gap_done`).
fn gap_runs(world: &World, e: Entity) -> u32 {
    let (Some(clock), Some(loaded)) = (crate::populate::pinned::clock(world), world.get_resource::<crate::persist::clocks::LoadedAt>()) else { return 0 };
    let uid = ctx::net_id(world, e);
    let Some(ticks) = world.get_resource::<crate::gather::pins::SpawnPins>().and_then(|p| p.hack_ticks.get(&uid)) else { return 0 };
    let start = f64::from(world.resource::<crate::sim::SimTime>().seconds()) - clock;
    let load = f64::from(loaded.time) - start;
    u32::try_from(ticks.iter().filter(|&&t| t > load && t <= clock).count()).unwrap_or(u32::MAX)
}

/// port: HackableLockedCrate.HackProgress
#[crate::probe::hit]
fn hack_progress(world: &mut World, e: Entity) {
    let required = required_hack_seconds(world);
    let Some(mut h) = world.get_mut::<HackCrate>(e) else { return };
    h.hack_seconds += 1.0;
    let seconds = h.hack_seconds;
    if seconds > required {
        crate::plugins::event_hooks::one(world, rsf_plugins::Hook::OnCrateHackEnd, e);
        let Some(mut h) = world.get_mut::<HackCrate>(e) else { return };
        h.lootable = true;
        h.next = None;
        refresh_decay(world, e);
        ctx::set_local(world, e, FULLY_HACKED, true);
        ctx::set_local(world, e, HACKING, false);
        ctx::update(world, e);
    }
    let args = Args::new().i32(crate::math::cast::f32_i32(seconds)).i32(crate::math::cast::f32_i32(required));
    ctx::rpc_group(world, e, "UpdateHackProgress", args);
}

/// `HackableLockedCrate.Save` of a crate; nothing for anything else.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(h) = world.get::<HackCrate>(e) {
        save_crate(h, info, msg);
    }
}

/// port: HackableLockedCrate.Save — `hackableLockedCrate` on disk only.
#[crate::probe::hit]
fn save_crate(h: &HackCrate, info: SaveInfo, msg: &mut ProtoEntity) {
    msg.hackable_locked_crate = info.for_disk.then(|| {
        Box::new(ProtoHack { hack_seconds: h.hack_seconds, original_hacker_player_id: h.original_hacker })
    });
}
