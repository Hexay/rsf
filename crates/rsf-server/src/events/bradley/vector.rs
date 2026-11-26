//! The vector harness's view of a Bradley (crate::vector): `currentPath` by vanilla name, the
//! invokers of ports that take the `Bradley`, and its plain classes. `BradleyAPC.TargetInfo` is a
//! pooled plain class with no host to locate it from, so its vectors carry it by value (the `this`
//! node's fields) and [`Target`] decodes from them (docs/net/PROBES.md § Vectors, component nodes).
//! Path nodes are recorded by position ([`path_nodes`]).

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Vec3;

use super::path::{AStarNode, Node, RuntimePath};
use super::{Bradley, Target};
use crate::probe::{V, inventory};
use crate::vector::{Cx, FromProbe, FromValue, Json, Vector, path_nodes};

/// `movement::has_path` on `this`'s `Bradley`.
pub fn has_path(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let r = super::movement::has_path(world.get::<Bradley>(e).ok_or("no Bradley")?);
    Ok(crate::vector::ret_json(world, Some(V::Bool(r))))
}

/// `initialize` on `this`'s `Bradley` at its current pose.
pub fn initialize(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let mut b = world.get::<Bradley>(e).ok_or("no Bradley")?.clone();
    b.pos = crate::entity::bounds::position(world, e).unwrap_or(b.pos);
    super::initialize(world, e, &mut b);
    world.entity_mut(e).insert(b);
    Ok(crate::vector::ret_json(world, None))
}

fn vec_json(p: Vec3) -> V {
    V::Floats(vec![p.x, p.y, p.z])
}

fn set_vec(w: &mut World, e: Entity, v: &Json, f: fn(&mut Bradley) -> &mut Vec3) -> Result<(), String> {
    let p = Vec3::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    *f(w.get_mut::<Bradley>(e).ok_or("no Bradley")?.into_inner()) = p;
    Ok(())
}

inventory::submit! {
    crate::watch::Field {
        path: "destination",
        read: |w, e| w.get::<Bradley>(e).map(|b| vec_json(b.destination)),
        set: Some(|w, e, v| set_vec(w, e, v, |b| &mut b.destination)),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "finalDestination",
        read: |w, e| w.get::<Bradley>(e).map(|b| vec_json(b.final_destination)),
        set: Some(|w, e, v| set_vec(w, e, v, |b| &mut b.final_destination)),
    }
}

fn path_json(b: &Bradley) -> V {
    V::Json(Json::Array(b.path.iter().map(|p| V::Floats(vec![p.x, p.y, p.z]).json()).collect()))
}

fn set_path(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    let pts = v.as_array().ok_or("not a list")?;
    let path = pts.iter().map(|p| Vec3::from_value(p).ok_or_else(|| format!("can't decode {p}"))).collect::<Result<_, _>>()?;
    w.get_mut::<Bradley>(e).ok_or("no Bradley")?.path = path;
    Ok(())
}

inventory::submit! {
    crate::watch::Field { path: "currentPath", read: |w, e| w.get::<Bradley>(e).map(path_json), set: Some(set_path) }
}

inventory::submit! {
    crate::watch::Static { path: "BradleyAPC.sightUpdateRate", read: |_| V::F32(super::targets::SIGHT_UPDATE_RATE), set: None }
}

/// Fields the probe did not record are ones the fn's closure never reads (its packet): they get
/// placeholders.
impl FromProbe for Target {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        let n = cx.this_node().ok_or("this: no TargetInfo node")?;
        fn get<T: FromValue>(n: &rsf_vectors::Node, k: &str, unread: T) -> Result<T, String> {
            n.v.get(k).map_or(Ok(unread), |x| T::from_value(x).ok_or_else(|| format!("this.{k}: {x}")))
        }
        let entity = match n.v.get("entity").and_then(|x| x.as_u64()) {
            Some(id) => cx.world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied().ok_or_else(|| format!("net id {id} not built"))?,
            // a recorded null is a destroyed target: ours keeps its dead id, which no live entity has
            None => Entity::PLACEHOLDER,
        };
        Ok(Target {
            entity,
            last_seen_time: get(n, "lastSeenTime", 0.0)?,
            last_seen_position: get(n, "lastSeenPosition", Vec3::ZERO)?,
            damage: get(n, "damageReceivedFrom", 0.0)?,
        })
    }
}

/// A static AStar fn's path (`AStarPath.Heuristic`): its recorded path nodes, unlinked, so a node
/// arg's index ([`path_nodes`]) is that node. A Bradley's own patrol path is not rebuilt.
impl FromProbe for RuntimePath {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        if cx.v.ent.is_some() {
            return Err(format!("arg {name}: a Bradley's patrol path is not rebuilt"));
        }
        let nodes = path_nodes(cx.v).into_iter().map(|pos| Node { pos, ..Default::default() }).collect();
        Ok(RuntimePath { nodes, ..Default::default() })
    }
}

/// An `AStarNode` arg (`{g,h,pos,parent}`) or by-value `this` (`G`, `H`, `Node`). `parent` indexes
/// an arena the vector has no copy of: `None`; an unrecorded `Node` (unread) is node 0.
impl FromProbe for AStarNode {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        let (g, h, pos) = match cx.v.args.get(name) {
            Some(a) => (a.get("g"), a.get("h"), a.get("pos")),
            None => {
                let n = cx.this_node().ok_or_else(|| format!("arg {name} not recorded"))?;
                (n.v.get("G"), n.v.get("H"), n.v.get("Node").and_then(|n| n.get("pos")))
            }
        };
        let f = |x: Option<&Json>, k: &str| x.and_then(f32::from_value).ok_or_else(|| format!("arg {name}.{k}: {x:?}"));
        let node = match pos.map(|p| Vec3::from_value(p).ok_or_else(|| format!("arg {name}.pos: {p}"))).transpose()? {
            Some(p) => path_nodes(cx.v).iter().position(|&n| n == p).ok_or_else(|| format!("arg {name}.pos: not a path node"))?,
            None => 0,
        };
        Ok(AStarNode { g: f(g, "g")?, h: f(h, "h")?, parent: None, node })
    }
}

/// `TargetInfo.IsVisible`'s invoker: `now` is `Time.time`.
pub fn is_visible(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let t = Target::from_probe(&mut Cx::new(world, v), "this")?;
    let now = crate::determinism::start::time(world);
    Ok(Some(Json::Bool(super::targets::is_visible(&t, now))))
}
