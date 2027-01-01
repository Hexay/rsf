//! The world's `AIInformationZone.zones` as boot leaves them: each placed prefab's zones
//! (monumentzones.json × the map's prefab records, in record then hierarchy order, as OnEnable
//! registers them), then every underwater lab's merged `AIZ` (`GenerateDungeonBase.SetupAI`).

use rsf_ai::math::V3;
use rsf_npc::zone_grid::{Bounds, Grid};
use rsf_physics::math::lossy::lossy_scale;
use rsf_physics::vanilla as obb;
use rsf_physics::{Quat, Vec3, v3};
use rsf_proto::generated::protobuf::PrefabData;
use rsf_unity::unity::transform::{Local, inverse_transform_point, local_for_world, store, world_position, world_rotation};

use super::data::{CoverPoint, MovePath, MovePoint, Zone};
use crate::math::unity::builtins::euler3;
use crate::math::unity::vec::distance_2d;
use crate::truth::monument_zones::{MonumentZones, ZoneDef, ZonePrefab};

/// `Merge`'s widening of the encapsulated bounds.
const MERGE_MARGIN: Vec3 = v3(5.0, 0.0, 5.0);

/// A record's prefab at its placement (`GameManager.CreatePrefab(pos, rot, scale)`).
struct Placed<'a> {
    /// Its index in the map's records.
    record: usize,
    prefab: &'a ZonePrefab,
    root: Local,
}

/// A transform's chain, root first.
type Chain = Vec<Local>;

/// A registered zone before its points are posed.
struct Live<'a> {
    chain: Chain,
    bounds: Bounds,
    def: &'a ZoneDef,
    placed: usize,
    merged: bool,
}

fn arr(v: Vec3) -> V3 {
    [v.x, v.y, v.z]
}

fn vec(v: V3) -> Vec3 {
    v3(v[0], v[1], v[2])
}

impl Placed<'_> {
    fn chain(&self, node: usize) -> Chain {
        let mut chain: Chain = self.prefab.lineage(node).iter().map(|&n| self.prefab.nodes[n].local).collect();
        chain[0] = self.root;
        chain
    }

    fn move_point(&self, at: &impl Fn(Chain) -> Chain, zone: &ZoneDef, i: usize) -> MovePoint {
        let m = &zone.moves[i];
        // a look-at transform under its point rides along with it when Merge re-parents the point
        let look = |&n: &usize| {
            let line = self.prefab.lineage(n);
            let Some(k) = line.iter().position(|&a| a == m.node) else { return arr(world_position(&self.chain(n))) };
            let mut chain = at(self.chain(m.node));
            chain.extend(self.chain(n).drain(k + 1..));
            arr(world_position(&chain))
        };
        MovePoint {
            pos: arr(world_position(&at(self.chain(m.node)))),
            radius: m.radius,
            wait_time: m.wait_time,
            look_at: m.look_at.iter().map(look).collect(),
            active: self.prefab.active(m.node),
            gone: false,
        }
    }

    /// `AddInitialPoints`' lists: every move point, active cover points and paths only.
    fn moves(&self, at: impl Fn(Chain) -> Chain, zone: &ZoneDef) -> Vec<MovePoint> {
        (0..zone.moves.len()).map(|i| self.move_point(&at, zone, i)).collect()
    }

    fn covers(&self, at: impl Fn(Chain) -> Chain, zone: &ZoneDef) -> Vec<CoverPoint> {
        let active = zone.covers.iter().filter(|c| self.prefab.active(c.node));
        active
            .map(|c| {
                let chain = at(self.chain(c.node));
                let q = world_rotation(&chain);
                CoverPoint { pos: arr(world_position(&chain)), forward: rsf_ai::math::rotate([q.x, q.y, q.z, q.w], [0.0, 0.0, 1.0]), cover_dot: c.cover_dot, gone: false }
            })
            .collect()
    }

    fn paths(&self, zone: &ZoneDef) -> Vec<MovePath> {
        let active = zone.paths.iter().filter(|p| self.prefab.active(p.node));
        active.map(|p| MovePath { place: self.prefab.place(p.node), looped: p.looped, points: p.points.clone() }).collect()
    }
}

/// port: AIInformationZone.Init — `areaBox` from the zone's transform.
#[crate::probe::hit]
fn area_box(chain: &[Local], b: Bounds) -> obb::Obb {
    let rotation = world_rotation(chain);
    let scale = lossy_scale(chain.iter().map(|l| (l.rotation, l.scale)), rotation);
    obb::Obb::new(world_position(chain), scale, rotation, obb::Bounds { center: vec(b.center), extents: vec(b.extents) })
}

