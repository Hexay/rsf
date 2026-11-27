//! Vanilla's fireballs in a life (rsf_server::gather::pins `FirePin`): where each appeared, its
//! first stationary `Think` and where it lay, and when it went out — its rolls.

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::plan::{Life, Plan};

#[derive(Debug, Serialize)]
pub struct Fire {
    pub uid: u64,
    pub pos: [f32; 3],
    pub rest_after: Option<f64>,
    pub rest: Option<[f32; 3]>,
    pub life: Option<f64>,
}

/// `FireBall.StationaryFlag` (`Reserved1`).
const STATIONARY: i32 = 0x80;
/// A flag change goes out with the next network update, up to one Network run later.
const SNAPSHOT_LAG: f64 = 0.0625;
/// How far a damage tick may lie off its `InvokeRepeating` grid (the server's frame).
const JITTER: f64 = 0.005;

/// Every `FireBall` prefab: the bundled ones, napalm, the flamethrower's, the flame turret's and
/// the Bradley's oil fires.
pub fn is_fireball(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.contains("fireball") || name == "napalm.prefab"
}

/// The first stationary `Think`: the stationary snapshot trails it, but the `Think` that set the
/// flag also heated what lay around — a `Client_SetJustAttacked` in the snapshot's lag window
/// that repeats on a fixed period (the tick rate) is it. `None` without such a series.
pub fn first_think(snapshot: f64, hits: &[f64]) -> Option<f64> {
    let on_grid = |t: f64| hits.iter().any(|&h| (h - t).abs() <= JITTER);
    let score = |c: f64, p: f64| (1..=5).filter(|&k| on_grid(c + p * f64::from(k))).count();
    hits.iter()
        .filter(|&&c| c > snapshot - SNAPSHOT_LAG && c <= snapshot)
        .filter_map(|&c| {
            let best = hits
                .iter()
                .map(|&h| h - c)
                .filter(|p| (0.1..=1.0).contains(p))
                .map(|p| score(c, p))
                .max()?;
            (best >= 3).then_some(c)
        })
        .next()
}

/// Each `FireBall` prefab vanilla spawned in the life, in spawn order.
pub fn fireballs(plan: &Plan, life: &Life, names: &Names) -> Vec<Fire> {
    let in_life = || plan.session.packets.iter().filter(|p| p.t >= life.finish_loading && p.t < life.end);
    let hits: Vec<f64> = in_life()
        .filter(|p| p.dir == Direction::ServerToClient)
        .filter(|p| matches!(p.packet(), Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "client_setjustattacked"))
        .map(|p| p.t)
        .collect();
    let mut out: Vec<(f64, u64, Fire)> = Vec::new();
    let mut last_action = f64::NEG_INFINITY;
    for p in in_life() {
        match (p.packet(), p.dir) {
            (Some(Packet::RpcMessage(_)), Direction::ClientToServer) => last_action = p.t,
            (Some(Packet::Entities(e)), Direction::ServerToClient) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else {
                    continue;
                };
                if !is_fireball(&names.get(n.prefab_id)) {
                    continue;
                }
                let pos = [b.pos.x, b.pos.y, b.pos.z];
                match out.iter_mut().find(|(_, uid, _)| *uid == n.uid.0) {
                    None => {
                        // Spawned in the impact's frame; its snapshot trails it.
                        let born = if p.t - last_action <= SNAPSHOT_LAG { last_action } else { p.t };
                        out.push((born, n.uid.0, Fire { uid: n.uid.0, pos, rest_after: None, rest: None, life: None }));
                    }
                    Some((t0, _, f)) if f.rest.is_none() && b.flags & STATIONARY != 0 => {
                        let think = first_think(p.t, &hits).unwrap_or(p.t);
                        f.rest_after = Some(think - *t0);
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

#[cfg(test)]
mod tests {
    use super::first_think;

    #[test]
    fn the_first_think_is_the_periodic_hit_before_the_snapshot() {
        // A bullet's hit at 9.99, the fireball's ticks from 10.0 every 0.3, its snapshot at 10.04.
        let hits = [9.99, 10.0, 10.3, 10.6012, 10.9, 11.2, 12.0];
        assert_eq!(first_think(10.04, &hits), Some(10.0));
        assert_eq!(first_think(10.04, &[9.99, 12.0]), None);
    }
}
