//! rsf.pins `vehicle_deaths` (rsf_server::vehicle::death): the helicopters that died in the
//! life — an `EntityDestroy` with mode Gib in the frame of an explosion effect at it
//! (`BaseHelicopter.OnDied`; an admin kill is a Gib without one) — with the last pose seen.
//! Vanilla's rigidbody collisions dealt that damage.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{DestroyMode, Direction, Packet};
use serde::Serialize;

use crate::plan::{Life, Plan};

#[derive(Debug, Serialize)]
pub struct Death {
    /// Seconds after FinishLoading.
    pub t: f64,
    pub uid: u64,
    pub prefab: u32,
    pub pos: [f32; 3],
}

/// `OnDied`'s explosion and `Kill(Gib)` go out in one frame.
const SAME_FRAME: f64 = 0.05;
/// The explosion plays at the vehicle's position; its last pose seen may lag.
const EXPLOSION_RANGE: f32 = 10.0;

fn is_vehicle(path: &str) -> bool {
    // catapult boulders are projectiles: their own impact explodes them
    path.starts_with("assets/content/vehicles/") && !path.contains("subents/") && !path.contains("/ammo/")
}

pub fn deaths(plan: &Plan, life: &Life, names: &Names) -> Vec<Death> {
    let fl = life.finish_loading;
    let mut last: HashMap<u64, (u32, [f32; 3])> = HashMap::new();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut booms: Vec<(f64, [f32; 3])> = Vec::new();
    let mut out = Vec::new();
    let server = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t < life.end);
    for p in server {
        match p.packet(){
            Some(Packet::Entities(e)) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                let root = e.entity.parent.as_deref().is_none_or(|q| q.uid.0 == 0);
                if root && is_vehicle(&names.get(n.prefab_id)) {
                    last.insert(n.uid.0, (n.prefab_id, [b.pos.x, b.pos.y, b.pos.z]));
                }
            }
            Some(Packet::EntityPosition(e)) => {
                if let Some(l) = last.get_mut(&e.id) {
                    l.1 = [e.position.x, e.position.y, e.position.z];
                }
            }
            Some(Packet::Effect(fx)) if names.get(fx.0.pooledstringid).contains("explosion") => {
                booms.push((p.t, [fx.0.origin.x, fx.0.origin.y, fx.0.origin.z]));
            }
            Some(Packet::EntityDestroy(d)) if d.mode == DestroyMode::GIB && p.t >= fl => {
                let near = |pos: [f32; 3]| {
                    booms.iter().any(|&(t, b)| p.t - t <= SAME_FRAME && {
                        let d2: f32 = (0..3).map(|i| (b[i] - pos[i]).powi(2)).sum();
                        d2.sqrt() <= EXPLOSION_RANGE
                    })
                };
                if let Some(&(prefab, pos)) = last.get(&d.id)
                    && near(pos)
                    && seen.insert(d.id)
                {
                    out.push(Death { t: p.t - fl, uid: d.id, prefab, pos });
                }
            }
            _ => {}
        }
    }
    out
}
