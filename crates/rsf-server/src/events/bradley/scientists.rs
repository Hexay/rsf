//! The Bradley's scientists: `TrySpawnScientists` on a player's hit (spawn groups by health,
//! remounted prefabs), `CanDeployScientists`, the deployed/mounting checks of `FixedUpdate`, the
//! recall, `OnScientistMounted`, `KillSpawnedScientists`. The coroutines are in `deploy`; data =
//! truth bradley.json `scientists`; the AIRoot zone: `zone`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};
use serde_json::Value;

use super::data::BradleyData;
use super::{Bradley, time};
use crate::events::heli::data::{bits, vec};

// BradleyAPC's static tunables (no convars in this build)
const DEPLOY_ATTACK_DISTANCE_MAX: f32 = 50.0;
const DEPLOY_ON_DAMAGE_CHECK_INTERVAL: f32 = 1.0;
const MOUNT_AFTER_NOT_ATTACKED: f32 = 180.0;
const MOUNT_AFTER_NO_TARGETS: f32 = 60.0;
const MOUNT_AFTER_NOT_FIRED: f32 = 60.0;
pub(super) const USE_SMOKE_GRENADES: bool = true;
/// `CanDeployScientists`' ground ray: Terrain | World.
const GROUND_MASK: i32 = 8_454_144;

/// bradley.json `scientists`: spawn groups (health fraction at or under which they deploy,
/// prefabs) and the spawn points local to the hull.
#[derive(Debug, Clone, Default)]
pub struct CrewData {
    pub groups: Vec<(f32, Vec<String>)>,
    pub spawn_points: Vec<PVec3>,
    pub zone: std::sync::Arc<crate::npc::brain::data::Zone>,
}

impl CrewData {
    pub fn parse(v: &Value) -> Self {
        let s = v.get("scientists");
        let list = |k: &str| s.and_then(|s| s.get(k)).and_then(Value::as_array).cloned().unwrap_or_default();
        let prefabs = |g: &Value| g.get("prefabs").and_then(Value::as_array).into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
        Self {
            groups: list("spawns").iter().filter_map(|g| Some((bits(g.get("bradleyHealth")?)?, prefabs(g)))).collect(),
            spawn_points: list("spawnPoints").iter().filter_map(|p| vec(p.get("position")?)).collect(),
            zone: super::zone::parse(s.and_then(|s| s.get("zone"))),
        }
    }
}

/// The Bradley's scientist state (vanilla names in `dump`). `TimeSince`s are kept as their start.
#[derive(Component, Debug, Clone)]
pub struct Crew {
    pub active: Vec<Entity>,
    pub mounted: Vec<String>,
    pub spawned: Vec<bool>,
    pub deploy_since: f32,
    pub check_since: f32,
    pub attacked_target_since: f32,
    pub valid_target_since: f32,
    pub mounting: bool,
    pub deployed: bool,
    pub deploying: bool,
}

impl Crew {
    /// `BradleyAPC.ServerInit`'s scientist half.
    pub fn new(world: &World) -> Self {
        let d = world.resource::<BradleyData>();
        Self {
            active: Vec::new(),
            mounted: Vec::new(),
            spawned: vec![false; d.crew.groups.len()],
            deploy_since: f32::NEG_INFINITY,
            check_since: f32::NEG_INFINITY,
            attacked_target_since: time(world),
            valid_target_since: time(world),
            mounting: false,
            deployed: false,
            deploying: false,
        }
    }
}

pub(super) fn with_crew<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut World, &mut Crew) -> R) -> Option<R> {
    let mut c = world.get::<Crew>(e)?.clone();
    let r = f(world, &mut c);
    if world.get::<Crew>(e).is_some() {
        world.entity_mut(e).insert(c);
    }
    Some(r)
}

/// `deployedTimeSinceBradleyAttackedTarget = 0` (`FireGun`, `FireGunTest`).
pub(super) fn attacked_target(world: &mut World, e: Entity) {
    let now = time(world);
    if let Some(mut c) = world.get_mut::<Crew>(e) {
        c.attacked_target_since = now;
    }
}

