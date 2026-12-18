//! An oil rig's `ScientistBoatOilrigManager` (a puzzle reset object): each reset spawns three
//! RHIBs around the rig (`BoatGroupSpawner` → `BoatAI.SpawnBoatGroup`), each boat's `BoatAI`
//! sets up 1 s later and fills the boat with scientists 1 s after that (`SpawnAllScientists`).
//! The AI driver is [`super::boat_ai`] (its sync vars and LoadMode: `boat_ai::load`). TODO:
//! DeepSeaManager.RegisterRHIBs, the end-of-frame brain disable.

use bevy_ecs::prelude::*;
use rsf_physics::v3;
use serde_json::Value;

use super::data::{f, vec};
use super::{SpawnGroups, action, boat_ai, create};
use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, invoke_randomized};
use crate::math::{Vec3, unity};
use crate::rand;
use crate::spawn::quat::Quat;
use crate::truth::Prefabs;

const RHIB: &str = "assets/content/vehicles/boats/rhib/rhib.deepsea.prefab";
const PT_BOAT: &str = "assets/content/vehicles/boats/ptboat/ptboat.deepsea.prefab";
/// FindBoatSpawnPositionInRadius's CheckSphere layers.
const SPAWN_MASK: i32 = 1_218_652_417;
/// The census key of SpawnAllScientists' own draws.
const SPAWN_ALL: &str = "<SpawnAllScientists>d__77.MoveNext";

/// A `BoatGroupSpawner` (spawngroups.json `boats`).
#[derive(Debug, Clone)]
pub struct Spawner {
    pub place: String,
    pub position: Vec3,
    pub radius: f32,
    pub protection: f32,
}

impl Spawner {
    pub fn parse(v: &Value) -> Self {
        let place = v.get("$place").and_then(Value::as_str).unwrap_or_default().to_owned();
        Self { place, position: vec(v, "$position"), radius: f(v, "radius"), protection: f(v, "protectionAreaRadius") }
    }
}

/// A puzzle's `ScientistBoatOilrigManager`: its spawner (`SpawnGroups::boats`) and `_spawnedBoats`.
#[derive(Debug, Clone)]
pub struct Manager {
    pub spawner: usize,
    pub boats: Vec<Entity>,
}

/// On a boat's `BoatAI` child: the boat and the scientist prefab it fills it with.
#[derive(Component, Debug, Clone, Copy)]
pub struct BoatAi {
    pub boat: Entity,
    pub scientist: Option<u32>,
}

/// SpawnAllScientists coroutines in their `WaitForSeconds(1)`: (resume time, BoatAI).
#[derive(Resource, Debug, Default)]
pub struct Waiting(Vec<(f32, Entity)>);

/// Boats whose SpawnAllScientists waits on `WaitForEndOfFrame` (then CacheImportantScientists).
#[derive(Resource, Debug, Default)]
pub struct EndOfFrame(Vec<Entity>);

#[crate::probe::hit]
/// port: ScientistBoatOilrigManager.OnPuzzleReset — the last reset's boats killed
/// (AdminKillNoLoot), then BoatGroupSpawner.SpawnBoatGroup's.
pub fn on_puzzle_reset(world: &mut World, m: &mut Manager) {
    for b in m.boats.drain(..) {
        if world.get_entity(b).is_ok() {
            crate::vehicle::loot::admin_kill_no_loot(world, b, true);
        }
    }
    m.boats = spawn_boat_group(world, m.spawner);
}

