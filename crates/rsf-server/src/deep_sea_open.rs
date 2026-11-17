//! `DeepSeaManager.OpenDeepSea` and `OpenDeepSeaAsync` up to its content (docs/server/EVENTS.md
//! § Deep sea): portal directions, the timers, then `GenerateContentAsync`'s floating cities,
//! islands, ghost ships and RHIB groups, one per `WaitEntitySpawnInterval` (mid-frame resumes).
//! Not ported yet: `TriggerSpawnGroups`, nav meshes, portals' activation, billboards, the crate
//! and the rad volumes; the manager stays Busy.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use crate::base::flags::{BUSY, OPEN, RESERVED2};
use crate::deep_sea_scatter::{CITY, GHOST_SHIP, ISLAND, Kind, RHIB, Run, Scatter};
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

/// Each stage's placement callback (census site).
const PLACED: [&str; 3] = ["DeepSeaManager.<GenerateContentAsync>b__113_0", "DeepSeaManager.<GenerateContentAsync>b__113_1", "DeepSeaManager.<GenerateContentAsync>b__113_2"];

/// truth deepsea.json: each stage's ref prefab ids, in array order.
#[derive(Resource, Debug, Default, Clone)]
pub struct DeepSeaData(pub [Vec<u32>; 3]);

/// The spawned content roots per stage, in `Server*` list order (the dump's).
#[derive(Resource, Debug, Default)]
pub struct Content(pub [Vec<Entity>; 3]);

/// `OpenDeepSeaAsync` in its content generation, on the manager.
#[derive(Component, Debug)]
pub struct Opening {
    scatter: Scatter,
    stage: usize,
    run: Option<Run>,
    queue: VecDeque<u32>,
    resume: f32,
    pub exit: i32,
}

fn data(world: &mut World) -> DeepSeaData {
    if let Some(d) = world.get_resource::<DeepSeaData>() {
        return d.clone();
    }
    let path = world.resource::<crate::config::ServerConfig>().truth.join("deepsea.json");
    load(world, &path)
}

/// `path`'s refs (truth deepsea.json) as the [`DeepSeaData`] resource.
pub fn load(world: &mut World, path: &std::path::Path) -> DeepSeaData {
    let json: serde_json::Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let ids = |f: &str| json.get(f).and_then(|a| a.as_array()).map_or_else(Vec::new, |a| a.iter().filter_map(|p| prefabs.id_of(p.as_str()?)).collect());
    let d = DeepSeaData(STAGES.map(|(_, f)| ids(f)));
    if d.0.iter().all(Vec::is_empty) {
        tracing::warn!("deep sea: no content refs in {}", path.display());
    }
    world.insert_resource(d.clone());
    d
}