fn zone(chain: &[Local], bounds: Bounds) -> Zone {
    let o = area_box(chain, bounds);
    let q = o.rotation;
    Zone { position: arr(world_position(chain)), center: arr(o.position), extents: arr(o.extents), rotation: [q.x, q.y, q.z, q.w], ..Zone::default() }
}

fn grid(placed: &Placed, live: &Live, (cell_size, points): &(i32, Vec<usize>), moves: &[MovePoint], covers: &[CoverPoint]) -> Grid {
    let all: Vec<V3> = points.iter().map(|&n| arr(world_position(&placed.chain(n)))).collect();
    let moves: Vec<(usize, V3)> = moves.iter().enumerate().map(|(i, m)| (i, m.pos)).collect();
    let covers: Vec<(usize, V3)> = covers.iter().enumerate().map(|(i, c)| (i, c.pos)).collect();
    Grid::init(*cell_size,arr(world_position(&live.chain)), live.bounds, &all, &moves, &covers)
}

fn posed(placed: &Placed, live: &Live) -> Zone {
    let same = |c: Chain| c;
    let mut z = zone(&live.chain, live.bounds);
    z.source = Some((placed.record, placed.prefab.nodes[live.def.node].name.clone()));
    z.virtual_ = live.def.virtual_;
    z.move_points = placed.moves(same, live.def);
    z.cover_points = placed.covers(same, live.def);
    z.paths = placed.paths(live.def);
    z.grid = live.def.grid.as_ref().map(|g| grid(placed, live, g,&z.move_points, &z.cover_points));
    z
}

/// `SetParent(parent)` keeping the world pose: the local pose the transform stores under it.
fn reparent(chain: &[Local], parent: &[Local]) -> Local {
    let mut under = parent.to_vec();
    let position = inverse_transform_point(parent, world_position(chain));
    under.push(Local { position, rotation: Quat::IDENTITY, scale: Vec3::ONE });
    let rotation = local_for_world(&under, world_rotation(chain));
    Local { position, rotation, scale: Vec3::ONE }
}

/// port: AIInformationZone.EncapsulateBounds
#[crate::probe::hit]
fn encapsulate_bounds(zones: &[&Live]) -> Bounds {
    let mut result = Bounds { center: arr(world_position(&zones[0].chain)), extents: [0.0; 3] };
    for z in zones {
        let center = arr(vec(z.bounds.center) + world_position(&z.chain));
        let b = Bounds { center, extents: z.bounds.extents };
        result.encapsulate(b.min());
        result.encapsulate(b.max());
    }
    result
}

/// port: AIInformationZone.Merge
/// Over an entrance's zones into its new `AIZ`, then `SetParent(entrance)`.
#[crate::probe::hit]
fn merge(placed: &[Placed], zones: &[&Live], entrance: &[Local]) -> Zone {
    let position = world_position(entrance);
    let aiz = vec![Local { position, rotation: Quat::IDENTITY, scale: Vec3::ONE }];
    let mut bounds = encapsulate_bounds(zones);
    bounds.extents = arr(vec(bounds.extents) + MERGE_MARGIN);
    bounds.center = arr(vec(bounds.center) - position);
    let mut chain = entrance.to_vec();
    chain.push(reparent(&aiz, entrance));
    let at = |point: Chain| {
        let mut out = chain.clone();
        out.push(reparent(&point, &aiz));
        out
    };
    let mut z = zone(&chain, bounds);
    z.dungeon_wake = true;
    // a lab's entrance is a link of itself: its zone comes twice, AddMovePoint keeps each point once
    for (_, l) in zones.iter().enumerate().filter(|(i, l)| !zones[..*i].iter().any(|z| std::ptr::eq(*z, **l))) {
        z.move_points.extend(placed[l.placed].moves(at, l.def));
        z.cover_points.extend(placed[l.placed].covers(at, l.def));
    }
    z
}

/// A `DungeonBaseInfo` or `DungeonBaseLink` in Awake order.
struct Base {
    placed: usize,
    node: usize,
    chain: Chain,
}

fn bases(placed: &[Placed], nodes: impl Fn(&ZonePrefab) -> &[usize]) -> Vec<Base> {
    let each = |(i, p): (usize, &Placed)| -> Vec<Base> {
        let awake = nodes(p.prefab).iter().filter(|&&n| p.prefab.active(n));
        awake.map(|&n| Base { placed: i, node: n, chain: p.chain(n) }).collect()
    };
    placed.iter().enumerate().flat_map(each).collect()
}