/// `timeSinceValidTarget = 0` (`UpdateTargetList` with targets).
pub(super) fn valid_target(world: &mut World, e: Entity) {
    let now = time(world);
    if let Some(mut c) = world.get_mut::<Crew>(e) {
        c.valid_target_since = now;
    }
}

/// A hull-local point in world space (the hull's pose this step).
pub(super) fn hull_point(b: &Bradley, local: PVec3) -> PVec3 {
    b.pos + crate::math::unity::rotate(b.rot, local)
}

/// port: BradleyAPC.TrySpawnScientists
#[crate::probe::hit]
pub fn try_spawn_scientists(world: &mut World, e: Entity, player: Entity) {
    let now = time(world);
    let Some(c) = world.get::<Crew>(e).cloned() else { return };
    if c.deploying || c.mounting || !(now - c.check_since > DEPLOY_ON_DAMAGE_CHECK_INTERVAL) {
        return;
    }
    let frac = (f64::from(crate::combat::state::health(world, e)) / f64::from(super::death::max_health(world, e))) as f32;
    let groups = world.resource::<BradleyData>().crew.groups.clone();
    let triggering: Vec<usize> = (0..groups.len()).filter(|&i| !c.spawned.get(i).copied().unwrap_or(true) && !(frac > groups[i].0)).collect();
    let mut prefabs = c.mounted.clone();
    prefabs.extend(triggering.iter().flat_map(|&i| groups[i].1.iter().cloned()));
    with_crew(world, e, |_, c| c.check_since = now);
    if prefabs.is_empty() {
        return;
    }
    let Some(at) = can_deploy_scientists(world, e, player, prefabs.len()) else { return };
    with_crew(world, e, |_, c| {
        for &i in &triggering {
            c.spawned[i] = true;
        }
        c.mounted.clear();
    });
    super::deploy::start(world, e, player, prefabs, at);
}

/// port: BradleyAPC.CanDeployScientists — the spawn positions, or None.
#[crate::probe::hit]
fn can_deploy_scientists(world: &mut World, e: Entity, attacker: Entity, count: usize) -> Option<Vec<PVec3>> {
    let b = world.get::<Bradley>(e)?.clone();
    let deployed = world.get::<Crew>(e).is_some_and(|c| c.deployed);
    let from: PVec3 = world.get::<crate::entity::Transform>(attacker).map_or(PVec3::ZERO, |t| t.position.into());
    if !deployed && super::path::distance(from, b.pos) > DEPLOY_ATTACK_DISTANCE_MAX {
        return None;
    }
    let points = world.resource::<BradleyData>().crew.spawn_points.clone();
    if points.is_empty() {
        return None;
    }
    let filter = rsf_physics::QueryFilter::mask(GROUND_MASK);
    let ground = |world: &World, origin: PVec3| world.get_resource::<crate::physics::Physics>()?.world.raycast(origin, v3(0.0, -1.0, 0.0), 2.0, &filter).map(|h| h.point);
    let (mut out, mut misses, mut n) = (Vec::new(), 0usize, 0usize);
    loop {
        let hit = ground(world, hull_point(&b, points[n % points.len()]) + v3(0.0, 1.0, 0.0));
        match hit.filter(|&p| crate::npc::brain::events_api::sample_navmesh(world, (p + v3(0.0, 0.3, 0.0)).into(), 6.0)) {
            Some(p) => {
                out.push(p + v3(0.0, 0.1, 0.0));
                n += 1;
                if n >= count {
                    return Some(out);
                }
            }
            None => {
                misses += 1;
                if misses > count * 2 {
                    return None;
                }
            }
        }
    }
}

/// `BradleyAPC.FixedUpdate`'s scientist half, before `DoSimpleAI`.
pub fn fixed_update(world: &mut World, e: Entity, b: &mut Bradley) {
    let Some(c) = world.get::<Crew>(e) else { return };
    if c.mounting {
        update_mount_scientists(world, e);
    } else if c.deployed {
        update_deployed(world, e, b);
    }
}

