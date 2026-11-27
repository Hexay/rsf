//! The bonus games standing when a window opens (pins `standing`, rsf_server::gather::standing):
//! ore hotspots and tree X markers its members' clients saw before it (vanilla never saves them),
//! each with its node, and per node the bonus state the client could see: an ore's kill streak
//! (`PlayBonusLevelSound`), a tree's `HotspotHit` level, its last hit, pending `StopBonusGame`
//! and bird cycle. Hits count when vanilla answered them with an effect on the node (a rejected
//! attack never reached `OnAttacked`). Times are on the pins' clock (negative: before the window).

use std::collections::{BTreeMap, HashMap};

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PlayerAttack;
use serde::Serialize;

use crate::group::Group;

/// `TreeEntity`: a hit more than this after the last starts a new game (`StopBonusGame` in 60 s).
const GAME_GAP: f64 = 5.0;
const GAME_LENGTH: f64 = 60.0;
const BIRD_PERIOD: f64 = 90.0;
/// An effect on the node this soon after an attack means vanilla processed it.
const ANSWER: f64 = 0.5;

#[derive(Debug, Serialize)]
struct Spot {
    uid: u64,
    node: u64,
    prefab: u32,
    pos: [f32; 3],
    rot: [f32; 3],
}

#[derive(Debug, Default, Serialize)]
struct Node {
    node: u64,
    ore_killed: i32,
    tree_bonus: i32,
    last_hit: Option<f64>,
    stop_at: Option<f64>,
    birds: u32,
    next_birds: Option<f64>,
    #[serde(skip)]
    sound_at: Option<f64>,
}

impl Node {
    /// One processed hit at `t` (pins' clock): the tree's game and birds (`TreeEntity.OnAttacked`).
    fn hit(&mut self, t: f64) {
        if self.stop_at.is_some_and(|s| t >= s) {
            self.stop_at = None;
            self.last_hit = None;
            self.tree_bonus = 0;
        }
        if self.next_birds.is_none_or(|n| t >= n) {
            self.birds += 1;
            self.next_birds = Some(t + BIRD_PERIOD);
        }
        if self.last_hit.is_none_or(|l| t - l > GAME_GAP) {
            self.stop_at = Some(t + GAME_LENGTH);
        }
        self.last_hit = Some(t);
        // OreResourceEntity: a hit off the hotspot ends the streak; `PlayBonusLevelSound` sets it
        if self.sound_at.is_none_or(|s| s < t) {
            self.ore_killed = 0;
        }
    }
}

fn i32_at(args: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(args.get(at..at + 4)?.try_into().ok()?))
}

/// `pins["standing"]`: `{spots, nodes}` from the preconnected members' pre-window streams.
pub fn pins(g: &Group, names: &Names) -> serde_json::Value {
    let origin = g.origin();
    let mut spots: BTreeMap<u64, (Spot, bool)> = BTreeMap::new();
    let mut nodes: HashMap<u64, Node> = HashMap::new();
    for m in g.members.iter().filter(|m| m.preconnected) {
        let s = &m.plan.session;
        let mut owner: HashMap<u64, u64> = HashMap::new();
        let mut last_node = 0;
        let mut pending: Option<(u64, f64)> = None;
        for p in s.packets.iter().take_while(|p| s.start + p.t < origin) {
            let t = s.start + p.t - origin;
            match (p.packet(), p.dir) {
                (Some(Packet::RpcMessage(r)), Direction::ClientToServer) if names.get(r.name_id) == "playerattack" => {
                    let hit = NetReader::new(&r.args).proto::<PlayerAttack>(Limits::rpc()).ok().and_then(|a| a.attack).map_or(0, |a| a.hit_id.0);
                    if hit != 0 {
                        last_node = owner.get(&hit).copied().unwrap_or(hit);
                        pending = Some((last_node, t));
                    }
                }
                (Some(Packet::Effect(e)), Direction::ServerToClient) => {
                    if let Some((n, at)) = pending.filter(|&(n, at)| e.0.entity.0 == n && t - at <= ANSWER) {
                        nodes.entry(n).or_insert_with(|| Node { node: n, ..Node::default() }).hit(at);
                        pending = None;
                    }
                }
                (Some(Packet::RpcMessage(r)), Direction::ServerToClient) => match names.get(r.name_id).as_str() {
                    "playbonuslevelsound" => {
                        let n = nodes.entry(r.entity).or_insert_with(|| Node { node: r.entity, ..Node::default() });
                        n.ore_killed = i32_at(&r.args, 0).unwrap_or(0);
                        n.sound_at = Some(t);
                    }
                    "hotspothit" => {
                        let n = nodes.entry(r.entity).or_insert_with(|| Node { node: r.entity, ..Node::default() });
                        n.tree_bonus = i32_at(&r.args, 24).map_or(0, |l| l + 1);
                    }
                    _ => {}
                },
                (Some(Packet::Entities(e)), Direction::ServerToClient) => {
                    let Some(n) = &e.entity.base_networkable else { continue };
                    let path = names.get(n.prefab_id);
                    if !(path.contains("/orebonus/") || path.contains("/tree_marking")) || spots.contains_key(&n.uid.0) {
                        continue;
                    }
                    owner.insert(n.uid.0, last_node);
                    let b = e.entity.base_entity.as_deref();
                    let v = |f: fn(&rsf_proto::generated::protobuf::BaseEntity) -> [f32; 3]| b.map_or([0.0; 3], f);
                    let spot = Spot { uid: n.uid.0, node: last_node, prefab: n.prefab_id, pos: v(|b| [b.pos.x, b.pos.y, b.pos.z]), rot: v(|b| [b.rot.x, b.rot.y, b.rot.z]) };
                    spots.insert(n.uid.0, (spot, true));
                }
                (Some(Packet::EntityDestroy(d)), Direction::ServerToClient) => {
                    if let Some(s) = spots.get_mut(&d.id) {
                        s.1 = false;
                    }
                }
                _ => {}
            }
        }
    }
    let mut nodes: Vec<Node> = nodes.into_values().collect();
    for n in &mut nodes {
        // a game that stopped before the window took its marker and level with it
        if n.stop_at.is_some_and(|s| s <= 0.0) {
            n.stop_at = None;
            n.tree_bonus = 0;
            n.last_hit = None;
        }
    }
    nodes.sort_by_key(|n| n.node);
    let spots: Vec<Spot> = spots.into_values().filter(|(s, alive)| *alive && s.node != 0).map(|(s, _)| s).collect();
    serde_json::json!({ "spots": spots, "nodes": nodes })
}