#[crate::probe::hit]
/// port: BoatGroupSpawner.SpawnBoatGroup(HashSet<RHIB>,BoatAI.AILoadMode,bool,ScientistBoatOilrigManager) — `forward` is a Vector2 widened to (x, y, 0) with y
/// then zeroed, so the group faces ±X. Each boat's AI then heads for the spawner (`MoveTo`,
/// stop radius 80) and guards it (`SetProtectionArea`).
fn spawn_boat_group(world: &mut World, i: usize) -> Vec<Entity> {
    let s = world.resource::<SpawnGroups>().boats[i].clone();
    let centre = (s.position.x, s.position.z);
    let Some(at) = find_spawn_position(world, centre, s.radius) else { return Vec::new() };
    let (dx, dy) = (centre.0 - at.0, centre.1 - at.1);
    let mag = (f64::from(dx * dx + dy * dy)).sqrt() as f32;
    let nx = if mag > 1e-5 { dx / mag } else { 0.0 };
    let rot = unity::look_rotation(v3(nx, 0.0, 0.0), v3(0.0, 1.0, 0.0));
    let boats = spawn_group_at(world, at, rot, false);
    let home = v3(s.position.x, s.position.y, s.position.z);
    for &b in &boats {
        boat_ai::with_brain(world, b, |w, br| {
            boat_ai::target::set_move_command(w, b, br, boat_ai::target::Target::Point { pos: home, radius: 80.0 });
            br.protection = (home, s.protection);
        });
        // ScientistBoatOilrigManager's `loadMode`
        if let Some(ai) = world.get::<boat_ai::Brain>(b).map(|br| br.ai) {
            boat_ai::load::set_load_mode(world, ai, boat_ai::load::LoadMode::KillBoat);
        }
    }
    boats
}

#[crate::probe::hit]
/// port: BoatAI.FindBoatSpawnPositionInRadius — its draws are BoatAI's isolated stream.
fn find_spawn_position(world: &mut World, centre: (f32, f32), radius: f32) -> Option<(f32, f32)> {
    let draw = |world: &mut World| rand::shared::isolated_range(world, "BoatAI", "BoatAI.FindBoatSpawnPositionInRadius", 0.0, std::f32::consts::TAU);
    let mut a = draw(world);
    for _ in 0..10 {
        let (c, s) = ((f64::from(a)).cos() as f32, (f64::from(a)).sin() as f32);
        let p = (centre.0 + c * radius, centre.1 + s * radius);
        if !world.resource::<crate::physics::Physics>().game().check_sphere(v3(p.0, 0.0, p.1), 4.0, SPAWN_MASK) {
            return Some(p);
        }
        a = draw(world);
    }
    None
}

#[crate::probe::hit]
/// port: BoatAI.SpawnBoatGroup — three RHIBs in a wedge (with `spawns_pt` the first a PT boat):
/// 10 m ahead, and 5 m back 7.5 m to either side; each spawns (SpawnEntityAt) with its children,
/// whose `BoatAI` ServerInit runs `SetupAI` (`_autoInit`), then its `LootFill.FillLoot`.
pub(crate) fn spawn_group_at(world: &mut World, at: (f32, f32), rot: rsf_physics::Quat, spawns_pt: bool) -> Vec<Entity> {
    let ids = |p: &str| world.resource::<Prefabs>().id_of(p);
    let (Some(rhib), Some(pt)) = (ids(RHIB), ids(PT_BOAT)) else { return Vec::new() };
    let fwd = unity::rotate(rot, v3(0.0, 0.0, 1.0));
    let right = unity::rotate(rot, v3(1.0, 0.0, 0.0));
    let (back, side) = (-fwd * 5.0, right * 7.5);
    let offsets = [fwd * 10.0, back - side, back + side];
    let q = Quat { x: rot.x, y: rot.y, z: rot.z, w: rot.w };
    let group = boat_ai::coordination::next_group(world);
    let mut out = Vec::new();
    for (i, o) in offsets.into_iter().enumerate() {
        let p = Vec3::new(at.0 + o.x, o.y, at.1 + o.z);
        let prefab = if spawns_pt && i == 0 { pt } else { rhib };
        let Some(e) = create::create(world, prefab, p, q, false) else { continue };
        boat_ai::with_brain(world, e, |w, b| boat_ai::coordination::add_to_group(w, e, b, group));
        crate::loot::fill::fill_loot_later(world, e);
        out.push(e);
    }
    out
}

/// The boat's `BoatAI` child.
fn ai_of(world: &mut World, boat: Entity) -> Option<Entity> {
    let kids = crate::children::children_of(world, boat);
    kids.into_iter().find(|&c| world.get::<crate::entity::Networkable>(c).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("BoatAI")))
}

