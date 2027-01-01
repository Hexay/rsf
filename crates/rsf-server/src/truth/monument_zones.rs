//! monumentzones.json (`tools/truth/src/MonumentZoneDump.cs`): each placeable world prefab's own
//! `AIInformationZone`s and points on its transform tree; `npc::brain::world_zones` places them.

use std::collections::HashMap;

use rsf_physics::math::quat;
use rsf_physics::{Vec3, v3};
use rsf_unity::unity::transform::Local;
use serde_json::Value;

use crate::Error;

pub const FILE: &str = "monumentzones.json";

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    /// None: the prefab's root (node 0).
    pub parent: Option<usize>,
    pub local: Local,
    pub active_self: bool,
}

#[derive(Debug, Clone)]
pub struct MoveDef {
    pub node: usize,
    pub radius: f32,
    pub wait_time: f32,
    pub look_at: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct CoverDef {
    pub node: usize,
    pub cover_dot: f32,
}

#[derive(Debug, Clone)]
pub struct PathDef {
    pub node: usize,
    pub looped: bool,
    /// Indices into the zone's `moves`.
    pub points: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct ZoneDef {
    pub node: usize,
    pub enabled: bool,
    pub center: Vec3,
    pub extents: Vec3,
    pub virtual_: bool,
    /// `AIInformationGrid.CellSize` and its `AIPoint` nodes in hierarchy order.
    pub grid: Option<(i32, Vec<usize>)>,
    pub moves: Vec<MoveDef>,
    pub covers: Vec<CoverDef>,
    pub paths: Vec<PathDef>,
}

#[derive(Debug, Clone, Default)]
pub struct ZonePrefab {
    pub nodes: Vec<Node>,
    pub zones: Vec<ZoneDef>,
    /// `DungeonBaseInfo` / `DungeonBaseLink` nodes.
    pub entrances: Vec<usize>,
    pub links: Vec<usize>,
}

impl ZonePrefab {
    /// `node`'s ancestors and itself, root first.
    pub fn lineage(&self, node: usize) -> Vec<usize> {
        let mut out: Vec<usize> = std::iter::successors(Some(node), |&n| self.nodes[n].parent).collect();
        out.reverse();
        out
    }

    /// The names from below the root down to `node`.
    pub fn place(&self, node: usize) -> String {
        self.lineage(node)[1..].iter().map(|&n| self.nodes[n].name.as_str()).collect::<Vec<_>>().join("/")
    }

    /// `activeInHierarchy` once placed: the spawn activates the root whatever the prefab stores.
    pub fn active(&self, node: usize) -> bool {
        self.lineage(node)[1..].iter().all(|&n| self.nodes[n].active_self)
    }
}

#[derive(Debug, Clone, Default)]
pub struct MonumentZones(HashMap<u32, ZonePrefab>);

fn field<'a>(v: &'a Value, k: &str) -> Result<&'a Value, Error> {
    v.get(k).ok_or_else(|| format!("{FILE}: no `{k}` in {}", v.to_string().chars().take(120).collect::<String>()).into())
}

fn list<'a>(v: &'a Value, k: &str) -> Result<&'a [Value], Error> {
    field(v, k)?.as_array().map(Vec::as_slice).ok_or_else(|| format!("{FILE}: `{k}` is no list").into())
}

fn float(v: &Value, k: &str) -> Result<f32, Error> {
    field(v, k)?.as_f64().map(|f| f as f32).ok_or_else(|| format!("{FILE}: `{k}` is no number").into())
}

fn boolean(v: &Value, k: &str) -> Result<bool, Error> {
    field(v, k)?.as_bool().ok_or_else(|| format!("{FILE}: `{k}` is no bool").into())
}

fn index(v: &Value) -> Result<usize, Error> {
    v.as_u64().map(|i| i as usize).ok_or_else(|| format!("{FILE}: `{v}` is no index").into())
}

fn vec(v: &Value) -> Result<Vec3, Error> {
    Ok(v3(float(v, "x")?, float(v, "y")?, float(v, "z")?))
}

fn indices(v: &Value, k: &str) -> Result<Vec<usize>, Error> {
    list(v, k)?.iter().map(index).collect()
}

fn node(n: &Value) -> Result<Node, Error> {
    let r = field(n, "rotation")?;
    let rotation = quat(float(r, "x")?, float(r, "y")?, float(r, "z")?, float(r, "w")?);
    Ok(Node {
        name: field(n, "name")?.as_str().unwrap_or_default().to_owned(),
        parent: field(n, "parent")?.as_u64().map(|p| p as usize),
        local: Local { position: vec(field(n, "position")?)?, rotation, scale: vec(field(n, "scale")?)? },
        active_self: boolean(n, "active")?,
    })
}

fn zone(z: &Value) -> Result<ZoneDef, Error> {
    if boolean(z, "terrainYOnEnable")? {
        return Err(format!("{FILE}: a world prefab's zone snaps its points to the terrain (SetMovePointsY), not ported").into());
    }
    let moves = list(z, "movePoints")?.iter().map(|m| {
        Ok(MoveDef { node: index(field(m, "node")?)?, radius: float(m, "radius")?, wait_time: float(m, "waitTime")?, look_at: indices(m, "lookAtPoints")? })
    });
    let covers = list(z, "coverPoints")?.iter().map(|c| Ok(CoverDef { node: index(field(c, "node")?)?, cover_dot: float(c, "coverDot")? }));
    let paths = list(z, "paths")?.iter().map(|p| {
        Ok(PathDef { node: index(field(p, "node")?)?, looped: field(p, "loopMode")?.as_str() == Some("Loop"), points: indices(p, "points")? })
    });
    let bounds = field(z, "bounds")?;
    Ok(ZoneDef {
        node: index(field(z, "node")?)?,
        enabled: boolean(z, "enabled")?,
        center: vec(field(bounds, "center")?)?,
        extents: vec(field(bounds, "extents")?)?,
        virtual_: boolean(z, "virtual")?,
        grid: match field(z, "gridCellSize")?.as_i64() {
            Some(size) => Some((size as i32, indices(z, "gridPoints")?)),
            None => None,
        },
        moves: moves.collect::<Result<_, Error>>()?,
        covers: covers.collect::<Result<_, Error>>()?,
        paths: paths.collect::<Result<_, Error>>()?,
    })
}

impl MonumentZones {
    /// Fails on a dump whose `failed` lists a prefab it couldn't load.
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let j: Value = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        let failed = list(&j, "failed")?;
        if !failed.is_empty() {
            return Err(format!("{FILE}: prefabs not loaded: {failed:?}").into());
        }
        let prefab = |p: &Value| {
            let zones = ZonePrefab {
                nodes: list(p, "nodes")?.iter().map(node).collect::<Result<_, Error>>()?,
                zones: list(p, "zones")?.iter().map(zone).collect::<Result<_, Error>>()?,
                entrances: indices(p, "entrances")?,
                links: indices(p, "links")?,
            };
            Ok((index(field(p, "prefabID")?)? as u32, zones))
        };
        Ok(Self(list(&j, "prefabs")?.iter().map(prefab).collect::<Result<_, Error>>()?))
    }

    pub fn get(&self, prefab_id: u32) -> Option<&ZonePrefab> {
        self.0.get(&prefab_id)
    }
}
