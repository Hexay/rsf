//! Vector invokers of the mission position generators and `BasePlayer.SendCargoPatrolPath`: each decodes the state
//! data/vector-probes/missions.toml records and reports what vanilla keeps in statics or hands back in `out` params.

use bevy_ecs::prelude::World;
use md5::{Digest, Md5};
use rsf_net::{Payload, RpcMessage};
use rsf_physics::Vec3;
use rsf_proto::generated::protobuf::OceanPaths;
use rsf_proto::generated::unityengine::Vector3;
use rsf_proto::{Limits, Message};
use serde_json::json;

use super::mission_instance_port::BlockedPoints;
use super::mission_point_port::{MissionPoint, MissionPoints};
use super::mission_positions::{MissionWorld, sampler};
use super::world_position_generator::{Positions, WorldSampler, align_to_ground};
use crate::entity::groups::Subscriber;
use crate::entity::rpc;
use crate::net::{NetCommand, Outbox};
use crate::probe::V;
use crate::spawn::SpawnFilter;
use crate::truth::missions::MissionData;
use crate::truth::position_generators::{PositionType, RelativeTo, WorldGeneratorDef};
use crate::vector::answers::{put_out, put_static};
use crate::vector::{FromValue, Json, Vector, lend_connection, net_entity};

type Out = Result<Option<Json>, String>;

const INSTANCE: &str = "WorldPositionGenerator.precalculatePositionsInstance";
const BLOCKED: &str = "BaseMission.blockedPoints.Values.*.*";

fn floats(p: Vec3) -> V {
    V::Floats(vec![p.x, p.y, p.z])
}

fn field<T: FromValue>(o: &serde_json::Map<String, Json>, name: &str) -> Result<T, String> {
    let x = o.get(name).ok_or_else(|| format!("{name} not recorded"))?;
    T::from_value(x).ok_or_else(|| format!("{name}: can't decode {x}"))
}

fn arg<T: FromValue>(v: &Vector, name: &str) -> Result<T, String> {
    field(&v.args, name)
}

fn this<T: FromValue>(v: &Vector, name: &str) -> Result<T, String> {
    field(&v.this().ok_or("no this")?.v, name)
}

/// The recorded list at `path`, decoded.
fn list<T: FromValue>(o: &serde_json::Map<String, Json>, path: &str) -> Result<Vec<T>, String> {
    let a = o.get(path).and_then(Json::as_array).ok_or_else(|| format!("{path} not recorded"))?;
    a.iter().map(|x| T::from_value(x).ok_or_else(|| format!("{path}: can't decode {x}"))).collect()
}

fn blocked(v: &Vector) -> Result<BlockedPoints, String> {
    let sets = v.pre.s.get(BLOCKED).and_then(Json::as_array).ok_or("blockedPoints not recorded")?;
    let set = |s: &Json| s.as_array()?.iter().map(Vec3::from_value).collect::<Option<Vec<_>>>();
    let sets = sets.iter().map(set).collect::<Option<Vec<_>>>().ok_or("blockedPoints: can't decode")?;
    Ok(BlockedPoints((0..).zip(sets).collect()))
}

/// The generator asset `name` as `PrecalculatePositions` leaves it. An error when `_processedValuesCache` (under
/// `at`) already holds a list for (`origin`, `min`) and one of `maxes`: an earlier call left it in an order the
/// record lacks.
fn fresh(w: &World, v: &Vector, (name, at): (&str, &str), origin: Vec3, min: f32, maxes: &[f32]) -> Result<WorldSampler, String> {
    let node = &v.this().ok_or("no this")?.v;
    let key = |k: &str| format!("{at}_processedValuesCache.Keys.*.{k}");
    let used = list::<Vec3>(node, &key("origin"))?.into_iter().zip(list::<f32>(node, &key("minDist"))?);
    if used.zip(list::<f32>(node, &key("maxDist"))?).any(|(k, max)| k == (origin, min) && maxes.contains(&max)) {
        return Err("a list an earlier call reordered".into());
    }
    let mut s = sampler(w, name).ok_or_else(|| format!("no generator {name}"))?;
    if field(node, &format!("{at}isInitialized"))? {
        let def = &w.resource::<MissionData>().world_generators[name];
        s.positions = Positions::precalculate(w, def);
    }
    Ok(s)
}

/// The recorded asset; only the missions' own are in positiongenerators.json, which must agree.
pub fn precalculate_positions(w: &mut World, v: &Vector) -> Out {
    let of = |k: &str| format!("positionGenerator.{k}");
    let mask = |k: &str| arg::<i32>(v, &of(&format!("Filter.{k}")));
    let name: String = arg(v, &of("name"))?;
    let def = WorldGeneratorDef {
        filter: SpawnFilter { splat_type: mask("SplatType")?, biome_type: mask("BiomeType")?, topology_any: mask("TopologyAny")?, topology_all: mask("TopologyAll")?, topology_not: mask("TopologyNot")? },
        cutoff: arg(v, &of("FilterCutoff"))?,
        above_water: arg(v, &of("aboveWater"))?,
        max_slope_radius: arg(v, &of("MaxSlopeRadius"))?,
        max_slope_degrees: arg(v, &of("MaxSlopeDegrees"))?,
        check_sphere_radius: arg(v, &of("CheckSphereRadius"))?,
        check_sphere_mask: arg(v, &of("CheckSphereMask.value"))?,
    };
    if let Some(dumped) = w.resource::<MissionData>().world_generators.get(&name).filter(|d| **d != def) {
        return Err(format!("positiongenerators.json {name}: {dumped:?}, recorded {def:?}"));
    }
    let s = Positions::precalculate(w, &def).ok_or("no terrain")?;
    let md5: String = Md5::digest(s.tree.base()).iter().map(|b| format!("{b:02x}")).collect();
    put_static(&format!("{INSTANCE}.name"), name.into());
    put_static("WorldPositionGenerator.res", s.tree.size().into());
    put_static("WorldPositionGenerator.map", json!({"len": s.tree.base().len(), "md5": md5}));
    put_static(&format!("{INSTANCE}._origin"), floats(s.origin).json());
    put_static(&format!("{INSTANCE}._area"), floats(s.area).json());
    put_static(&format!("{INSTANCE}._quadtree.Root.Value"), s.tree.value(s.tree.root()).into());
    Ok(None)
}

