//! rsf.pins `saved_fireballs` and `fireball_spreads` (rsf_server::weapons::fire_pins): the
//! fireballs a window's save holds — one `Think` of each, read off the `Client_SetJustAttacked`
//! grid of what burned beside it, and its `Extinguish` — and the fireballs vanilla's fireballs
//! spread, with where they came to rest.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::fire::{first_think, is_fireball};
use crate::plan::{Life, Plan};

/// Every `spreadSubEntity` is one of these; the other fireballs only burn (and are pinned when saved).
const SPREAD_CHILDREN: &str = "assets/bundled/prefabs/fireball";
/// `FireBall.StationaryFlag` (`Reserved1`).
const STATIONARY: i32 = 0x80;
/// How far a burning entity's root may lie from a fireball it took heat from (radius 1 around a
/// point 0.75 up, plus the victim's own bounds).
const REACH: f32 = 2.0;
/// A damage tick lies on its `InvokeRepeating` grid within the server's frame.
const JITTER: f64 = 0.005;
/// `tickRate` of the bundled fireballs (fireball_small: 0.3).
const PERIODS: [f64; 2] = [0.5, 0.3];
/// A spread child appears 0.25 m above its parent, `lifeTime × 0.3..0.5` (≥ 9 s) after its birth.
const SPREAD_UP: f32 = 0.25;
const SPREAD_MATCH: f32 = 0.35;
const SPREAD_MIN_AGE: f64 = 1.0;

#[derive(Debug, Serialize)]
pub struct SavedFire {
    pub uid: u64,
    pub think: Option<f64>,
    pub die: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct FireSpread {
    pub uid: u64,
    pub at: f64,
    pub prefab: u32,
    pub pos: [f32; 3],
    pub rest_after: Option<f64>,
    pub rest: Option<[f32; 3]>,
    pub life: Option<f64>,
}

struct Fire {
    /// Where it was last seen: a spread child appears above its parent's rest, not its spawn.
    pos: [f32; 3],
    born: f64,
    die: Option<f64>,
    saved: bool,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The window's fireballs (pins'-clock times) and the heat hits on what lay beside each.
struct Stream {
    fires: HashMap<u64, Fire>,
    order: Vec<u64>,
    /// (t, fireballs within reach of the victim then).
    hits: Vec<(f64, Vec<u64>)>,
    spreads: Vec<FireSpread>,
}

fn read(plan: &Plan, life: &Life, names: &Names, saved: &HashSet<u64>) -> Stream {
    let fl = life.finish_loading;
    let packets = || plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t < life.end);
    let all_hits: Vec<f64> = packets()
        .filter(|p| matches!(p.packet(), Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "client_setjustattacked"))
        .map(|p| p.t)
        .collect();
    let mut s = Stream { fires: HashMap::new(), order: Vec::new(), hits: Vec::new(), spreads: Vec::new() };
    let mut pos: HashMap<u64, [f32; 3]> = HashMap::new();
    let mut spread_of: HashMap<u64, usize> = HashMap::new();
    for p in packets() {
        let t = p.t - fl;
        match p.packet(){
            Some(Packet::Entities(e)) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                let at = [b.pos.x, b.pos.y, b.pos.z];
                let uid = n.uid.0;
                if e.entity.parent.is_none() {
                    pos.insert(uid, at);
                }
                let path = names.get(n.prefab_id);
                if !is_fireball(&path) {
                    continue;
                }
                if let Some(&i) = spread_of.get(&uid) {
                    let sp = &mut s.spreads[i];
                    if sp.rest.is_none() && b.flags & STATIONARY != 0 {
                        sp.rest_after = Some(first_think(p.t, &all_hits).unwrap_or(p.t) - fl - sp.at);
                        sp.rest = Some(at);
                    }
                }
                if let Some(f) = s.fires.get_mut(&uid) {
                    f.pos = at;
                    continue;
                }
                let is_saved = saved.contains(&uid);
                let up = [at[0], at[1] - SPREAD_UP, at[2]];
                let parent = s.fires.values().any(|f| f.die.is_none() && t - f.born >= SPREAD_MIN_AGE && dist(f.pos, up) <= SPREAD_MATCH);
                if !is_saved && parent && path.starts_with(SPREAD_CHILDREN) {
                    spread_of.insert(uid, s.spreads.len());
                    s.spreads.push(FireSpread { uid, at: t, prefab: n.prefab_id, pos: at, rest_after: None, rest: None, life: None });
                }
                let born = if is_saved { f64::NEG_INFINITY } else { t };
                s.fires.insert(uid, Fire { pos: at, born, die: None, saved: is_saved });
                s.order.push(uid);
            }
            Some(Packet::EntityPosition(e)) => {
                let at = [e.position.x, e.position.y, e.position.z];
                pos.insert(e.id, at);
                if let Some(f) = s.fires.get_mut(&e.id) {
                    f.pos = at;
                }
            }
            Some(Packet::EntityDestroy(d)) => {
                if let Some(f) = s.fires.get_mut(&d.id).filter(|f| f.die.is_none()) {
                    f.die = Some(t);
                    if let Some(&i) = spread_of.get(&d.id) {
                        s.spreads[i].life = Some(t - s.spreads[i].at);
                    }
                }
            }
            Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "client_setjustattacked" => {
                let Some(&v) = pos.get(&r.entity) else { continue };
                let near: Vec<u64> = s
                    .order
                    .iter()
                    .copied()
                    .filter(|u| s.fires.get(u).is_some_and(|f| f.die.is_none_or(|d| d >= t) && dist(f.pos, v) <= REACH))
                    .collect();
                if !near.is_empty() {
                    s.hits.push((t, near));
                }
            }
            _ => {}
        }
    }
    s
}

