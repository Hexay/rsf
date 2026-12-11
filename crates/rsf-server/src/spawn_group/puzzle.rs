//! A puzzle reset on an `ElectricGenerator`: PostServerLoad's `Invoke(ForcePuzzleReset, 4)`
//! (start list) resets it — its spawn groups cleared and respawned 1 s later, its reset objects
//! told (`OnPuzzleReset`), its reset tick restarted at a drawn phase.

use bevy_ecs::prelude::*;

use super::spawn::clear;
use super::{SpawnGroups, action, boat, spawn};
use crate::entity::invoke_handler::{InvokeAction, InvokeHandler};
use crate::rand;

/// A puzzle reset's invoke sender: its `GetSpawnGroups`, indices into `SpawnGroups::live`.
#[derive(Component, Debug, Clone)]
pub struct Puzzle(pub Vec<usize>);

/// On the entity carrying a puzzle reset: the reset's sender.
#[derive(Component, Debug, Clone, Copy)]
pub struct PuzzleOf(pub Entity);

/// The reset tick's census id, on the reset's sender (`tick_id`).
#[derive(Component, Debug, Clone, Copy)]
pub struct TickId(pub u64);

/// The det start's `GetSpawnGroups` order: tools/tap SpawnOrder sorts the overlap's list by
/// `InvokeOrder.Where` (ordinal) in det mode; elsewhere the dump's overlap order stands.
pub fn det_group_order(world: &mut World, sender: Entity) {
    let Some(mut groups) = world.get::<Puzzle>(sender).map(|p| p.0.clone()) else { return };
    let live = &world.resource::<SpawnGroups>().live;
    groups.sort_by(|&a, &b| live[a].def.place.as_bytes().cmp(live[b].def.place.as_bytes()));
    world.entity_mut(sender).insert(Puzzle(groups));
}

/// The id vanilla's census keys `ResetTick`'s jitter by: vanilla logs id 0 for every one,
/// generator-borne too, so its place's (`determinism::census::place_id`); kept on `sender` for
/// `reset_timer`.
pub fn tick_id(world: &mut World, sender: Entity, place: &str) -> u64 {
    let id = crate::determinism::census::place_id(place);
    world.entity_mut(sender).insert(TickId(id));
    id
}

/// The `GetResetObjects` with an `OnPuzzleReset` ours ports, on the reset's sender.
#[derive(Component, Debug, Clone, Default)]
pub struct ResetObjects(pub Vec<ResetObject>);

#[derive(Debug, Clone)]
pub enum ResetObject {
    Boats(boat::Manager),
    Radiation(Entity),
    /// `OilRigResetNotification`: its `WorldNotificationConfig.NotificationType` and position.
    Notify(i32, crate::math::Vec3),
}

/// `OilRigResetNotification.oilRigType` (rsf-assets-scan: oilrig_1 Large) as the notification type
/// (`SmallOilRigReset` 2, `LargeOilRigReset` 3).
fn oil_rig_notification(place: &str) -> Option<i32> {
    let path = place.rsplit_once('@')?.0;
    if !path.ends_with("/OilRigResetNotification") {
        return None;
    }
    Some(if path.contains("/oilrig_1.prefab/") { 3 } else { 2 })
}

/// The reset objects at `places` (`$resetObjects`): a boat spawner by its place, a radiation
/// sphere by its position, an oil rig's reset notification. The rest (landing trigger,
/// achievements) have no server state ours keeps.
pub fn reset_objects(world: &mut World, places: &[String]) -> ResetObjects {
    let mut out = Vec::new();
    for p in places {
        if let (Some(kind), Some(at)) = (oil_rig_notification(p), position_of(p)) {
            out.push(ResetObject::Notify(kind, at));
            continue;
        }
        let spawner = world.resource::<SpawnGroups>().boats.iter().position(|b| &b.place == p);
        if let Some(spawner) = spawner {
            out.push(ResetObject::Boats(boat::Manager { spawner, boats: Vec::new() }));
            continue;
        }
        let sphere = position_of(p).and_then(|at| super::entity_at(world, at)).map(|(e, ..)| e);
        if let Some(e) = sphere.filter(|&e| world.get::<crate::radiation_sphere::RadiationSphere>(e).is_some()) {
            out.push(ResetObject::Radiation(e));
        }
    }
    ResetObjects(out)
}