/// port: BradleyAPC.UpdateDeployed
#[crate::probe::hit]
fn update_deployed(world: &mut World, e: Entity, b: &mut Bradley) {
    let Some(c) = world.get::<Crew>(e).cloned() else { return };
    if c.mounting {
        return;
    }
    let now = time(world);
    let wait = if USE_SMOKE_GRENADES { 8.0 } else { 5.0 };
    let since_attacked = crate::combat::hurt::seconds_since_attacked(world, e);
    let recall = (now - c.deploy_since > wait && alive_scientist_count(world, &c, b) == 0)
        || (b.targets.is_empty() && now - c.valid_target_since > MOUNT_AFTER_NO_TARGETS)
        || (since_attacked > MOUNT_AFTER_NOT_ATTACKED && now - c.deploy_since > MOUNT_AFTER_NOT_ATTACKED)
        || unable_to_fire_at_players(world, &c, now);
    if recall {
        super::deploy::recall(world, e, b);
    }
}

/// port: BradleyAPC.UnableToFireAtPlayers
#[crate::probe::hit]
fn unable_to_fire_at_players(world: &World, c: &Crew, now: f32) -> bool {
    if now - c.attacked_target_since < MOUNT_AFTER_NOT_FIRED {
        return false;
    }
    let dealt = |s: Entity| world.get::<crate::combat::state::CombatState>(s).and_then(|x| x.last_dealt_damage).map_or(f32::INFINITY, |t| world.resource::<crate::sim::SimTime>().seconds() - t);
    !c.active.iter().any(|&s| world.get_entity(s).is_ok() && dealt(s) < MOUNT_AFTER_NOT_FIRED)
}

/// port: BradleyAPC.UpdateMountScientists
#[crate::probe::hit]
fn update_mount_scientists(world: &mut World, e: Entity) {
    let now = time(world);
    with_crew(world, e, |w, c| {
        if active_scientist_count(w, c) <= 0 {
            // AIRoot.SetActive(false): no scientist is left holding the zone
            c.mounting = false;
            c.deployed = false;
            c.deploying = false;
            c.active.clear();
            c.deploy_since = now;
        }
    });
}

/// port: BradleyAPC.ActiveScientistCount
#[crate::probe::hit]
pub(super) fn active_scientist_count(world: &World, c: &Crew) -> i32 {
    c.active.iter().filter(|&&s| world.get_entity(s).is_ok()).count() as i32
}

/// port: BradleyAPC.AliveScientistCount
#[crate::probe::hit]
fn alive_scientist_count(world: &World, c: &Crew, b: &Bradley) -> i32 {
    if c.deployed { active_scientist_count(world, c) } else { b.scientists_to_spawn }
}

/// port: BradleyAPC.OnScientistMounted — the prefab back on the remount list.
#[crate::probe::hit]
pub fn on_scientist_mounted(world: &mut World, e: Entity, scientist: Entity) {
    let Some((prefab, id)) = world.get::<crate::entity::Networkable>(scientist).map(|n| (n.prefab_id, n.id.0)) else { return };
    tracing::debug!(target: "rsf_server::events", "bradley mount f{} scientist {id}", world.resource::<crate::sim::SimTime>().frame);
    let path = world.resource::<crate::truth::Prefabs>().get(prefab).map(|p| p.path.clone());
    let known = world.resource::<BradleyData>().crew.groups.iter().flat_map(|g| g.1.iter()).find(|p| path.as_deref().is_some_and(|q| q.eq_ignore_ascii_case(p))).cloned();
    with_crew(world, e, |_, c| {
        if let Some(p) = known {
            c.mounted.push(p);
        }
        c.active.retain(|&s| s != scientist);
    });
    if let Some(mut b) = world.get_mut::<Bradley>(e) {
        b.scientists_to_spawn += 1;
    }
}

/// port: BradleyAPC.KillSpawnedScientists — `KillScientistsOnBradleyDeath` is off: each living
/// scientist loads design 1.
#[crate::probe::hit]
pub fn kill_spawned_scientists(world: &mut World, e: Entity) {
    let Some(active) = with_crew(world, e, |_, c| std::mem::take(&mut c.active)) else { return };
    if let Some(mut b) = world.get_mut::<Bradley>(e) {
        b.scientists_to_spawn = 0;
    }
    for s in active {
        if world.get_entity(s).is_err() {
            continue;
        }
        crate::npc::brain::events_api::load_ai_design_at_index(world, s, 1);
    }
}
