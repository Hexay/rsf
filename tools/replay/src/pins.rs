//! What vanilla rolled with `UnityEngine.Random` in a life, for the server's `rsf.pins`
//! (rsf_server::gather::pins): bonus spots (ore hotspots, tree X markers) per owner in order, and
//! what each action on a node gave (`gives`).

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PlayerAttack;
use serde::Serialize;

use crate::plan::{Life, Plan};

#[derive(Debug, Serialize)]
pub struct Pin {
    pub node: u64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
}

/// A fireball vanilla spawned in the life (rsf_server::gather::pins `FirePin`).
#[derive(Debug, Serialize)]
pub struct Fire {
    pub pos: [f32; 3],
    pub rest_after: Option<f64>,
    pub rest: Option<[f32; 3]>,
    pub life: Option<f64>,
}

/// `FireBall.StationaryFlag` (`Reserved1`).
const STATIONARY: i32 = 0x80;

/// Each `FireBall` prefab vanilla spawned in the life, in spawn order: where it appeared, when its
/// first stationary snapshot came and where, and when it was destroyed — its rolls.
pub fn fireballs(plan: &Plan, life: &Life, names: &Names) -> Vec<Fire> {
    let mut out: Vec<(f64, u64, Fire)> = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.t >= life.finish_loading && p.t < life.end) {
        match (&p.packet, p.dir) {
            (Some(Packet::Entities(e)), Direction::ServerToClient) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else {
                    continue;
                };
                if !names.get(n.prefab_id).starts_with("assets/bundled/prefabs/fireball") {
                    continue;
                }
                let pos = [b.pos.x, b.pos.y, b.pos.z];
                match out.iter_mut().find(|(_, uid, _)| *uid == n.uid.0) {
                    None => out.push((p.t, n.uid.0, Fire { pos, rest_after: None, rest: None, life: None })),
                    Some((t0, _, f)) if f.rest.is_none() && b.flags & STATIONARY != 0 => {
                        f.rest_after = Some(p.t - *t0);
                        f.rest = Some(pos);
                    }
                    Some(_) => {}
                }
            }
            (Some(Packet::EntityDestroy(d)), Direction::ServerToClient) => {
                if let Some((t0, _, f)) = out.iter_mut().find(|(_, uid, f)| *uid == d.id && f.life.is_none()) {
                    f.life = Some(p.t - *t0);
                }
            }
            _ => {}
        }
    }
    out.into_iter().map(|(_, _, f)| f).collect()
}

/// Vanilla's `note.inv` (itemid, amount) in reply to one client action on `node`.
#[derive(Debug, Serialize)]
pub struct Give {
    pub node: u64,
    pub items: Vec<[i32; 2]>,
}

/// The node a client packet acts on: a PlayerAttack's `hitID`, a Pickup's target; `None` for
/// other actions (which end the previous one's window). Ticks are not actions.
fn action_node(p: &Packet, names: &Names) -> Option<Option<u64>> {
    match p {
        Packet::Tick(_) => None,
        Packet::RpcMessage(r) => Some(match names.get(r.name_id).as_str() {
            "playerattack" => NetReader::new(&r.args)
                .proto::<PlayerAttack>(Limits::rpc())
                .ok()
                .and_then(|a| a.attack)
                .map(|a| a.hit_id.0)
                .filter(|&h| h != 0),
            "pickup" => Some(r.entity),
            _ => None,
        }),
        _ => Some(None),
    }
}

/// `note.inv "itemid" "amount" …` → (itemid, amount).
fn note_inv(cmd: &str) -> Option<[i32; 2]> {
    let mut w = cmd.split_whitespace();
    if w.next()? != "note.inv" {
        return None;
    }
    let mut n = || w.next()?.trim_matches('"').parse().ok();
    Some([n()?, n()?])
}