/// A tools/tap place's position: `/path@x,y,z` as float bits.
fn position_of(place: &str) -> Option<crate::math::Vec3> {
    let mut bits = place.rsplit_once('@')?.1.split(',').map(|h| u32::from_str_radix(h, 16).ok().map(f32::from_bits));
    Some(crate::math::Vec3::new(bits.next()??, bits.next()??, bits.next()??))
}

#[crate::probe::hit]
/// port: ElectricGenerator.ForcePuzzleReset → PuzzleReset.TryForceReset — players (sleepers
/// too) in range keep it: radiation spheres restart when its crate is touched; else
/// DoReset(skipAlerts) and ResetTimer.
pub fn force_reset(world: &mut World, entity: Entity) {
    let Some(PuzzleOf(sender)) = world.get::<PuzzleOf>(entity).copied() else { return };
    let Some(cfg) = world.get::<super::puzzle_tick::Timer>(sender).map(|t| t.cfg.clone()) else { return };
    if let Some(origin) = cfg.origin
        && super::puzzle_tick::any_players_within(world, origin, cfg.radius, cfg.min_height, cfg.ignore_above_ground, true)
    {
        if should_restart_radiation(world, entity) {
            let spheres: Vec<Entity> = world.get::<ResetObjects>(sender).map_or_else(Vec::new, |o| {
                o.0.iter().filter_map(|r| if let ResetObject::Radiation(e) = r { Some(*e) } else { None }).collect()
            });
            for e in spheres {
                crate::radiation_sphere::restart_radiation(world, e);
            }
        }
        return;
    }
    do_reset(world, sender, &cfg, true);
    reset_timer(world, sender);
}

/// port: ConVar.Debugging.puzzlereset — every reset (within `arg 0` m of the calling player) runs
/// `DoReset` then `ResetTimer`.
#[crate::probe::hit]
pub fn puzzlereset_command(world: &mut World, arg: &crate::console::Arg) -> String {
    let caller = match arg.source {
        crate::console::Source::Client(c) => world
            .query::<(&crate::entity::player::Player, &crate::entity::Transform)>()
            .iter(world)
            .find(|(p, _)| p.owner == Some(c))
            .map(|(_, t)| t.position),
        _ => None,
    };
    let within = caller.filter(|_| !arg.args.0.is_empty()).map(|at| (at, arg.args.int(0, i32::MAX) as f32));
    super::install_tickers(world);
    let resets: Vec<(Entity, super::puzzle_tick::Cfg)> =
        world.query::<(Entity, &super::puzzle_tick::Timer)>().iter(world).map(|(e, t)| (e, t.cfg.clone())).collect();
    tracing::debug!("debug.puzzlereset: caller {caller:?}, {} resets", resets.len());
    let mut reply = String::new();
    for (sender, cfg) in resets {
        let d = |a: crate::math::Vec3, b: crate::math::Vec3| crate::math::unity::distance_v(rsf_physics::v3(a.x, a.y, a.z), rsf_physics::v3(b.x, b.y, b.z));
        if within.is_some_and(|(at, r)| d(at, cfg.position) > r) {
            continue;
        }
        let p = cfg.position;
        reply.push_str(&format!("Resetting puzzle at: {}\n", rsf_vectors::cs_format::vector3([p.x, p.y, p.z])));
        do_reset(world, sender, &cfg, false);
        reset_timer(world, sender);
    }
    reply
}

