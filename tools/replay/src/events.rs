//! A session's server→client traffic as comparable events: RPCs (minus per-frame noise),
//! note.inv toasts, effects, entity spawns/updates/destroys (with the prefab when its spawn was
//! seen), each with the entity it concerns.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use capdiff::session::Session;
use rsf_net::{Direction, Packet};
use rsf_proto::generated::protobuf::{PlayerInventory, UpdateItemContainer};
use rsf_proto::{Limits, Message};

/// Per-frame or ambient RPCs that say nothing about a client action.
pub const NOISE: &[&str] = &[
    "onmodelstate",
    "updatemetabolism",
    "cl_playmontagedelayed",
    "client_receivetrees",
    "updaterichpresencestate",
];

/// Spawns farther than this from the own player are streaming or populations, not responses.
pub const NEAR_SPAWN: f32 = 12.0;

/// `DroppedItem`'s prefab: only a fresh item's first `NetworkPositionTick` position counts (that
/// it is networked as it falls); the rest, and every position of an item already lying there
/// (streamed in on a join or group enter, or restored from a save), follow rigid-body tumbling,
/// jitter, wakes and pile-ups no sphere reproduces (docs/server/METABOLISM.md § Dropped items).
const DROPPED_ITEM: &str = "generic_world";
/// A fresh item's `InitializeItem` sends `UpdateItem` 0.1 s after its spawn (`DoItemNetworking`);
/// a streamed-in or loaded one gets none.
const FRESH_UPDATE: f64 = 0.5;

/// The dropped items this session saw created: an `UpdateItem` within `FRESH_UPDATE` of the
/// first snapshot.
fn fresh_items(s: &Session, names: &Names) -> HashSet<u64> {
    let mut spawned: HashMap<u64, f64> = HashMap::new();
    let mut fresh = HashSet::new();
    for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        match p.packet(){
            Some(Packet::Entities(e)) => {
                if let Some(n) = &e.entity.base_networkable {
                    spawned.entry(n.uid.0).or_insert(p.t);
                }
            }
            Some(Packet::RpcMessage(r))
                if spawned.get(&r.entity).is_some_and(|&t| p.t - t <= FRESH_UPDATE)
                    && names.get(r.name_id) == "updateitem" =>
            {
                fresh.insert(r.entity);
            }
            _ => {}
        }
    }
    fresh
}

#[derive(Debug, Clone)]
pub struct Event {
    pub t: f64,
    pub kind: String,
    pub entity: u64,
    /// For spawns: metres from the own player.
    pub dist: f32,
}

pub struct Events {
    pub events: Vec<Event>,
    /// Every held entity of the own player's items.
    pub held: HashSet<u64>,
    pub own: Option<u64>,
}

pub fn short(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".prefab").unwrap_or(file)
}

fn held_of(inv: &PlayerInventory, held: &mut HashSet<u64>) {
    for c in [&inv.inv_main, &inv.inv_belt, &inv.inv_wear].into_iter().flatten() {
        held.extend(c.contents.iter().map(|i| i.held_entity.0).filter(|&h| h != 0));
    }
}

/// An entity's last position (local when parented) and parent.
type Placed = ([f32; 3], Option<u64>);

/// The position of the entity's root: a parented spawn is as near as what carries it. `None`
/// when a parent was never seen (counted as near, as before roots were followed).
fn root_pos(placed: &HashMap<u64, Placed>, id: u64) -> Option<[f32; 3]> {
    let mut at = *placed.get(&id)?;
    for _ in 0..16 {
        match at.1 {
            None => return Some(at.0),
            Some(parent) => at = *placed.get(&parent)?,
        }
    }
    None
}

