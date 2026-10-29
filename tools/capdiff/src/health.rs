//! `capdiff health <capture> [--origin UNIX]`: every player's health / `PlayerFlags` / lifestate
//! as its snapshots change, with the damage and death RPCs on players between them, over the
//! whole capture (every line once). Times are seconds from `--origin` (a replay report's
//! `window.origin` or `ours_origin`), else from the first line.

use std::collections::HashMap;

use rsf_net::tap::Record;
use rsf_net::{Direction, NetReader, Packet};

use crate::names::Names;

const RPCS: &[&str] = &[
    "directionaldamage",
    "client_getwoundedinformation",
    "ondied",
    "onrespawninformation",
    "startloading",
    "forcepositionto",
    "client_onrepairfailed",
];

pub fn print(recs: &[Record], names: &Names, origin: Option<f64>) {
    let t0 = origin.unwrap_or_else(|| recs.first().map_or(0.0, |r| r.t));
    let mut last: HashMap<u64, (i32, i32, i32)> = HashMap::new();
    let mut owner: HashMap<u64, u64> = HashMap::new();
    for r in recs {
        let dir = if r.dir == "in" { Direction::ClientToServer } else { Direction::ServerToClient };
        let t = r.t - t0;
        match Packet::decode(dir, &r.raw).ok() {
            Some(Packet::Entities(e)) if dir == Direction::ServerToClient => {
                let (Some(bp), Some(n)) = (e.entity.base_player.as_ref(), e.entity.base_networkable.as_ref()) else {
                    continue;
                };
                owner.insert(n.uid.0, bp.userid);
                let c = e.entity.base_combat.as_ref();
                let health = c.map_or(0.0, |c| c.health);
                let state = (health.to_bits() as i32, bp.player_flags, c.map_or(-1, |c| c.state));
                if last.insert(bp.userid, state) != Some(state) {
                    let pos = e.entity.base_entity.as_ref().map_or([0.0; 3], |b| [b.pos.x, b.pos.y, b.pos.z]);
                    println!(
                        "{t:9.3} {:>3} snap  hp {health:7.3} flags {:#06x} life {} pos [{:.1} {:.1} {:.1}] to conn {}",
                        bp.userid % 1000,
                        bp.player_flags,
                        state.2,
                        pos[0],
                        pos[1],
                        pos[2],
                        r.conn % 100_000
                    );
                }
            }
            Some(Packet::RpcMessage(m)) => {
                let name = names.get(m.name_id);
                if !RPCS.contains(&name.as_str()) {
                    continue;
                }
                let who = owner.get(&m.entity).map_or(-1, |u| (u % 1000) as i64);
                let arg = match name.as_str() {
                    "directionaldamage" => {
                        let mut rd = NetReader::new(&m.args);
                        let (p, ty, amt) = (rd.vector3().ok(), rd.i32().ok(), rd.i32().ok());
                        format!("from {p:?} type {ty:?} amount {amt:?}")
                    }
                    _ => String::new(),
                };
                let d = if dir == Direction::ClientToServer { "in " } else { "out" };
                println!("{t:9.3} {who:>3} {d} {name} {arg} conn {}", r.conn % 100_000);
            }
            _ => {}
        }
    }
}