/// port: PuzzleReset.ResetTimer
#[crate::probe::hit]
pub fn reset_timer(world: &mut World, sender: Entity) {
    let r = rand::range(world, "PuzzleReset.ResetTimer", 0.0, 1.0);
    if let Some(mut t) = world.get_mut::<super::puzzle_tick::Timer>(sender) {
        t.last_rad = 0.0;
        t.reset_counters();
    }
    let id = world.get::<TickId>(sender).map_or(0, |t| t.0);
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        // ResetTimer: CancelInvoke(ResetTick) + InvokeRandomized(ResetTick, r, resetTickTime, 0.5)
        h.queue_add(InvokeAction { id, ..action(sender, "PuzzleReset.ResetTick", r, 10.0, 0.5) });
    }
}

/// port: PuzzleReset.DoReset — TODO the reset toast (no active 26139947 reset broadcasts).
#[crate::probe::hit]
pub fn do_reset(world: &mut World, sender: Entity, cfg: &super::puzzle_tick::Cfg, skip_alerts: bool) {
    let objects = world.get::<ResetObjects>(sender).map_or(0, |o| o.0.len());
    tracing::debug!("puzzle reset at {:?} (skip alerts {skip_alerts}, {objects} reset objects)", cfg.position);
    let can_rad = super::puzzle_tick::can_use_radiation_reset(cfg, &world.get_resource::<super::puzzle_tick::Convars>().copied().unwrap_or_default());
    super::puzzle_rad::set_amount(world, sender, cfg, can_rad, 0.0);
    if let Some(mut t) = world.get_mut::<super::puzzle_tick::Timer>(sender) {
        t.last_rad = 0.0;
    }
    if let Some(origin) = cfg.origin {
        cleanup_sleepers(world, origin, cfg.radius, cfg.ignore_above_ground);
    }
    let carrier = world.query::<(Entity, &PuzzleOf)>().iter(world).find(|(_, p)| p.0 == sender).map(|(e, _)| e);
    super::puzzle_io::reset_io(world, carrier, &cfg.reset_world);
    if let Some(e) = carrier {
        kill_dangling(world, e, skip_alerts);
    }
    let groups = world.get::<Puzzle>(sender).map(|p| p.0.clone()).unwrap_or_default();
    for &g in &groups {
        clear(world, g);
    }
    match world.get_resource_mut::<InvokeHandler>() {
        Some(mut h) => h.queue_add(action(sender, "PuzzleReset.RespawnGroups", 1.0, -1.0, 0.0)),
        // ours' invokes run on networked entities: the carrier's
        None => {
            if let Some(e) = carrier {
                crate::entity::invoke::schedule(world, e, crate::entity::invoke::Invoke::Event(crate::events::Timer::PuzzleRespawn), 1.0);
            }
        }
    }
    on_puzzle_reset(world, sender, skip_alerts);
}

/// port: PuzzleReset.CleanupSleepers — sleepers within the radius (underground ones only with
/// `ignoreAboveGroundPlayers`) die (Hurt 1000, Suicide, no protection).
#[crate::probe::hit]
fn cleanup_sleepers(world: &mut World, origin: crate::math::Vec3, radius: f32, ignore_above_ground: bool) {
    use crate::entity::player::{Player, flags};
    let mut q = world.query::<(Entity, &Player, &crate::entity::Transform)>();
    let w = &*world;
    let under = |e| !ignore_above_ground || crate::entity::underground::is_underground(w, e, true);
    let sleepers: Vec<Entity> = q
        .iter(w)
        .filter(|(e, p, t)| p.flags & flags::SLEEPING != 0 && crate::events::heli::flight::distance(t.position.into(), origin.into()) <= radius && under(*e))
        .map(|(e, ..)| e)
        .collect();
    for e in sleepers.into_iter().rev() {
        crate::combat::hurt_call::hurt_amount(world, e, 1000.0, crate::combat::damage::SUICIDE, Some(e), false);
    }
}