/// `a`'s keys left after taking out one of `b`'s per match (what `a` has that `b` lacks).
pub fn multiset_diff(a: &[String], b: &[String]) -> Vec<String> {
    let mut rest = b.to_vec();
    a.iter()
        .filter(|k| match rest.iter().position(|r| r == *k) {
            Some(i) => {
                rest.swap_remove(i);
                false
            }
            None => true,
        })
        .cloned()
        .collect()
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn collect(s: &Session, names: &Names) -> Events {
    let own = s.own_id;
    let mut seen = HashSet::new();
    let mut prefab_of: HashMap<u64, String> = HashMap::new();
    let mut held = HashSet::new();
    let mut events = Vec::new();
    let mut own_pos = [0.0f32; 3];
    let mut moving = HashSet::new();
    let mut placed: HashMap<u64, Placed> = HashMap::new();
    // Spawns (event index, entity) whose root has not been seen yet.
    let mut unrooted: Vec<(usize, u64)> = Vec::new();
    let fresh = fresh_items(s, names);
    for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let mut ev = |kind: String, entity: u64| events.push(Event { t: p.t, kind, entity, dist: 0.0 });
        if let Some(Packet::EntityPosition(e)) = p.packet()
            && let Some(at) = placed.get_mut(&e.id)
        {
            at.0 = [e.position.x, e.position.y, e.position.z];
        }
        match p.packet(){
            Some(Packet::EntityPosition(e)) if Some(e.id) == own => {
                own_pos = [e.position.x, e.position.y, e.position.z];
            }
            Some(Packet::EntityPosition(e))
                if prefab_of.get(&e.id).is_some_and(|p| p == DROPPED_ITEM) && moving.insert(e.id) =>
            {
                if fresh.contains(&e.id) {
                    ev(format!("position {DROPPED_ITEM}"), e.id);
                }
            }
            Some(Packet::Entities(e)) => {
                let Some(n) = &e.entity.base_networkable else { continue };
                let id = n.uid.0;
                let pos = e.entity.base_entity.as_ref().map_or([0.0; 3], |b| [b.pos.x, b.pos.y, b.pos.z]);
                if Some(id) == own {
                    own_pos = pos;
                    if let Some(inv) = e.entity.base_player.as_ref().and_then(|b| b.inventory.as_ref()) {
                        held_of(inv, &mut held);
                    }
                }
                let parent = e.entity.parent.as_ref().map(|p| p.uid.0).filter(|&u| u != 0);
                placed.insert(id, (pos, parent));
                let me = own.and_then(|o| root_pos(&placed, o)).unwrap_or(own_pos);
                // Gotcha: vanilla may send a child (a crate's marker) just before its parent.
                unrooted.retain(|&(i, child)| match root_pos(&placed, child) {
                    Some(r) => {
                        events[i].dist = dist(r, me);
                        false
                    }
                    None => true,
                });
                if seen.insert(id) {
                    let prefab = short(&names.get(n.prefab_id)).to_owned();
                    prefab_of.insert(id, prefab.clone());
                    let root = root_pos(&placed, id);
                    if root.is_none() {
                        unrooted.push((events.len(), id));
                    }
                    events.push(Event {
                        t: p.t,
                        kind: format!("spawn {prefab}"),
                        entity: id,
                        dist: root.map_or(0.0, |r| dist(r, me)),
                    });
                } else if Some(id) != own {
                    events.push(Event { t: p.t, kind: "update".into(), entity: id, dist: 0.0 });
                }
            }
            Some(Packet::EntityDestroy(d)) => {
                seen.remove(&d.id);
                let kind = prefab_of.get(&d.id).map_or("destroy".into(), |p| format!("destroy {p}"));
                ev(kind, d.id);
            }
            Some(Packet::RpcMessage(r)) => {
                let name = names.get(r.name_id);
                if name == "updateditemcontainer"
                    && let Ok(u) = UpdateItemContainer::decode(&r.args, Limits::NONE)
                {
                    for c in &u.container {
                        held.extend(c.contents.iter().map(|i| i.held_entity.0).filter(|&h| h != 0));
                    }
                }
                if !NOISE.contains(&name.as_str()) {
                    ev(format!("rpc {name}"), r.entity);
                }
            }
            Some(Packet::ConsoleCommandS2C(c)) => {
                let mut w = c.0.split_whitespace();
                let cmd = w.next().unwrap_or("");
                if cmd == "note.inv" {
                    let rest: Vec<&str> = w.take(2).collect();
                    ev(format!("note.inv {}", rest.join(" ")), 0);
                } else {
                    ev(format!("console {cmd}"), 0);
                }
            }
            Some(Packet::Effect(e)) => {
                ev(format!("effect {}", short(&names.get(e.0.pooledstringid))), e.0.entity.0);
            }
            // A relayed voice packet, keyed by its size and speaker.
            Some(Packet::VoiceDataS2C(v)) => ev(format!("voice {}", v.data.len()), v.entity),
            _ => {}
        }
    }
    Events { events, held, own }
}

