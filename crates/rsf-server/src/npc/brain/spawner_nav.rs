//! What an `NPCSpawner` gives its NPCs. One riding an entity (truth cargo.json `$infoZone`, `$astar`,
//! `astarGraphs`): `VirtualInfoZone` and the navigator's `AStarGraph`, their points on pose chains
//! under the anchor, read at its current pose. One on a map monument ([`MapRefs`]): `VirtualInfoZone`
//! and `Path` among the world's zones. The A* half of `BaseNavigator`'s movement tick.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::math::{V3, distance};
use rsf_npc::math::direction_2d;
use rsf_npc::navigator::NavType;
use rsf_physics::{Vec3, v3};
use serde_json::Value;

use super::data::{CoverPoint, MovePoint, Zone};
use super::host::pv;
use super::{Facing, Live};
use crate::entity::bounds::transform_rotation;
use crate::events::bradley::path::{Node, RuntimePath, find_path};
use crate::events::heli::data::{bits, chain_of};
use crate::math::unity::transform::{Local, local, world_position, world_rotation};
use crate::math::unity::{FORWARD, move_towards_v, rotate};

type Chain = Vec<Local>;
/// `BasePath.nodes`: each node's chain and its `linked` indices.
pub type Graph = Vec<(Chain, Vec<usize>)>;

#[derive(Debug, Clone)]
struct ZoneMove {
    chain: Chain,
    look_at: Vec<Chain>,
    radius: f32,
    wait_time: f32,
    active: bool,
}

#[derive(Debug, Clone)]
struct AnchoredZone {
    chain: Chain,
    moves: Vec<ZoneMove>,
    covers: Vec<(Chain, f32)>,
}

/// One spawner's `VirtualInfoZone` and `AStarGraph`.
#[derive(Debug, Clone, Default)]
pub struct SpawnerNav {
    /// Tells apart the zones of one anchor.
    index: usize,
    zone: Option<AnchoredZone>,
    graph: Option<Arc<Graph>>,
}

fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v.get(k).and_then(Value::as_array).into_iter().flatten().filter(|p| !p.is_null())
}

fn chain(v: &Value) -> Chain {
    v.get("chain").map(chain_of).unwrap_or_default()
}

fn float(v: &Value, k: &str) -> f32 {
    v.get(k).and_then(bits).unwrap_or(0.0)
}

/// `NPCSpawner.PostSpawnProcess` takes only a `Virtual` zone.
fn zone(z: &Value) -> Option<AnchoredZone> {
    z.get("virtual").and_then(Value::as_bool).filter(|&v| v)?;
    Some(AnchoredZone {
        chain: chain(z),
        moves: list(z, "movePoints")
            .map(|m| ZoneMove {
                chain: chain(m),
                look_at: list(m, "lookAtPoints").map(chain_of).collect(),
                radius: float(m, "radius"),
                wait_time: float(m, "waitTime"),
                active: m.get("active").and_then(Value::as_bool).unwrap_or(true),
            })
            .collect(),
        covers: list(z, "coverPoints").map(|c| (chain(c), float(c, "coverDot"))).collect(),
    })
}

/// A file's `astarGraphs`.
pub fn graphs(dump: &[Value]) -> Vec<Arc<Graph>> {
    let linked = |n: &Value| list(n, "linked").filter_map(|i| usize::try_from(i.as_u64()?).ok()).collect();
    dump.iter().map(|g| Arc::new(list(g, "nodes").map(|n| (chain(n), linked(n))).collect())).collect()
}

/// `graph` with its nodes where `root` puts them.
pub fn posed(graph: &Graph, root: Local) -> RuntimePath {
    let nodes = graph.iter().map(|(c, l)| Node { pos: world_position(&under(root, c)), linked: l.clone(), straightaway: false });
    RuntimePath { nodes: nodes.collect(), base: true, ..Default::default() }
}