/// The loaded `puzzleReset.danglingSpawnedInstances` of a generator, taken once.
#[derive(Component, Debug, Clone)]
pub struct Dangling(pub Vec<u64>);

/// The generator's `danglingSpawnedInstances`: `None` once freed (or never loaded).
fn dangling(world: &World, generator: Entity) -> Option<Vec<u64>> {
    match world.get::<Dangling>(generator) {
        Some(Dangling(ids)) if ids.is_empty() => None,
        Some(Dangling(ids)) => Some(ids.clone()),
        None => world.get::<crate::persist::disk::DiskOnly>(generator)?.0.puzzle_reset.as_ref().map(|p| p.dangling_spawned_instances.iter().map(|i| i.0).collect()),
    }
}

/// port: PuzzleReset.ShouldRestartRadiation — the first dangling hackable crate decides.
#[crate::probe::hit]
fn should_restart_radiation(world: &World, generator: Entity) -> bool {
    use crate::base::flags::{RESERVED1, RESERVED3, RESERVED4};
    let Some(ids) = dangling(world, generator) else { return true };
    for id in ids {
        let Some(e) = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied() else { continue };
        if crate::deployable::ctx::is(world, e, "HackableLockedCrate") {
            return [RESERVED1, RESERVED3, RESERVED4].iter().any(|&f| crate::deployable::ctx::has(world, e, f));
        }
    }
    true
}

#[crate::probe::hit]
/// port: PuzzleReset.DoReset's `danglingSpawnedInstances` — the save's spawn-group entities
/// (Load), each still valid killed, the list then freed.
fn kill_dangling(world: &mut World, generator: Entity, at_boot: bool) {
    // a window's live save: vanilla's boot reset ran long before; the list is the save's own,
    // its groups' instances, which a later ResetTick's Clear kills (ours' groups don't hold them)
    if at_boot && world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        return;
    }
    let ids = dangling(world, generator).unwrap_or_default();
    world.entity_mut(generator).insert(Dangling(Vec::new()));
    for id in ids {
        let e = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied();
        if let Some(e) = e.filter(|&e| world.get_entity(e).is_ok()) {
            crate::entity::kill::kill(world, e);
        }
    }
}

#[crate::probe::hit]
/// port: PuzzleReset.DoReset's `SendMessage("OnPuzzleReset")` to each reset object.
fn on_puzzle_reset(world: &mut World, sender: Entity, skip_alerts: bool) {
    let Some(mut objects) = world.entity_mut(sender).take::<ResetObjects>() else { return };
    for o in &mut objects.0 {
        match o {
            ResetObject::Boats(m) => boat::on_puzzle_reset(world, m),
            ResetObject::Radiation(e) => crate::radiation_sphere::on_puzzle_reset(world, *e),
            ResetObject::Notify(..) if skip_alerts => {}
            // port: OilRigResetNotification.Server_HandlePuzzleReset
            ResetObject::Notify(kind, at) => crate::events::schedule::send_world_notification(world, *kind, *at),
        }
    }
    world.entity_mut(sender).insert(objects);
}

/// [`respawn_groups`] of the reset `carrier` carries.
pub fn respawn_carried(world: &mut World, carrier: Entity) {
    if let Some(PuzzleOf(sender)) = world.get::<PuzzleOf>(carrier).copied() {
        respawn_groups(world, sender);
    }
}

#[crate::probe::hit]
/// port: PuzzleReset.RespawnGroups — `Spawn()` on each group, then the entity's `InvalidateNetworkCache`.
pub fn respawn_groups(world: &mut World, sender: Entity) {
    let groups = world.get::<Puzzle>(sender).map(|p| p.0.clone()).unwrap_or_default();
    for g in groups {
        spawn::spawn_tick(world, g);
    }
    if world.get::<crate::entity::Networkable>(sender).is_some() {
        crate::entity::net_cache::invalidate(world, sender);
    }
}