fn on_grid(t: f64, c: f64, period: f64) -> bool {
    let k = ((t - c) / period).round();
    (t - c - k * period).abs() <= JITTER
}

/// The best `Think` grid among `hits`: (a hit on it, its period, how many hits it holds).
fn best_grid(hits: &[f64]) -> Option<(f64, f64, usize)> {
    let mut best: Option<(f64, f64, usize)> = None;
    for &c in hits {
        for period in PERIODS {
            let n = hits.iter().filter(|&&t| on_grid(t, c, period)).count();
            if best.is_none_or(|(_, _, m)| n > m) {
                best = Some((c, period, n));
            }
        }
    }
    best
}

/// Each saved fireball's `Think` (the strongest grid among the hits it could have made, taken
/// greedily so neighbours sharing victims split the grids) and its `Extinguish`.
fn assign(s: &Stream) -> Vec<SavedFire> {
    let mut left: Vec<(f64, Vec<u64>)> = s.hits.clone();
    let mut think: HashMap<u64, f64> = HashMap::new();
    let saved: Vec<u64> = s.order.iter().copied().filter(|u| s.fires[u].saved).collect();
    loop {
        let pick = saved
            .iter()
            .filter(|u| !think.contains_key(u))
            .filter_map(|&u| {
                let ts: Vec<f64> = left.iter().filter(|(_, n)| n.contains(&u)).map(|(t, _)| *t).collect();
                best_grid(&ts).map(|g| (u, g))
            })
            .max_by_key(|(_, g)| g.2);
        let Some((u, (c, period, _))) = pick.filter(|(_, g)| g.2 >= 2) else { break };
        think.insert(u, c);
        left.retain(|(t, near)| !(near.contains(&u) && on_grid(*t, c, period)));
    }
    saved.into_iter().map(|u| SavedFire { uid: u, think: think.get(&u).copied(), die: s.fires[&u].die }).collect()
}

pub fn saved_fireballs(plan: &Plan, life: &Life, names: &Names, saved: &HashSet<u64>) -> (Vec<SavedFire>, Vec<FireSpread>) {
    let s = read(plan, life, names, saved);
    (assign(&s), s.spreads)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_fireballs_beside_one_victim_split_its_grids() {
        let mut hits = Vec::new();
        for k in 0..6 {
            hits.push((10.0 + 0.5 * f64::from(k), vec![1, 2]));
            hits.push((10.2 + 0.5 * f64::from(k), vec![1, 2]));
        }
        let fire = |saved| Fire { pos: [0.0; 3], born: 0.0, die: Some(20.0), saved };
        let s = Stream { fires: HashMap::from([(1, fire(true)), (2, fire(true))]), order: vec![1, 2], hits, spreads: Vec::new() };
        let mut t: Vec<f64> = assign(&s).iter().map(|f| f.think.map_or(-1.0, |t| t.rem_euclid(0.5))).collect();
        t.sort_by(f64::total_cmp);
        assert!((t[0] - 0.0).abs() < 1e-9 && (t[1] - 0.2).abs() < 1e-9, "{t:?}");
    }
}
