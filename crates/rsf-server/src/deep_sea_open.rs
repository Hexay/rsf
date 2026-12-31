//! `DeepSeaManager.OpenDeepSea` and `OpenDeepSeaAsync` (docs/server/EVENTS.md § Deep sea): portal
//! directions, the timers, `GenerateContentAsync`'s floating cities, islands, ghost ships and
//! RHIB groups (one per `WaitEntitySpawnInterval`), `TriggerSpawnGroups`
//! ([`crate::deep_sea_spawners`]), the islands' nav meshes, then the opening's end
//! ([`crate::deep_sea_life::finish_open`]). Waits resume mid-frame.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use crate::base::flags::{BUSY, OPEN, RESERVED2};
use crate::deep_sea_scatter::{CITY, GHOST_SHIP, ISLAND, Kind, RHIB, Run, Scatter};
use crate::deep_sea_spawners::{Trigger, Wait};
use crate::deployable::ctx;
use crate::math::Vec3;
use crate::rand;

/// `DeepSea.wipeDuration` (server var, default).
const WIPE_DURATION: f32 = 10800.0;
/// `DeepSea.entities_spawninterval` (server var, default).
const SPAWN_INTERVAL: f32 = 5.0;
/// Content kinds in generation order, with their deepsea.json ref arrays; a kind without refs is
/// skipped (islands are not: theirs is unconditional).
const STAGES: [(Kind, &str); 3] = [(CITY, "floatingCityRefs"), (ISLAND, "islandRefs"), (GHOST_SHIP, "ghostShipRefs")];
/// `Content` slots: `ServerFloatingCities`, `ServerIslands`, `ServerGhostShips`.
pub const ISLANDS: usize = 1;
pub const GHOST_SHIPS: usize = 2;

/// Each stage's placement callback (census site).
const PLACED: [&str; 3] = ["DeepSeaManager.<GenerateContentAsync>b__113_0", "DeepSeaManager.<GenerateContentAsync>b__113_1", "DeepSeaManager.<GenerateContentAsync>b__113_2"];

/// truth deepsea.json: each stage's ref prefab ids, in array order.
#[derive(Resource, Debug, Default, Clone)]
pub struct DeepSeaData(pub [Vec<u32>; 3]);

/// The spawned content roots per stage, in `Server*` list order (the dump's).
#[derive(Resource, Debug, Default)]
pub struct Content(pub [Vec<Entity>; 3]);

/// `ServerRHIBS`: the boat groups' boats, in spawn order; only `KillAllEntitiesAsync` clears it.
#[derive(Resource, Debug, Default)]
pub struct ServerRhibs(pub Vec<Entity>);

/// `ExitPortalDirection` and `placedPoints.Count`, as the manager last set them.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct OpenInfo {
    pub exit: i32,
    pub placed: usize,
}

/// A coroutine wait: until a time, or the frame after one.
#[derive(Debug, Clone, Copy)]
enum Resume {
    At(f32),
    After(u64),
}

/// `OpenDeepSeaAsync` in progress, on the manager.
#[derive(Component, Debug)]
pub struct Opening {
    scatter: Scatter,
    stage: usize,
    run: Option<Run>,
    queue: VecDeque<u32>,
    trigger: Option<Trigger>,
    /// Islands whose nav mesh is done (`GenerateIslandNavMeshes`).
    nav: Option<usize>,
    resume: Resume,
}

pub(crate) fn data(world: &mut World) -> DeepSeaData {
    if let Some(d) = world.get_resource::<DeepSeaData>() {
        return d.clone();
    }
    let path = world.resource::<crate::config::ServerConfig>().truth.join("deepsea.json");
    load(world, &path)
}

/// `path`'s refs and spawners (truth deepsea.json) as [`DeepSeaData`] and
/// [`crate::deep_sea_spawners::SpawnerDefs`]; the manager's fields as [`crate::deep_sea_life`]'s.
pub fn load(world: &mut World, path: &std::path::Path) -> DeepSeaData {
    let json: serde_json::Value = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let ids = |f: &str| json.get(f).and_then(|a| a.as_array()).map_or_else(Vec::new, |a| a.iter().filter_map(|p| prefabs.id_of(p.as_str()?)).collect());
    let d = DeepSeaData(STAGES.map(|(_, f)| ids(f)));
    if d.0.iter().all(Vec::is_empty) {
        tracing::warn!("deep sea: no content refs in {}", path.display());
    }
    world.insert_resource(d.clone());
    crate::deep_sea_spawners::load(world, &json);
    crate::deep_sea_life::load(world, &json);
    crate::deep_sea_nav::load(world, &json);
    crate::events::excavator_signal::load(world, &json);
    if let Some(dir) = path.parent() {
        crate::deep_sea_terrain::load(world, dir);
    }
    d
}

