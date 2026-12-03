//! Vanilla's falls of entities knocked loose (rsf_server::weapons::body_pins `BodyPin`): an
//! entity whose position ticks went from parented to free with `Client_BodyVelocity` beside each
//! — a stuck C4 whose block died. Its free fall is ours to compute; from the first step that
//! is not plain gravity from rest (the contact) to the first standstill, the steps are pinned.
//! A thrown body (free from its first tick) is pinned the same way from its first contact, only
//! when it then comes to rest (W4: PhysX's contact response is not ported).

use std::collections::HashMap;

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use serde::Serialize;

use crate::plan::{Life, Plan};

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Step {
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    pub vel: [f32; 3],
    pub ang: [f32; 3],
}

#[derive(Debug, Serialize)]
pub struct BodyPin {
    pub prefab: u32,
    pub at: f64,
    pub from: [f32; 3],
    pub track: Vec<Step>,
}

/// `Physics.gravity.y × Time.fixedDeltaTime`.
const GRAVITY_STEP: f32 = -9.81 * 0.0625;
const TOLERANCE: f32 = 0.01;
/// A position tick and its RPC go out in the same `TransformChanged`.
const SAME_TICK: f64 = 0.002;

#[derive(Default)]
struct Fall {
    /// Each tick since the unstick: life seconds and the step.
    steps: Vec<(f64, Step)>,
    /// The last free position tick, waiting for its velocity, with its `Time.fixedTime`.
    pending: Option<(f64, f32, [f32; 3], [f32; 3])>,
    /// The last step's `Time.fixedTime`: a second tick in one fixed step (a frame's own
    /// `TransformChanged`) is no step.
    last_fixed: Option<f32>,
}

#[derive(Default)]
struct Track {
    prefab: u32,
    stuck: bool,
    fall: Option<Fall>,
    /// A position tick was seen (a thrown fall starts at the first).
    seen: bool,
    /// The open fall began free, not from an unstick.
    thrown: bool,
}

/// Unstick falls and thrown falls, each from its first contact.
#[derive(Default)]
struct Falls {
    unstuck: Vec<BodyPin>,
    thrown: Vec<BodyPin>,
}

fn f32s<const N: usize>(args: &[u8]) -> Option<[f32; N]> {
    let mut r = NetReader::new(args);
    let mut out = [0.0; N];
    for v in &mut out {
        *v = r.f32().ok()?;
    }
    Some(out)
}

fn free_fall(prev: [f32; 3], v: [f32; 3]) -> bool {
    let want = [prev[0], prev[1] + GRAVITY_STEP, prev[2]];
    (0..3).all(|i| (v[i] - want[i]).abs() <= TOLERANCE)
}

/// An unstuck fall starts from rest; a thrown one's first step is the throw's velocity.
fn pin(prefab: u32, fall: Fall, thrown: bool) -> Option<BodyPin> {
    let s = &fall.steps;
    let from = usize::from(thrown);
    let first = (from..s.len()).find(|&i| !free_fall(if i == 0 { [0.0; 3] } else { s[i - 1].1.vel }, s[i].1.vel))?;
    if first == 0 {
        return None;
    }
    let rest = |x: &Step| x.vel.iter().chain(&x.ang).all(|&c| c == 0.0);
    let settled = (first..s.len()).find(|&i| rest(&s[i].1));
    if thrown && settled.is_none() {
        return None;
    }
    let end = settled.map_or(s.len(), |i| i + 1);
    Some(BodyPin {
        prefab,
        at: s[first - 1].0,
        from: s[first - 1].1.pos,
        track: s[first..end].iter().map(|x| x.1).collect(),
    })
}

fn close(t: &mut Track, out: &mut Falls) {
    if let Some(f) = t.fall.take() {
        let to = if t.thrown { &mut out.thrown } else { &mut out.unstuck };
        to.extend(pin(t.prefab, f, t.thrown));
    }
    t.thrown = false;
}

/// Where vanilla's `FixedUpdate` grid lay on the life's clock, per body that moved: (life
/// seconds, grid phase mod `FIXED_DT`). A `TimedExplosive`'s position ticks carry
/// `Time.fixedTime` (`GetNetworkTime`) and go out in the frame that ran that step, never before
/// it — the smallest send-minus-fixedTime is the grid's offset. Gotcha: one phase per body, not
/// per life — the game clock falls behind the wall clock in a hitch, moving the grid.
pub fn fixed_grid(plan: &Plan, life: &Life, names: &Names) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = tick_runs(plan, life, names)
        .iter()
        .filter_map(|s| {
            let offset = s.iter().map(|(t, f)| t - f).min_by(f64::total_cmp)?;
            let (t, f) = s[0];
            let at = t - life.finish_loading;
            (at >= 0.0).then(|| [at, (f + offset - life.finish_loading).rem_euclid(FIXED_DT)])
        })
        .collect();
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    out
}

/// A hitch's lost game time beyond this moves the bodies in flight (s).
const LAG: f64 = 0.03;