/// Spawner record `g`, the `index`th of its anchor; `None` when it sets neither.
pub fn parse(g: &Value, index: usize, graphs: &[Arc<Graph>]) -> Option<Arc<SpawnerNav>> {
    let zone = g.get("$infoZone").and_then(zone);
    let graph = g.get("$astar").and_then(Value::as_u64).and_then(|i| graphs.get(usize::try_from(i).ok()?)).cloned();
    (zone.is_some() || graph.is_some()).then(|| Arc::new(SpawnerNav { index, zone, graph }))
}

/// `e`'s spawner's, with the entity it rides.
pub(super) fn of(world: &World, e: Entity) -> Option<(Entity, Arc<SpawnerNav>)> {
    let i = world.get::<crate::spawn_group::members::Instance>(e)?.group;
    let l = world.get_resource::<crate::spawn_group::SpawnGroups>()?.live.get(i)?;
    Some((l.anchor?, l.def.nav.clone()?))
}

/// A map monument's spawner's `VirtualInfoZone` and `Path` on map record `record`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapRefs {
    pub record: usize,
    /// Its GameObject's name.
    pub zone: Option<String>,
    /// Its place below the monument's root, or only its name without `spawn_group::spawner_paths`' file.
    pub path: Option<String>,
}

/// From a spawngroups.json group; `None` when it sets neither.
/// TODO(exact): a dumped world's file has no `$record` (the two dumped maps have no such spawner).
pub fn map_refs(group: &Value) -> Option<MapRefs> {
    let record = usize::try_from(group.get("$record")?.as_u64()?).ok()?;
    let name = |k: &str| Some(group.get(k)?.as_str()?.split_once(':')?.1.to_owned());
    let place = group.get(crate::spawn_group::spawner_paths::KEY).and_then(Value::as_str).map(str::to_owned);
    let (zone, path) = (name("VirtualInfoZone"), place.or_else(|| name("Path")));
    (zone.is_some() || path.is_some()).then_some(MapRefs { record, zone, path })
}

/// An NPC's `VirtualInfoZone` (a world zone) and `BaseNavigator.Path` (a path handle).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Given {
    pub zone: Option<usize>,
    pub path: Option<u64>,
}

impl MapRefs {
    /// Both among the world's `zones`. `PostSpawnProcess` takes only a `Virtual` zone. A path several of the monument's
    /// match is no answer.
    pub fn resolve(&self, zones: &[Zone]) -> Given {
        let own = || zones.iter().enumerate().filter(|(_, z)| z.source.as_ref().is_some_and(|s| s.0 == self.record));
        let zone = own().find(|(_, z)| z.virtual_ && z.source.as_ref().map(|s| &s.1) == self.zone.as_ref()).map(|(i, _)| i);
        let mut named = own().flat_map(|(i, z)| z.paths.iter().enumerate().map(move |(k, p)| (super::zones::path_handle(i, k), p)));
        let is = |place: &str| self.path.as_ref().is_some_and(|want| place.strip_suffix(want.as_str()).is_some_and(|up| up.is_empty() || up.ends_with('/')));
        let mut named = named.by_ref().filter(|(_, p)| is(&p.place)).map(|(h, _)| h);
        let path = named.next().filter(|_| named.next().is_none());
        Given { zone, path }
    }
}

/// What `e`'s map spawner gives it.
pub(super) fn given(world: &World, e: Entity, zones: &[Zone]) -> Given {
    let refs = || {
        let i = world.get::<crate::spawn_group::members::Instance>(e)?.group;
        world.get_resource::<crate::spawn_group::SpawnGroups>()?.live.get(i)?.def.refs.as_ref()
    };
    refs().map_or_else(Given::default, |r| r.resolve(zones))
}

fn under(root: Local, chain: &[Local]) -> Chain {
    std::iter::once(root).chain(chain.iter().copied()).collect()
}