#[crate::probe::hit]
/// port: CardinalDirectionEx.Opposite
pub fn opposite(d: i32) -> i32 {
    match d {
        1 => 3,
        2 => 4,
        3 => 1,
        4 => 2,
        _ => 0,
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.GeneratePortalDirections — North..West less the current entrance,
/// `List.GetRandom`; the exit faces the other way.
fn generate_portal_directions(world: &mut World, e: Entity) {
    let current = crate::deep_sea::entrance_direction(world, e);
    let list: Vec<i32> = (1..=4).filter(|&d| d != current).collect();
    let pick = list[rand::range_int(world, "DeepSeaManager.GeneratePortalDirections", 0, list.len() as i32) as usize];
    world.entity_mut(e).insert(OpenInfo { exit: opposite(pick), placed: 0 });
    crate::deep_sea::set_entrance_direction(world, e, pick);
}

#[crate::probe::hit]
/// port: DeepSeaManager.OpenDeepSea — the coroutine runs to its first wait at once.
pub fn open(world: &mut World, e: Entity) {
    generate_portal_directions(world, e);
    // OpenDeepSeaAsync, up to GenerateContentAsync
    ctx::set_local(world, e, BUSY, true);
    crate::deep_sea::set_time_to_wipe(world, e, WIPE_DURATION);
    crate::deep_sea::set_next_opening(world, e, 0.0);
    world.insert_resource(Content::default());
    let scatter = Scatter::new(&[CITY, ISLAND, GHOST_SHIP, RHIB]);
    resume(world, e, Opening { scatter, stage: 0, run: None, queue: VecDeque::new(), trigger: None, nav: None, resume: Resume::At(0.0) });
    ctx::set_local(world, e, RESERVED2, true);
}

/// Runs the coroutine to its next wait, or to its end.
fn resume(world: &mut World, e: Entity, mut op: Opening) {
    match advance(world, &mut op) {
        Some(r) => {
            op.resume = r;
            world.entity_mut(e).insert(op);
        }
        None => crate::deep_sea_life::finish_open(world, e),
    }
}

fn advance(world: &mut World, op: &mut Opening) -> Option<Resume> {
    let now = crate::determinism::start::time(world);
    let frame = world.resource::<crate::sim::SimTime>().frame;
    if op.trigger.is_none() {
        if content_step(world, op) {
            return Some(Resume::At(now + SPAWN_INTERVAL));
        }
        let c = world.resource::<Content>();
        op.trigger = Some(Trigger::new(&c.0[ISLANDS], &c.0[GHOST_SHIPS]));
    }
    if op.nav.is_none() {
        match crate::deep_sea_spawners::step(world, op.trigger.as_mut()?) {
            Wait::Seconds(s) => return Some(Resume::At(now + s)),
            Wait::Frame => return Some(Resume::After(frame)),
            Wait::Done => op.nav = Some(0),
        }
    }
    generate_island_nav_meshes(world, op.nav.as_mut()?).then_some(Resume::After(frame))
}

#[crate::probe::hit]
/// port: DeepSeaManager.GenerateIslandNavMeshes — `AI.move`, RustNav (not `useUnityNavmesh`):
/// each island's `UpdateNavMeshAndWait` registers its IndependantNavmesh at once and the yielded
/// finished coroutine resumes a frame later; `true` while one is left.
pub(crate) fn generate_island_nav_meshes(world: &mut World, done: &mut usize) -> bool {
    let islands = world.resource::<Content>().0[ISLANDS].clone();
    // `AI.move` off: each island's GenerateNavMesh (its 5 s re-ask) with no yield between them
    if !crate::npc::ai_move(world) {
        for &island in islands.iter().skip(*done) {
            if world.get_entity(island).is_ok() {
                crate::deep_sea_nav::generate_nav_mesh(world, island);
            }
        }
        *done = islands.len();
        return false;
    }
    if let Some(&island) = islands.get(*done) {
        if world.get_entity(island).is_ok() {
            crate::deep_sea_nav::update_nav_mesh(world, island);
        }
        *done += 1;
        return true;
    }
    false
}

#[crate::probe::hit]
/// port: DeepSeaManager.GetShuffledPrefabQueue — `OrderBy(_ => Random.value)`: every key drawn
/// in array order, then a stable sort.
fn shuffled(world: &mut World, refs: &[u32]) -> VecDeque<u32> {
    let mut keyed: Vec<(f32, u32)> = refs.iter().map(|&r| (rand::value(world, "<>c.<GetShuffledPrefabQueue>b__120_0"), r)).collect();
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
    keyed.into_iter().map(|k| k.1).collect()
}

#[crate::probe::hit]
/// port: DeepSeaManager.GenerateContentAsync — runs until the next wait (`true`) or past the RHIB
/// groups (`false`).
fn content_step(world: &mut World, op: &mut Opening) -> bool {
    let data = data(world);
    loop {
        // the RHIB groups follow the content kinds (`AI.scientist_spawners_enabled`, default on)
        let Some(kind) = STAGES.get(op.stage).map(|s| s.0).or((op.stage == STAGES.len()).then_some(RHIB)) else { return false };
        let refs = data.0.get(op.stage).map_or(&[][..], Vec::as_slice);
        let run = match op.run.as_mut() {
            Some(r) => r,
            None if refs.is_empty() && op.stage != 1 && kind != RHIB => {
                op.stage += 1;
                continue;
            }
            None => {
                op.queue = shuffled(world, refs);
                op.run.insert(op.scatter.start(kind))
            }
        };
        let site = "DeepSeaManager.GetRandomPosInBounds";
        let placed = op.scatter.next(run, |x, z| (rand::range(world, site, x.0, x.1), rand::range(world, site, z.0, z.1)));
        let Some(p) = placed else {
            op.run = None;
            op.stage += 1;
            continue;
        };
        if kind == RHIB {
            boat_group(world, p);
        } else {
            place(world, op.stage, p, &mut op.queue, refs);
        }
        let n = op.scatter.placed.len();
        for mut info in world.query::<&mut OpenInfo>().iter_mut(world) {
            info.placed = n;
        }
        return true;
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.GetNextPrefab, then the placement callback: a yaw draw and
/// `SpawnEntityAt` at sea level; an island's or ghost ship's ServerInit takes its groups.
fn place(world: &mut World, stage: usize, p: (f32, f32), queue: &mut VecDeque<u32>, refs: &[u32]) {
    // the census keys both draws by the stage's callback (ArrayEx.GetRandom isn't patchable)
    let site = PLACED[stage];
    let prefab = match queue.pop_front() {
        Some(r) => r,
        None => refs[rand::range_int(world, site, 0, refs.len() as i32) as usize],
    };
    let yaw = rand::range(world, site, 0.0, 360.0);
    let pin = world.get_resource_mut::<crate::gather::pins::SpawnPins>().and_then(|mut s| s.stream.take_content(refs));
    if let Some(pin) = &pin {
        world.resource_mut::<crate::entity::NetIds>().take_next_as(pin.uid);
    }
    let (prefab, p, yaw) = pin.map_or((prefab, p, yaw), |c| (c.prefab, (c.pos[0], c.pos[2]), c.yaw));
    let rot = crate::math::unity::euler(rsf_physics::v3(0.0, yaw, 0.0));
    let Some(root) = crate::entity::spawn::create_entity_rotated(world, prefab, Vec3::new(p.0, 0.0, p.1), rot) else { return };
    if stage == ISLANDS || stage == GHOST_SHIPS {
        crate::deep_sea_spawners::server_init(world, root);
    }
    match stage {
        ISLANDS => crate::deep_sea_terrain::queue_apply(world, root, 0.0),
        GHOST_SHIPS => {}
        _ => crate::deep_sea_terrain::queue_apply(world, root, 1.0),
    }
    crate::deep_sea_load::try_add(world, stage, root);
}

#[crate::probe::hit]
/// port: DeepSeaManager.GenerateContentAsync's RHIB callback — a group facing the deep sea's
/// center (`BoatAI.SpawnBoatGroup`, PT boat first), then `RegisterRHIBs`.
fn boat_group(world: &mut World, p: (f32, f32)) {
    let center = rsf_physics::v3(-5900.0, 0.0, 0.0);
    let dir = crate::math::unity::normalized_v(center - rsf_physics::v3(p.0, 0.0, p.1));
    let rot = crate::math::unity::look_rotation(dir, rsf_physics::v3(0.0, 1.0, 0.0));
    let boats = crate::spawn_group::boat::spawn_group_at(world, p, rot, true);
    world.get_resource_or_insert_with(ServerRhibs::default).0.extend(boats);
}

/// Mid-frame (`WaitForSeconds` and `yield null` resume after Update): the opening's due resume.
pub fn mid_frame(world: &mut World) {
    let Some(e) = crate::deep_sea::instance(world) else { return };
    let (now, frame) = (crate::determinism::start::time(world), world.resource::<crate::sim::SimTime>().frame);
    let due = world.get::<Opening>(e).is_some_and(|o| match o.resume {
        Resume::At(t) => now >= t,
        Resume::After(f) => frame > f,
    });
    if due && let Some(op) = world.entity_mut(e).take::<Opening>() {
        resume(world, e, op);
    }
    crate::deep_sea_life::mid_frame(world, e);
}

/// `deepsea.open`
pub fn open_command(world: &mut World, _arg: &crate::console::Arg) -> String {
    let Some(e) = crate::deep_sea::instance(world) else { return "Deep sea not active, run deepsea.createdeepsea first".into() };
    if ctx::has(world, e, BUSY) {
        return "Deep sea is busy (opening or closing)".into();
    }
    if ctx::has(world, e, OPEN) {
        return "Deep sea already opened".into();
    }
    open(world, e);
    "Opening deep sea...".into()
}
