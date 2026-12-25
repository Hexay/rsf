//! The eggs vanilla's chickens laid in a life, for the server's `rsf.pins` `animals.eggs`
//! (rsf_server::animal::chicken): `Chicken.CheckEggDrop` rolls `Random.Range` on an
//! `InvokeRandomized` phase set at the chicken's spawn, so when and where are replayed.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::plan::{Life, Plan};

#[cfg(test)]
#[path = "eggs_tests.rs"]
mod tests;

/// `DropAtRest` → `SettleOnGround` sends the settled position in the spawn's frame
/// (`Invoke(SendSettledPosition, 0)`); a moving drop's first comes with its 0.1 s position tick.
const SAME_FRAME: f64 = 0.03;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Egg {
    /// Spawn, seconds after the life's FinishLoading.
    pub t: f64,
    pub itemid: i32,
    /// `TransformPoint(EggDropLocalPos)`: the spawn snapshot's.
    pub pos: [f32; 3],
    /// Where `SettleOnGround` put it: the world model's bounds above the traced ground.
    pub rest: [f32; 3],
    /// Vanilla's item uid: ours' egg takes it (the spoil jobs and the world item's id follow).
    pub uid: u64,
}

/// Each fresh `generic_world` of the life settled at once: only `Chicken.SpawnEgg` drops at rest.
/// One in the window's save is not fresh (physics-corpse-settle: a dropped phone still settling).
pub fn eggs(plan: &Plan, life: &Life, saved: &HashSet<u64>, names: &Names) -> Vec<Egg> {
    let mut seen = HashSet::new();
    let mut max_uid = 0;
    let mut pending: HashMap<u64, Egg> = HashMap::new();
    let mut out = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t < life.end) {
        match p.packet(){
            Some(Packet::Entities(e)) => {
                let Some(n) = &e.entity.base_networkable else { continue };
                if n.uid.0 <= max_uid {
                    continue;
                }
                max_uid = n.uid.0;
                if p.t < life.finish_loading || saved.contains(&n.uid.0) || !names.get(n.prefab_id).ends_with("/generic_world.prefab") {
                    continue;
                }
                let (Some(b), Some(item)) =
                    (e.entity.base_entity.as_deref(), e.entity.world_item.as_ref().and_then(|w| w.item.as_ref()))
                else {
                    continue;
                };
                let pos = [b.pos.x, b.pos.y, b.pos.z];
                let egg = Egg { t: p.t - life.finish_loading, itemid: item.itemid, pos, rest: pos, uid: item.uid.0 };
                pending.insert(n.uid.0, egg);
            }
            Some(Packet::EntityPosition(e)) if seen.insert(e.id) => {
                let Some(mut egg) = pending.remove(&e.id) else { continue };
                if p.t - life.finish_loading - egg.t <= SAME_FRAME {
                    egg.rest = [e.position.x, e.position.y, e.position.z];
                    out.push(egg);
                }
            }
            _ => {}
        }
    }
    out
}