impl Events {
    pub fn role(&self, id: u64, target: Option<u64>) -> &'static str {
        match id {
            0 => "-",
            _ if Some(id) == self.own => "own",
            _ if Some(id) == target => "target",
            _ if self.held.contains(&id) => "held",
            _ => "other",
        }
    }

    /// Keys of the events in `[from, to)`: entity updates only for the target (`update(target)`).
    pub fn keys(&self, from: f64, to: f64, target: Option<u64>) -> Vec<String> {
        let mut k: Vec<String> = self.timed(from, to, target).into_iter().map(|(_, k)| k).collect();
        k.sort();
        k
    }

    /// [`keys`](Self::keys) in send order with their times (seconds after `from`).
    pub fn timed(&self, from: f64, to: f64, target: Option<u64>) -> Vec<(f64, String)> {
        self.window(from, to).filter_map(|e| Some((e.t - from, self.key(e, target)?))).collect()
    }

    /// The first event in `[from, to)` whose key is `key`.
    pub fn find(&self, from: f64, to: f64, target: Option<u64>, key: &str) -> Option<&Event> {
        self.window(from, to).find(|e| self.key(e, target).as_deref() == Some(key))
    }

    /// The short prefab of `id` when its spawn was seen.
    pub fn prefab(&self, id: u64) -> Option<&str> {
        self.events.iter().filter(|e| e.entity == id).find_map(|e| e.kind.strip_prefix("spawn "))
    }

    fn window(&self, from: f64, to: f64) -> impl Iterator<Item = &Event> {
        self.events.iter().filter(move |e| e.t >= from && e.t < to && e.dist <= NEAR_SPAWN)
    }

    pub fn key(&self, e: &Event, target: Option<u64>) -> Option<String> {
        let role = self.role(e.entity, target);
        Some(match e.kind.as_str() {
            "update" if role != "target" => return None,
            k if k.starts_with("spawn ") || k.starts_with("note.inv") || k.starts_with("console") => e.kind.clone(),
            _ => format!("{}({role})", e.kind),
        })
    }

    /// `(t, kind)` of own ForcePosition* RPCs.
    pub fn forces(&self) -> Vec<f64> {
        self.events
            .iter()
            .filter(|e| e.kind.starts_with("rpc forceposition") && Some(e.entity) == self.own)
            .map(|e| e.t)
            .collect()
    }

    pub fn notes(&self) -> Vec<(f64, String)> {
        self.events
            .iter()
            .filter(|e| e.kind.starts_with("note.inv"))
            .map(|e| (e.t, e.kind.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_child_is_as_far_as_its_root() {
        let placed = [(1, ([100.0, 0.0, 0.0], None)), (2, ([0.0, 1.0, 0.0], Some(1))), (3, ([0.0; 3], Some(9)))].into();
        assert_eq!(super::root_pos(&placed, 2), Some([100.0, 0.0, 0.0]));
        assert_eq!(super::root_pos(&placed, 3), None);
    }
}