/// Per client action on a node in the life, what vanilla gave (rsf_server::gather::pins `gives`):
/// the coin flips of that action, read back by the server.
pub fn gives(plan: &Plan, life: &Life, names: &Names) -> Vec<Give> {
    let mut out: Vec<Give> = Vec::new();
    let mut open = None;
    for p in plan.session.packets.iter().filter(|p| p.t >= life.finish_loading && p.t < life.end) {
        let Some(packet) = &p.packet else { continue };
        match p.dir {
            Direction::ClientToServer => {
                if let Some(node) = action_node(packet, names) {
                    open = node.map(|node| {
                        out.push(Give { node, items: Vec::new() });
                        out.len() - 1
                    });
                }
            }
            Direction::ServerToClient => {
                if let (Packet::ConsoleCommandS2C(c), Some(i)) = (packet, open)
                    && let Some(g) = note_inv(&c.0)
                {
                    out[i].items.push(g);
                }
            }
        }
    }
    out
}

/// Per client `itemcmd "consume"` in the life, in order, what vanilla gave (`note.inv` with a
/// positive amount): the `ItemModConsume` products it rolled (rsf_server::gather::pins `consumes`).
pub fn consumes(plan: &Plan, life: &Life, names: &Names) -> Vec<Vec<[i32; 2]>> {
    let mut out: Vec<Vec<[i32; 2]>> = Vec::new();
    let mut open = false;
    for p in plan.session.packets.iter().filter(|p| p.t >= life.finish_loading && p.t < life.end) {
        match (&p.packet, p.dir) {
            (Some(Packet::Tick(_)), _) => {}
            (Some(packet), Direction::ClientToServer) => {
                open = matches!(packet, Packet::RpcMessage(r)
                    if names.get(r.name_id) == "itemcmd" && r.args.get(12..) == Some(b"consume".as_slice()));
                if open {
                    out.push(Vec::new());
                }
            }
            (Some(Packet::ConsoleCommandS2C(c)), Direction::ServerToClient) if open => {
                if let (Some(g), Some(entry)) = (note_inv(&c.0).filter(|g| g[1] > 0), out.last_mut()) {
                    entry.push(g);
                }
            }
            _ => {}
        }
    }
    out
}

/// Each server projectile vanilla launched in the life (a prefab under `assets/prefabs/ammo/`,
/// e.g. a rocket), its first snapshot's rotation, in spawn order: the launch direction after
/// `AimConeUtil`'s draw.
pub fn launches(plan: &Plan, life: &Life, names: &Names) -> Vec<[f32; 3]> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.t >= life.finish_loading && p.t < life.end) {
        let (Some(Packet::Entities(e)), Direction::ServerToClient) = (&p.packet, p.dir) else {
            continue;
        };
        let Some(n) = &e.entity.base_networkable else { continue };
        if !names.get(n.prefab_id).starts_with("assets/prefabs/ammo/") || !seen.insert(n.uid.0) {
            continue;
        }
        if let Some(b) = e.entity.base_entity.as_deref() {
            out.push([b.rot.x, b.rot.y, b.rot.z]);
        }
    }
    out
}

/// An impact effect vanilla sent (rsf_server::gather::pins `LookupPin`).
#[derive(Debug, Serialize)]
pub struct Lookup {
    /// Seconds after the life's FinishLoading.
    pub at: f64,
    pub name: String,
}

/// Each impact particle and decal vanilla sent in the life, in order: its
/// `EffectDictionary.LookupEffect` roll of the variant.
pub fn lookups(plan: &Plan, life: &Life, names: &Names) -> Vec<Lookup> {
    let mut out = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.t >= life.finish_loading && p.t < life.end) {
        let (Some(Packet::Effect(e)), Direction::ServerToClient) = (&p.packet, p.dir) else {
            continue;
        };
        let name = names.get(e.0.pooledstringid);
        let fx = ["assets/bundled/prefabs/fx/decals/", "assets/bundled/prefabs/fx/impacts/"];
        if fx.iter().any(|f| name.starts_with(f)) {
            out.push(Lookup { at: p.t - life.finish_loading, name: name.to_string() });
        }
    }
    out
}