pub fn try_sample(w: &mut World, v: &Vector) -> Out {
    let (origin, min, max) = (arg::<Vec3>(v, "origin")?, arg::<f32>(v, "minDist")?, arg::<f32>(v, "maxDist")?);
    let doubled = (arg(v, "minDist_2x")?, arg(v, "maxDist_2x")?);
    let mut s = fresh(w, v, (&this::<String>(v, "name")?, ""), origin, min, &[max])?;
    let mut at = Vec3::ZERO;
    let found = s.try_sample(w, &blocked(v)?, origin, (min, max), doubled, &mut at);
    put_out("position", floats(at));
    Ok(Some(found.into()))
}

pub fn try_align_to_ground(w: &mut World, v: &Vector) -> Out {
    let mut at = Vec3::ZERO;
    let ok = align_to_ground(w, arg(v, "wishPosition")?, &mut at);
    put_out("correctedPosition", floats(at));
    Ok(Some(ok.into()))
}

/// The generator is the mission's in missions.json, `near` the recorded provider's position.
pub fn try_get_position(w: &mut World, v: &Vector) -> Out {
    let mission: u32 = arg(v, "instance.missionID")?;
    let identifier: String = this(v, "identifier")?;
    let def = w.resource::<MissionData>().missions.get(&mission).ok_or("mission not dumped")?;
    let g = def.generators.iter().find(|g| g.identifier == identifier).cloned().ok_or("generator not dumped")?;
    let recorded = (this(v, "minDistForMovePoint")?, this(v, "maxDistForMovePoint")?, this(v, "allowDoubleDistanceIfNoOptionsAreFound")?);
    if (g.min_dist, g.max_dist, g.allow_double) != recorded {
        return Err(format!("missions.json {identifier} isn't the recorded generator"));
    }
    if g.relative_to != RelativeTo::Provider {
        return Err("relative to another position".into());
    }
    let near: Vec3 = arg(v, "instance.GetMissionProvider().ProviderPosition()")?;
    let flags = list::<i32>(&v.pre.s, "MissionPoint.server_allMissionPoints.*.Flags")?;
    let at = list::<Vec3>(&v.pre.s, "MissionPoint.server_allMissionPoints.*.transform.position")?;
    let points = flags.into_iter().zip(at).map(|(flags, position)| MissionPoint { flags, position });
    let labs = list(&v.pre.s, "TerrainMeta.Path.DungeonBaseEntrances.*.transform.position")?;
    let mut state = MissionWorld::of(MissionPoints((0..).zip(points).collect()), labs, blocked(v)?);
    if let PositionType::World(name) = &g.kind {
        let s = fresh(w, v, (name, "worldPositionGenerator."), near, g.min_dist, &[g.max_dist, g.max_dist * 2.0])?;
        state.samplers.insert(name.clone(), Some(s));
    }
    let found = state.try_get_position(w, &g, near).ok_or("position type not ported")?;
    if let Some(p) = found {
        put_out("outPosition", floats(p));
    }
    Ok(Some(found.is_some().into()))
}

/// Vanilla's message is `cachedOceanPaths` itself, so the sent one is reported as that static.
pub fn send_cargo_patrol_path(w: &mut World, v: &Vector) -> Out {
    let id = v.ent.ok_or("no this")?;
    let e = net_entity(w, &id.into())?.ok_or("no this")?;
    let conn = lend_connection(w, e, id)?;
    w.entity_mut(e).insert(Subscriber::new(conn));
    let before = w.resource::<Outbox>().0.len();
    crate::entity::loading::send_cargo_patrol_path(w, e);
    let sent = w.resource::<Outbox>().0[before..].iter().find_map(|c| match c {
        NetCommand::Send { data, .. } => RpcMessage::decode(data).ok().filter(|m| m.name_id == rpc::RECEIVE_CARGO_PATROL_PATH),
        NetCommand::Close { .. } => None,
    });
    let msg = OceanPaths::decode(&sent.ok_or("nothing sent")?.args, Limits::NONE).map_err(|e| format!("OceanPaths: {e:?}"))?;
    let points = |l: &[Vector3]| Json::from(l.iter().map(|p| V::Floats(vec![p.x, p.y, p.z]).json()).collect::<Vec<_>>());
    put_static("BasePlayer.cachedOceanPaths.cargoPatrolPath", points(&msg.cargo_patrol_path));
    let approaches: Vec<Json> = msg.harbor_approaches.iter().map(|l| points(&l.vector_points)).collect();
    put_static("BasePlayer.cachedOceanPaths.harborApproaches.*.vectorPoints", approaches.into());
    Ok(None)
}
