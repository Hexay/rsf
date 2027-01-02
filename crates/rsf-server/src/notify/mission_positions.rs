//! `BaseMission.Server_UpdateMissionValidState`'s position generators: whether each finds a
//! position, with vanilla's draws, and the exclusive positions they block for later missions.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::mission_instance_port::{BlockedPoints, cache_distance_values, remove_position_blockers};
use super::mission_point_port::{MissionPoint, MissionPoints, get_mission_points};
use super::world_position_generator::{WorldSampler, sample_position};
use crate::entity::{NetId, NetIndex, Transform};
use crate::math::unity;
use crate::physics::Physics;
use crate::rand::unpinned_range_int;
use crate::truth::missions::MissionData;
use crate::truth::position_generators::{PositionGenerator, PositionType, RelativeTo};
use crate::world::WorldInfo;
use crate::world::layers::TerrainLayers;

const SITE: &str = "PositionGenerator.TryGetPosition";
const DIVE_SITE: &str = "DiveSite";
const BOOMBOX_STATIC: &str = "/boombox.static.prefab";
/// `EnvironmentType.UnderwaterLab`
const UNDERWATER_LAB: u32 = 0x40;

/// `MissionPoint.server_allMissionPoints`, `TerrainMeta.Path.DungeonBaseEntrances`,
/// `BaseMission.blockedPoints` (by the asking mission's catalog index) and the samplers.
#[derive(Debug, Clone, Default)]
pub struct MissionWorld {
    /// The scene's points; a dive site's come and go with it ([`Self::registered`]).
    points: MissionPoints,
    /// A dive site's `MissionPoint.Flags`.
    dive_site_flags: Option<i32>,
    labs: Vec<PVec3>,
    pub(super) blocked: BlockedPoints,
    pub(super) samplers: HashMap<String, Option<WorldSampler>>,
}

/// `TransformEx.DropToGround` of a dumped point that has `dropToGround`: the first thing within 100 m below.
fn dropped(world: &World, point: &serde_json::Value, at: PVec3) -> PVec3 {
    let drops = point.get("dropToGround").and_then(serde_json::Value::as_bool) == Some(true) && world.contains_resource::<Physics>();
    let ground = drops.then(|| crate::events::misc_port::get_ground_info(world, at, 100.0, -1, None));
    ground.filter(|g| g.0).map_or(at, |g| g.1)
}

impl MissionWorld {
    /// A recorded state: its registered points, labs and blocked points.
    pub(super) fn of(points: MissionPoints, labs: Vec<PVec3>, blocked: BlockedPoints) -> Self {
        Self { points, labs, blocked, ..Self::default() }
    }

    /// From the world's truth files (`missionpoints.<size>.<seed>.json`, `monuments.<size>.<seed>.json`).
    /// A `dropToGround` point is taken where `MissionPoint.DropToGround` puts it 0.5 s into the boot.
    // TODO(exact): DungeonBaseEntrances read as the lab monuments, in list order (same prefab roots; the list itself isn't dumped)
    pub fn load(world: &World) -> Self {
        let (Some(info), Some(cfg)) = (world.get_resource::<WorldInfo>(), world.get_resource::<crate::config::ServerConfig>()) else { return Self::default() };
        let rows = |file: &str, key: &str| {
            let path = cfg.truth.join(format!("{file}.{}.{}.json", info.size, info.seed));
            let v = std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
            v.and_then(|v| v.get(key)?.as_array().cloned()).unwrap_or_default()
        };
        let bits = |v: &serde_json::Value| {
            let c: Vec<f32> = v.as_array()?.iter().map(|x| u32::from_str_radix(x.as_str()?, 16).ok().map(f32::from_bits)).collect::<Option<_>>()?;
            (c.len() == 3).then(|| rsf_physics::v3(c[0], c[1], c[2]))
        };
        // the dump's own boot had dive sites: their points are those of another run
        let all = rows("missionpoints", "missionPoints");
        let owned_by = |p: &serde_json::Value, owner: &str| p.get("owner").and_then(serde_json::Value::as_str) == Some(owner);
        let dive_site_flags = all.iter().find(|p| owned_by(p, DIVE_SITE)).and_then(|p| p.get("flags")?.as_i64()).map(|f| f as i32);
        let points = all
            .iter()
            .filter(|p| owned_by(p, ""))
            .filter_map(|p| Some(MissionPoint { flags: p.get("flags")?.as_i64()? as i32, position: dropped(world, p, bits(p.get("position")?)?) }))
            .zip(0..)
            .map(|(p, i)| (i, p))
            .collect();
        let labs = rows("monuments", "monuments")
            .iter()
            .filter(|m| m.get("$path").and_then(serde_json::Value::as_str).is_some_and(|p| p.contains("/underwater_lab/")))
            .filter_map(|m| bits(m.get("positionBits")?))
            .collect();
        Self { points: MissionPoints(points), dive_site_flags, labs, ..Self::default() }
    }

    /// `MissionPoint.server_allMissionPoints` now: the scene's, then the live dive sites' by net id.
    // TODO(exact): the list's swap-remove when a dive site goes, and its point's local offset (taken at the site's own position)
    fn registered(&self, world: &mut World) -> MissionPoints {
        let mut all = self.points.clone();
        let Some(flags) = self.dive_site_flags else { return all };
        let sites = placed(world, DiveSites, |p| p.is(DIVE_SITE));
        all.0.extend(sites.into_iter().map(|(id, position)| (id, MissionPoint { flags, position })));
        all
    }