/// A runtime entity vanilla spawned and destroyed in the life (rsf_server::gather::stream_pins
/// `DespawnPin`).
#[derive(Debug, Serialize)]
pub struct Despawn {
    pub prefab: u32,
    pub pos: [f32; 3],
    pub at: f64,
    pub life: f64,
}

/// Each entity first seen in the life with a uid above every one seen before (a fresh spawn),
/// with its time to the last destroy that no later snapshot undid (leaving range is not death).
pub fn despawns(plan: &Plan, life: &Life) -> Vec<Despawn> {
    let mut max_uid = 0;
    let mut out: Vec<(Despawn, bool)> = Vec::new();
    let mut index: HashMap<u64, usize> = HashMap::new();
    for p in plan.session.packets.iter().filter(|p| p.t < life.end) {
        match (&p.packet, p.dir) {
            (Some(Packet::Entities(e)), Direction::ServerToClient) => {
                let Some(n) = &e.entity.base_networkable else { continue };
                let uid = n.uid.0;
                if let Some(&i) = index.get(&uid) {
                    out[i].1 = false;
                    continue;
                }
                if uid <= max_uid {
                    continue;
                }
                max_uid = uid;
                let Some(b) = e.entity.base_entity.as_deref().filter(|_| p.t >= life.finish_loading) else {
                    continue;
                };
                let at = p.t - life.finish_loading;
                let pos = [b.pos.x, b.pos.y, b.pos.z];
                index.insert(uid, out.len());
                out.push((Despawn { prefab: n.prefab_id, pos, at, life: 0.0 }, false));
            }
            (Some(Packet::EntityDestroy(d)), Direction::ServerToClient) => {
                if let Some(&i) = index.get(&d.id) {
                    let (x, dead) = &mut out[i];
                    x.life = p.t - life.finish_loading - x.at;
                    *dead = true;
                }
            }
            _ => {}
        }
    }
    out.into_iter().filter(|(_, dead)| *dead).map(|(d, _)| d).collect()
}

pub fn bonus_spots(plan: &Plan, life: &Life, names: &Names) -> Vec<Pin> {
    let mut seen = HashSet::new();
    let mut owner: HashMap<u64, u64> = HashMap::new();
    let mut node = 0;
    let mut out = Vec::new();
    for p in &plan.session.packets {
        match (&p.packet, p.dir) {
            (Some(Packet::RpcMessage(r)), Direction::ClientToServer)
                if names.get(r.name_id) == "playerattack" =>
            {
                let hit = NetReader::new(&r.args)
                    .proto::<PlayerAttack>(Limits::rpc())
                    .ok()
                    .and_then(|a| a.attack)
                    .map_or(0, |a| a.hit_id.0);
                if hit != 0 {
                    node = owner.get(&hit).copied().unwrap_or(hit);
                }
            }
            (Some(Packet::Entities(e)), Direction::ServerToClient) => {
                let Some(n) = &e.entity.base_networkable else { continue };
                let path = names.get(n.prefab_id);
                let bonus = path.contains("/orebonus/") || path.contains("/tree_marking");
                if !seen.insert(n.uid.0) || !bonus {
                    continue;
                }
                owner.insert(n.uid.0, node);
                if p.t < life.finish_loading || p.t >= life.end {
                    continue;
                }
                let b = e.entity.base_entity.as_deref();
                let v = |f: fn(&rsf_proto::generated::protobuf::BaseEntity) -> [f32; 3]| b.map_or([0.0; 3], f);
                out.push(Pin {
                    node,
                    pos: v(|b| [b.pos.x, b.pos.y, b.pos.z]),
                    rot: v(|b| [b.rot.x, b.rot.y, b.rot.z]),
                });
            }
            _ => {}
        }
    }
    out
}