#[crate::probe::hit]
/// port: BoatAI.ServerInit — `_autoInit` (true on every BoatAI prefab): `SetupAI(_boat)`, `_boat`
/// the root boat. A fresh child's, so before its first update (`children::spawn`).
pub(crate) fn server_init(world: &mut World, ai: Entity, boat: Entity) {
    if !crate::deployable::ctx::is(world, ai, "BoatAI") || !crate::deployable::ctx::is(world, boat, "BaseBoat") {
        return;
    }
    boat_ai::load::reset(world, ai);
    setup_ai_on(world, boat, ai);
}

/// [`setup_ai_on`] with the boat's `BoatAI` child (BoatAI.PostServerLoad's `LoadAi`).
pub(crate) fn setup_ai(world: &mut World, boat: Entity) {
    if let Some(ai) = ai_of(world, boat) {
        setup_ai_on(world, boat, ai);
    }
}

#[crate::probe::hit]
/// port: BoatAI.SetupAI — `Invoke(SetupInternal, 1)`.
fn setup_ai_on(world: &mut World, boat: Entity, ai: Entity) {
    let info = world.get::<crate::entity::Networkable>(ai).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id));
    let Some((scientist, fields)) = info.and_then(|i| Some((i.fields.npc.boat_scientist.clone(), i.fields.npc.boat_ai?))) else { return };
    // SpawnScientist's `_scientistPrefab.GetEntity().Is<HumanNPC>()` gate, settled once: the ref is fixed.
    let prefabs = world.resource::<Prefabs>();
    let scientist = scientist.filter(|p| prefabs.get_entity(p).is_some_and(|e| e.is("HumanNPC"))).and_then(|p| prefabs.id_of(&p));
    world.entity_mut(ai).insert(BoatAi { boat, scientist });
    world.entity_mut(boat).insert(boat_ai::Brain::new(ai, fields));
    let id = world.get::<crate::entity::Networkable>(ai).map_or(0, |n| n.id.0);
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.queue_add(InvokeAction { id, ..action(ai, "BoatAI.SetupInternal", 1.0, -1.0, 0.0) });
    }
}

#[crate::probe::hit]
/// port: BoatAI.SetupInternal — AddAIDriver (the AI tick; OnAttached starts SpawnAllScientists),
/// the night and target checks, then SwitchState(idle): IdleState.Enter's StartEngine
/// (EngineToggle's forced HasFuel: the tank is empty, the engine stays off) and WanderState.Enter.
/// RefreshSleeping draws nothing (`allow_sleeping` is off). `NightCheck` is not ported.
pub fn setup_internal(world: &mut World, ai: Entity) {
    let Some(BoatAi { boat, .. }) = world.get::<BoatAi>(ai).copied() else { return };
    if world.get_entity(boat).is_err() || world.get::<boat_ai::Brain>(boat).is_none() {
        return;
    }
    let now = crate::determinism::start::time(world);
    let pos = boat_ai::pose(world, boat).0;
    boat_ai::coordination::register(world, boat);
    boat_ai::with_brain(world, boat, |_, b| {
        (b.setup, b.last_pos, b.spawned) = (true, pos, now);
        // `_timeSinceSleepy = seconds_until_sleep`
        b.sleepy = now - 30.0;
    });
    invoke_randomized(world, boat, "BaseVehicle.AIDriverUpdateLoop", 0.0, 0.0, 0.05);
    let resume = now + 1.0;
    world.get_resource_or_insert_with(Waiting::default).0.push((resume, ai));
    boat_ai::load::set_boat(world, ai, boat);
    invoke_randomized(world, ai, "BoatAI.NightCheck", 0.0, 30.0, 0.05);
    invoke_randomized(world, ai, "BoatAI.TargetCheck", 0.0, 5.0, 0.1);
    boat_ai::with_brain(world, boat, |w, b| boat_ai::states::switch(w, boat, b, boat_ai::states::State::Idle));
}

/// port: ScientistBoatOilrigManager.AIDestroyed — the manager forgets the boat.
#[crate::probe::hit]
pub fn ai_destroyed(world: &mut World, boat: Entity) {
    crate::entity::net_cached::with_query::<&mut super::puzzle::ResetObjects, (), _>(world, |q, w| {
        for mut objects in q.iter_mut(w) {
            for o in &mut objects.0 {
                if let super::puzzle::ResetObject::Boats(m) = o {
                    m.boats.retain(|&b| b != boat);
                }
            }
        }
    });
}