    /// `BaseMission.Server_UpdateMissionValidState`'s position generators — whether each of `mission`'s
    /// finds a position for `provider`, and those points; outer `None` when one isn't ported, its data
    /// is missing or an objective reads the world too. `handle` = the mission's catalog index.
    pub fn validate(&mut self, world: &mut World, handle: u64, provider: u64, mission: u32) -> Option<Option<Vec<(String, PVec3)>>> {
        let def = world.get_resource::<MissionData>()?.missions.get(&mission)?;
        let (generators, world_objectives) = (def.generators.clone(), def.world_objectives);
        remove_position_blockers(&mut self.blocked, handle);
        let mut found: Vec<(String, PVec3)> = Vec::new();
        for g in &generators {
            let near = match &g.relative_to {
                RelativeTo::Provider => Some(provider_position(world, provider)?),
                RelativeTo::Position(p) => found.iter().find(|(k, _)| k == p).map(|f| f.1),
                RelativeTo::Player => None,
            };
            let at = match near {
                Some(near) => self.try_get_position(world, g, near)?,
                None => None,
            };
            let Some(at) = at else {
                remove_position_blockers(&mut self.blocked, handle);
                return Some(None);
            };
            found.push((g.identifier.clone(), at));
            if g.exclusive {
                self.blocked.0.entry(handle).or_default().push(at);
            }
        }
        (!world_objectives).then_some(Some(found))
    }

    /// port: BaseMission.PositionGenerator.TryGetPosition — outer `None`: a type not ported.
    #[crate::probe::hit(vector = super::mission_vectors::try_get_position)]
    pub(super) fn try_get_position(&mut self, world: &mut World, g: &PositionGenerator, near: PVec3) -> Option<Option<PVec3>> {
        let d = cache_distance_values(g.min_dist, g.max_dist);
        Some(match &g.kind {
            PositionType::MissionPoint { flags, exclusion_flags } => {
                let mut points = Vec::new();
                let all = self.registered(world);
                let mut query = |max| get_mission_points(&all, &self.blocked, &mut points, near, (d.min_sqr, max), *flags, *exclusion_flags);
                let any = query(d.max_sqr) || (g.allow_double && query(d.max_2x_sqr));
                any.then(|| points[unpinned_range_int(world, SITE, 0, points.len() as i32) as usize])
            }
            PositionType::World(name) => {
                let s = self.samplers.entry(name.clone()).or_insert_with(|| sampler(world, name)).as_mut()?;
                sample_position(world, s, &self.blocked, near, (g.min_dist, g.max_dist), &d, g.allow_double)
            }
            PositionType::LabWithBoomboxes { sqr_min_distance } => self.lab_with_boomboxes(world, *sqr_min_distance),
            PositionType::Other => return None,
        })
    }

    /// The first drawn lab with two static boomboxes near it inside an underwater lab volume.
    fn lab_with_boomboxes(&self, world: &mut World, sqr_min_distance: f32) -> Option<PVec3> {
        let boxes = static_boomboxes(world);
        // gotcha: vanilla removes a tried position from its set but indexes the full entrance list
        let mut left = self.labs.len();
        while left > 0 {
            let lab = self.labs[unpinned_range_int(world, SITE, 0, left as i32) as usize];
            let near = |b: &&PVec3| unity::sqr_magnitude(lab - **b) <= sqr_min_distance && in_underwater_lab(world, **b);
            if boxes.iter().filter(near).nth(1).is_some() {
                return Some(lab);
            }
            left -= 1;
        }
        None
    }
}

pub(super) fn sampler(world: &World, name: &str) -> Option<WorldSampler> {
    // a world without terrain can't say whether a position exists
    world.get_resource::<TerrainLayers>()?;
    world.get_resource::<Physics>()?.world.terrain()?;
    world.get_resource::<MissionData>()?.world_generators.get(name).map(WorldSampler::new)
}

/// `IMissionProvider.ProviderPosition`: the NPC's transform.
pub(crate) fn provider_position(world: &World, id: u64) -> Option<PVec3> {
    let e = *world.get_resource::<NetIndex>()?.0.get(&NetId(id))?;
    world.get::<Transform>(e).map(|t| t.position.into())
}

#[derive(PartialEq)]
struct DiveSites;

#[derive(PartialEq)]
struct StaticBoomboxes;

/// The networkables whose prefab `is`, by net id, with their positions now.
fn placed<K: PartialEq + Send + Sync + 'static>(world: &mut World, key: K, is: impl Fn(&crate::truth::PrefabInfo) -> bool) -> Vec<(u64, PVec3)> {
    let all = crate::entity::net_cached::net_cached(world, key, |w| crate::entity::net_cached::of_prefabs(w, is));
    all.iter().filter_map(|&(id, e)| Some((id, world.get::<Transform>(e)?.position.into()))).collect()
}

/// `EnvironmentManager.Check(at, EnvironmentType.UnderwaterLab)`.
pub(crate) fn in_underwater_lab(world: &World, at: PVec3) -> bool {
    crate::world::env_volumes::check(world, at, UNDERWATER_LAB, 0.01)
}

/// `DeployableBoomBox.ServerStaticInstances`' positions (only counted, so in no order).
pub(crate) fn static_boomboxes(world: &mut World) -> Vec<PVec3> {
    let is_static = |p: &crate::truth::PrefabInfo| p.path.to_ascii_lowercase().ends_with(BOOMBOX_STATIC);
    placed(world, StaticBoomboxes,is_static).into_iter().map(|p| p.1).collect()
}