/// Hitches where vanilla's game clock fell behind the wall clock while a body flew: (life
/// seconds of the body's last tick before it, seconds lost). A run's send-minus-fixedTime
/// baseline is the minimum of what is left of it; a lasting rise of it is lost time.
pub fn game_lag(plan: &Plan, life: &Life, names: &Names) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    for s in tick_runs(plan, life, names) {
        let off: Vec<f64> = s.iter().map(|(t, f)| t - f).collect();
        let mut rest = off.clone();
        for i in (0..rest.len().saturating_sub(1)).rev() {
            rest[i] = rest[i].min(rest[i + 1]);
        }
        let mut base = rest.first().copied().unwrap_or_default();
        let mut mine = Vec::new();
        for i in 1..s.len() {
            if rest[i] - base > LAG {
                let at = s[i - 1].0 - life.finish_loading;
                if at >= 0.0 {
                    mine.push([at, rest[i] - base]);
                }
                base = rest[i];
            }
        }
        // Bodies in flight together see the same hitch; one body's hitches may be close.
        let seen = out.clone();
        out.extend(mine.into_iter().filter(|m| !seen.iter().any(|o| (o[0] - m[0]).abs() < 0.1)));
    }
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    out
}

/// Per body, runs of consecutive position ticks: (unix send time, `Time.fixedTime`).
fn tick_runs(plan: &Plan, life: &Life, names: &Names) -> Vec<Vec<(f64, f64)>> {
    let packets = || plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t < life.end);
    // Thrown charges (their body velocity) and server projectiles.
    let bodies: std::collections::HashSet<u64> = packets()
        .filter_map(|p| match p.packet(){
            Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "client_bodyvelocity" => Some(r.entity),
            Some(Packet::Entities(e)) => e
                .entity
                .base_networkable
                .as_ref()
                .filter(|n| server_projectile(&names.get(n.prefab_id)))
                .map(|n| n.uid.0),
            _ => None,
        })
        .collect();
    // Per body, runs of consecutive ticks (a stuck one's ticks stop for seconds).
    let mut runs: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut open: HashMap<u64, usize> = HashMap::new();
    for p in packets() {
        let Some(Packet::EntityPosition(e)) = p.packet()else { continue };
        if !bodies.contains(&e.id) {
            continue;
        }
        let i = match open.get(&e.id) {
            Some(&i) if runs[i].last().is_some_and(|l| p.t - l.0 < 0.5) => i,
            _ => {
                runs.push(Vec::new());
                open.insert(e.id, runs.len() - 1);
                runs.len() - 1
            }
        };
        runs[i].push((p.t, f64::from(e.time)));
    }
    runs
}

pub const FIXED_DT: f64 = 0.0625;

/// A `TimedExplosive` with a `ServerProjectile`: rockets (under ammo/), mortar shells, cannonballs.
fn server_projectile(prefab: &str) -> bool {
    prefab.starts_with("assets/prefabs/ammo/")
        || prefab.starts_with("assets/prefabs/deployable/mortar/mortar_shell")
        || prefab == "assets/prefabs/deployable/boatbuilding/cannon/cannonball.prefab"
}

/// Each unstick fall in the life, in order.
pub fn bodies(plan: &Plan, life: &Life, names: &Names) -> Vec<BodyPin> {
    falls(plan, life, names).unstuck
}

/// Each thrown fall in the life that came to rest after a contact, in order.
pub fn thrown(plan: &Plan, life: &Life, names: &Names) -> Vec<BodyPin> {
    falls(plan, life, names).thrown
}

fn falls(plan: &Plan, life: &Life, names: &Names) -> Falls {
    let mut tracks: HashMap<u64, Track> = HashMap::new();
    let mut out = Falls::default();
    for p in plan.session.packets.iter().filter(|p| p.t < life.end) {
        if p.dir != Direction::ServerToClient {
            continue;
        }
        let t = p.t - life.finish_loading;
        match p.packet(){
            Some(Packet::Entities(e)) => {
                if let Some(n) = &e.entity.base_networkable {
                    tracks.entry(n.uid.0).or_default().prefab = n.prefab_id;
                }
            }
            Some(Packet::EntityPosition(e)) => {
                let tr = tracks.entry(e.id).or_default();
                let first = !std::mem::replace(&mut tr.seen, true);
                if e.parent.is_some_and(|p| p != 0) {
                    close(tr, &mut out);
                    tr.stuck = true;
                } else if tr.stuck || tr.fall.is_some() || first {
                    tr.thrown |= first;
                    tr.stuck = false;
                    let pose = ([e.position.x, e.position.y, e.position.z], [e.rotation.x, e.rotation.y, e.rotation.z]);
                    tr.fall.get_or_insert_with(Fall::default).pending = Some((t, e.time, pose.0, pose.1));
                }
            }
            Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "client_bodyvelocity" => {
                let Some(fall) = tracks.get_mut(&r.entity).and_then(|tr| tr.fall.as_mut()) else {
                    continue;
                };
                let (Some((pt, fixed, pos, rot)), Some(v)) = (fall.pending.take(), f32s::<6>(&r.args)) else {
                    continue;
                };
                if (t - pt).abs() <= SAME_TICK && fall.last_fixed.replace(fixed) != Some(fixed) {
                    let step = Step { pos, rot, vel: [v[0], v[1], v[2]], ang: [v[3], v[4], v[5]] };
                    fall.steps.push((pt, step));
                }
            }
            Some(Packet::EntityDestroy(d)) => {
                if let Some(tr) = tracks.get_mut(&d.id) {
                    close(tr, &mut out);
                    tr.stuck = false;
                }
            }
            _ => {}
        }
    }
    let mut open: Vec<_> = tracks.into_iter().collect();
    open.sort_unstable_by_key(|(uid, _)| *uid);
    for (_, mut tr) in open {
        close(&mut tr, &mut out);
    }
    for list in [&mut out.unstuck, &mut out.thrown] {
        list.retain(|b| b.at >= 0.0);
        list.sort_by(|a, b| a.at.total_cmp(&b.at));
    }
    out
}