impl AnchoredZone {
    fn posed(&self, root: Local) -> Zone {
        let at = |c: &Chain| pv(world_position(&under(root, c)));
        Zone {
            position: at(&self.chain),
            virtual_: true,
            move_points: self
                .moves
                .iter()
                .map(|m| MovePoint { pos: at(&m.chain), radius: m.radius, wait_time: m.wait_time, look_at: m.look_at.iter().map(at).collect(), active: m.active, gone: false })
                .collect(),
            cover_points: self
                .covers
                .iter()
                .map(|(c, dot)| CoverPoint { pos: at(c), forward: pv(rotate(world_rotation(&under(root, c)), FORWARD)), cover_dot: *dot, gone: false })
                .collect(),
            ..Default::default()
        }
    }
}

fn vec(p: V3) -> Vec3 {
    v3(p[0], p[1], p[2])
}

impl Live<'_> {
    fn anchor(&self) -> Option<(Local, &SpawnerNav)> {
        let (anchor, nav) = self.b.spawner.as_ref()?;
        let at = crate::entity::bounds::position(self.w, *anchor)?;
        Some((local(at, transform_rotation(self.w, *anchor)), nav))
    }

    /// The spawner's zone id (the anchor's index and the spawner's, clear of `overrides`' ids).
    pub(super) fn anchored_zone_id(&self) -> Option<usize> {
        let (anchor, nav) = self.b.spawner.as_ref().filter(|(a, n)| n.zone.is_some() && self.w.get_entity(*a).is_ok())?;
        Some(super::overrides::VIRTUAL + ((nav.index + 1) << 33) + anchor.index_u32() as usize)
    }

    pub(super) fn anchored_zone(&self) -> Option<Zone> {
        let (root, nav) = self.anchor()?;
        Some(nav.zone.as_ref()?.posed(root))
    }

    /// `AStarGraph` with its nodes where they are now.
    fn astar_graph(&self) -> Option<RuntimePath> {
        let (root, nav) = self.anchor()?;
        Some(posed(nav.graph.as_ref()?, root))
    }

    /// `BasePathNode.Position`.
    fn astar_position(&self, node: usize) -> Option<V3> {
        let (root, nav) = self.anchor()?;
        Some(pv(world_position(&under(root, &nav.graph.as_ref()?.get(node)?.0))))
    }

    pub(super) fn closest_node(&self, p: V3) -> Option<(usize, V3)> {
        let g = self.astar_graph().filter(|g| !g.nodes.is_empty())?;
        let i = g.closest_to_point(vec(p));
        Some((i, pv(g.nodes[i].pos)))
    }

    pub(super) fn find_node_path(&self, start: usize, goal: usize) -> Option<Vec<usize>> {
        Some(find_path(&self.astar_graph()?, start, goal)?.0)
    }

    /// `UpdateMovement` on an A* path: `UpdatePositionAndRotation` steps the body to the path's next
    /// node, a node within `StoppingDistance` is popped and the last one stops the navigator, leaving
    /// the aim as it is. `speed`: `Agent.speed`.
    pub(super) fn astar_tick(&mut self, speed: f32, delta: f32) {
        debug_assert_eq!(self.b.navigator.current, NavType::AStar);
        let next = self.b.navigator.astar_path.as_ref().and_then(|p| p.last().copied());
        let to = next.and_then(|n| self.astar_position(n)).unwrap_or_else(|| self.me());
        let mut moved = false;
        if next.is_some() {
            moved = self.set_transform_position(pv(move_towards_v(vec(self.me()), vec(to), speed * delta)));
            if distance(to, self.me()) <= self.b.navigator.stopping_distance {
                let path = self.b.navigator.astar_path.as_mut();
                if path.is_some_and(|p| {
                    p.pop();
                    p.is_empty()
                }) {
                    let mut n = std::mem::take(&mut self.b.navigator);
                    n.stop(self);
                    self.b.navigator = n;
                    return self.sync_if(moved);
                }
            }
        }
        let velocity = matches!(self.b.facing, Facing::None).then(|| direction_2d(to, self.me()));
        let aim = self.facing_aim(velocity).and_then(|d| self.set_aim_direction(d));
        moved |= aim.is_some_and(|q| self.turn(q));
        self.sync_if(moved);
    }
}