/// Mid-frame (WaitForSeconds resumes after Update): the SpawnAllScientists coroutines due.
pub fn mid_frame(world: &mut World) {
    let now = crate::determinism::start::time(world);
    let Some(mut w) = world.get_resource_mut::<Waiting>() else { return };
    let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut w.0).into_iter().partition(|&(t, _)| now >= t);
    w.0 = rest;
    for (_, ai) in due {
        spawn_all_scientists(world, ai);
    }
}

#[crate::probe::hit]
/// port: BoatAI.SpawnAllScientists (after its WaitForSeconds) — a scientist on the driver's and
/// any mounted weapon's seat and on the first other seat, on each further one at
/// `Random.value <= 0.5`.
fn spawn_all_scientists(world: &mut World, ai: Entity) {
    let Some(BoatAi { boat, scientist: Some(prefab) }) = world.get::<BoatAi>(ai).copied() else { return };
    if world.get_entity(boat).is_err() {
        return;
    }
    let mut num = 0;
    for seat in crate::vehicle::seats_of(world, boat) {
        if is_crew_seat(world, seat) {
            spawn_scientist(world, boat, seat, prefab);
            continue;
        }
        if num <= 0 || rand::value(world, SPAWN_ALL) <= 0.5 {
            spawn_scientist(world, boat, seat, prefab);
        }
        num += 1;
    }
    world.get_resource_or_insert_with(EndOfFrame::default).0.push(boat);
}

fn is_crew_seat(world: &World, seat: Entity) -> bool {
    is_seat(world, seat, "RHIBDriver") || is_seat(world, seat, "MountedWeaponSeat")
}

fn is_seat(world: &World, seat: Entity, ty: &str) -> bool {
    let info = world.get::<crate::entity::Networkable>(seat).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id));
    info.is_some_and(|i| i.is(ty))
}

/// End of frame: each waiting boat's CacheImportantScientists.
pub fn end_of_frame(world: &mut World) {
    let Some(boats) = world.get_resource_mut::<EndOfFrame>().map(|mut b| std::mem::take(&mut b.0)) else { return };
    for boat in boats {
        if world.get_entity(boat).is_ok() {
            cache_important_scientists(world, boat);
        }
    }
}

#[crate::probe::hit]
/// port: BoatAI.CacheImportantScientists — the driver's and gunners' belt and main cleared
/// (`ItemContainer.Clear`: each item removed), then `_hasSpawnedScientists`. TODO: `_turretNpcs`.
fn cache_important_scientists(world: &mut World, boat: Entity) {
    use crate::item::moves::{BELT, MAIN};
    let mut driver = None;
    for seat in crate::vehicle::seats_of(world, boat) {
        let Some(npc) = crate::vehicle::mount::mounted_on(world, seat).filter(|_| is_crew_seat(world, seat)) else { continue };
        if is_seat(world, seat, "RHIBDriver") {
            driver = Some(npc);
        }
        let Some(mut inv) = world.get_mut::<crate::entity::inventory::PlayerInventory>(npc) else { continue };
        let mut gone = std::mem::take(&mut inv.containers.0[MAIN].items);
        gone.append(&mut inv.containers.0[BELT].items);
        inv.containers.0[MAIN].dirty = true;
        inv.containers.0[BELT].dirty = true;
        for item in &gone {
            crate::building::pay::remove_item(world, item);
            crate::entity::holster::on_added_removed_before_watch(world, npc, item.itemid);
        }
    }
    boat_ai::with_brain(world, boat, |_, b| (b.driver, b.spawned_scientists) = (driver, true));
}

#[crate::probe::hit]
/// port: BoatAI.SpawnScientist — at the boat's mount anchor, then mounted without checks.
fn spawn_scientist(world: &mut World, boat: Entity, seat: Entity, prefab: u32) {
    let at = crate::vehicle::npc_mount::mount_anchor(world, boat);
    if let Some(npc) = create::create(world, prefab, at, Quat::IDENTITY, false) {
        crate::vehicle::npc_mount::attempt_mount_unchecked(world, npc, seat);
    }
}