/// `GetComponentInChildren<AIInformationZone>()`: the first active zone at or under the node.
fn zone_under(placed: &[Placed], live: &[Live], base: &Base) -> Option<usize> {
    let prefab = placed[base.placed].prefab;
    live.iter().position(|z| z.placed == base.placed && prefab.lineage(z.def.node).contains(&base.node))
}

/// port: DungeonBaseLink.Initialize — each link joins its closest entrance, in Awake order.
/// The entrances, each with its links.
#[crate::probe::hit]
fn joined(placed: &[Placed]) -> Vec<(Base, Vec<Base>)> {
    let (entrances, links) = (bases(placed, |p| &p.entrances), bases(placed, |p| &p.links));
    let closest = |link: &Base| {
        let at = world_position(&link.chain);
        let mut best = (None, f32::MAX);
        for (i, e) in entrances.iter().enumerate() {
            let d = distance_2d(world_position(&e.chain), at);
            if d < best.1 {
                best = (Some(i), d);
            }
        }
        best.0
    };
    let owners: Vec<Option<usize>> = links.iter().map(closest).collect();
    let mut out: Vec<(Base, Vec<Base>)> = entrances.into_iter().map(|e| (e, Vec::new())).collect();
    for (link, owner) in links.into_iter().zip(owners) {
        if let Some(i) = owner {
            out[i].1.push(link);
        }
    }
    out
}

/// Each underwater lab's structure (`DungeonBaseInfo`, then its `Links`): per GameObject its map record and the local
/// positions from below the record's root down to it.
pub fn labs(prefabs: &[PrefabData], monuments: &MonumentZones) -> Vec<Vec<(usize, Vec<Vec3>)>> {
    let placed = place(prefabs, monuments);
    let at = |b: &Base| {
        let p = &placed[b.placed];
        (p.record, p.prefab.lineage(b.node)[1..].iter().map(|&n| p.prefab.nodes[n].local.position).collect())
    };
    joined(&placed).iter().map(|(e, links)| std::iter::once(e).chain(links).map(at).collect()).collect()
}

/// port: GenerateDungeonBase.SetupAI — the merged zones; what they were merged from is destroyed.
#[crate::probe::hit]
fn setup_ai(placed: &[Placed], live: &mut [Live]) -> Vec<Zone> {
    let mut out = Vec::new();
    for (e, links) in &joined(placed) {
        let merged: Vec<usize> = std::iter::once(e).chain(links).filter_map(|b| zone_under(placed, live, b)).collect();
        if merged.is_empty() {
            continue;
        }
        let zones: Vec<&Live> = merged.iter().map(|&z| &live[z]).collect();
        out.push(merge(placed, &zones, &e.chain));
        merged.iter().for_each(|&z| live[z].merged = true);
    }
    out
}

/// A record's root transform as the world spawns it.
pub(crate) fn root(p: &PrefabData) -> Local {
    Local { position: v3(p.position.x, p.position.y, p.position.z), rotation: store(euler3(p.rotation.x, p.rotation.y, p.rotation.z)), scale: v3(p.scale.x, p.scale.y, p.scale.z) }
}

fn place<'a>(prefabs: &[PrefabData], monuments: &'a MonumentZones) -> Vec<Placed<'a>> {
    prefabs.iter().enumerate().filter_map(|(record, p)| Some(Placed { record, prefab: monuments.get(p.id)?, root: root(p) })).collect()
}

/// Every zone of the world in `AIInformationZone.zones` order; `labs`: SetupAI ran.
pub fn build(prefabs: &[PrefabData], monuments: &MonumentZones, labs: bool) -> Vec<Zone> {
    let placed = place(prefabs, monuments);
    let mut live = Vec::new();
    for (i, p) in placed.iter().enumerate() {
        for def in p.prefab.zones.iter().filter(|z| z.enabled && p.prefab.active(z.node)) {
            live.push(Live { chain: p.chain(def.node), bounds: Bounds { center: arr(def.center), extents: arr(def.extents) }, def, placed: i, merged: false });
        }
    }
    let merged = if labs { setup_ai(&placed, &mut live) } else { Vec::new() };
    live.iter().filter(|z| !z.merged).map(|z| posed(&placed[z.placed], z)).chain(merged).collect()
}