#[crate::probe::hit]
/// port: CardinalDirectionEx.Opposite
fn opposite(d: i32) -> i32 {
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
/// `List.GetRandom`; returns the exit direction.
fn generate_portal_directions(world: &mut World, e: Entity) -> i32 {
    let current = crate::deep_sea::entrance_direction(world, e);
    let list: Vec<i32> = (1..=4).filter(|&d| d != current).collect();
    let pick = list[rand::range_int(world, "DeepSeaManager.GeneratePortalDirections", 0, list.len() as i32) as usize];
    crate::deep_sea::set_entrance_direction(world, e, pick);
    opposite(pick)
}

#[crate::probe::hit]
/// port: DeepSeaManager.OpenDeepSea — the coroutine runs to its first wait at once.
pub fn open(world: &mut World, e: Entity) {
    let exit = generate_portal_directions(world, e);
    // OpenDeepSeaAsync, up to GenerateContentAsync
    ctx::set_local(world, e, BUSY, true);
    crate::deep_sea::set_time_to_wipe(world, e, WIPE_DURATION);
    crate::deep_sea::set_time_to_next_opening(world, e, 0.0);
    world.init_resource::<Content>();
    let scatter = Scatter::new(&[CITY, ISLAND, GHOST_SHIP, RHIB]);
    resume(world, e, Opening { scatter, stage: 0, run: None, queue: VecDeque::new(), resume: 0.0, exit });
    ctx::set_local(world, e, RESERVED2, true);
}

/// Runs the coroutine to its next wait; past the content it waits forever (not ported further).
fn resume(world: &mut World, e: Entity, mut op: Opening) {
    if !step(world, &mut op) {
        op.resume = f32::INFINITY;
    }
    world.entity_mut(e).insert(op);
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
/// port: DeepSeaManager.GenerateContentAsync — runs until the next wait (`true`, `resume` set)
/// or past the ghost ships (`false`).
fn step(world: &mut World, op: &mut Opening) -> bool {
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
        op.resume = crate::determinism::start::time(world) + SPAWN_INTERVAL;
        return true;
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.GetNextPrefab, then the placement callback: a yaw draw and
/// `SpawnEntityAt` at sea level.
fn place(world: &mut World, stage: usize, p: (f32, f32), queue: &mut VecDeque<u32>, refs: &[u32]) {
    // the census keys both draws by the stage's callback (ArrayEx.GetRandom isn't patchable)
    let site = PLACED[stage];
    let prefab = match queue.pop_front() {
        Some(r) => r,
        None => refs[rand::range_int(world, site, 0, refs.len() as i32) as usize],
    };
    let yaw = rand::range(world, site, 0.0, 360.0);
    let rot = crate::math::unity::euler(rsf_physics::v3(0.0, yaw, 0.0));
    let Some(root) = crate::entity::spawn::create_entity_rotated(world, prefab, Vec3::new(p.0, 0.0, p.1), rot) else { return };
    world.resource_mut::<Content>().0[stage].push(root);
}

#[crate::probe::hit]
/// port: DeepSeaManager.GenerateContentAsync's RHIB callback — a group facing the deep sea's
/// center (`BoatAI.SpawnBoatGroup`, PT boat first); `RegisterRHIBs` not ported.
fn boat_group(world: &mut World, p: (f32, f32)) {
    let center = rsf_physics::v3(-5900.0, 0.0, 0.0);
    let dir = crate::math::unity::normalized_v(center - rsf_physics::v3(p.0, 0.0, p.1));
    let rot = crate::math::unity::look_rotation(dir, rsf_physics::v3(0.0, 1.0, 0.0));
    crate::spawn_group::boat::spawn_group_at(world, p, rot, true);
}

/// Mid-frame (`WaitForSeconds` resumes after Update): the opening's due resume.
pub fn mid_frame(world: &mut World) {
    let Some(e) = crate::deep_sea::instance(world) else { return };
    let now = crate::determinism::start::time(world);
    if world.get::<Opening>(e).is_none_or(|o| now < o.resume) {
        return;
    }
    if let Some(op) = world.entity_mut(e).take::<Opening>() {
        resume(world, e, op);
    }
}

fn bits(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

/// tools/tap ScenarioDeepSea's `rsf.dumpev` lines (after `[rsf-tap] ev `), while open or busy.
pub fn dump_lines(world: &mut World) -> Vec<String> {
    let Some(e) = crate::deep_sea::instance(world).filter(|&e| ctx::has(world, e, OPEN) || ctx::has(world, e, BUSY)) else { return Vec::new() };
    let f = |id| crate::deep_sea::var(world, e, id).map_or(0.0, f32::from_le_bytes);
    let (wipe, next) = (f(0), f(1));
    let (exit, placed) = world.get::<Opening>(e).map_or((0, 0), |o| (o.exit, o.scatter.placed.len()));
    let flags = ctx::flags(world, e);
    let mut out = vec![format!("{} DeepSeaManager {flags} {} {} {} {exit} {placed}", ctx::net_id(world, e), bits(wipe), bits(next), crate::deep_sea::entrance_direction(world, e))];
    let roots: Vec<Entity> = world.get_resource::<Content>().map_or_else(Vec::new, |c| c.0.concat());
    for r in roots {
        let Some(n) = world.get::<crate::entity::Networkable>(r) else { continue };
        let ty = world.resource::<crate::truth::Prefabs>().get(n.prefab_id).map_or("?", |i| i.type_name.as_str());
        let (p, q) = (crate::entity::bounds::position(world, r).unwrap_or_default(), crate::entity::bounds::rotation_of(world, r));
        let pose = [p.x, p.y, p.z, q.x, q.y, q.z, q.w].map(bits).join(" ");
        out.push(format!("{} {ty} {} {pose}", n.id.0, n.prefab_id));
    }
    out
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
