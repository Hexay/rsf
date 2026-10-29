//! The `PhysImpact` signals vanilla's rigidbodies sent in a life, for the server's `rsf.pins`
//! `impacts` (rsf_server::item_physics::pins): a box tumbling, bouncing down rocks and items
//! piling onto each other are no sphere's contacts.

use capdiff::names::Names;
use capdiff::{PHYS_IMPACT, signal_args};
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::plan::{Life, Plan};

/// A physics entity vanilla spawned in the life and the `PhysImpact` signals it sent
/// (rsf_server::item_physics::pins `ImpactPin`).
#[derive(Debug, Serialize)]
pub struct Impact {
    /// Vanilla's uid (what `merges` names it by).
    pub uid: u64,
    pub prefab: u32,
    /// The dropped item's `itemid` (0: none in the spawn snapshot).
    pub itemid: i32,
    pub pos: [f32; 3],
    /// Spawn, seconds after the life's FinishLoading.
    pub at: f64,
    /// (seconds after FinishLoading, the signal's argument).
    pub signals: Vec<(f64, String)>,
}

/// Each fresh spawn (a uid above every one seen before) in the life of a dropped item
/// (`generic_world`, even one that never signalled) or of any entity that sent a `PhysImpact`,
/// with those signals.
pub fn impacts(plan: &Plan, life: &Life, names: &Names) -> Vec<Impact> {
    let mut max_uid = 0;
    let mut out: Vec<Impact> = Vec::new();
    // Signals after the life's end count: a death drop lands after it.
    let server = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient);
    for p in server {
        match &p.packet {
            Some(Packet::Entities(e)) if p.t < life.end => {
                let Some(n) = &e.entity.base_networkable else { continue };
                if n.uid.0 <= max_uid {
                    continue;
                }
                max_uid = n.uid.0;
                let Some(b) = e.entity.base_entity.as_deref().filter(|_| p.t >= life.finish_loading) else {
                    continue;
                };
                let at = p.t - life.finish_loading;
                let itemid = e.entity.world_item.as_ref().and_then(|w| w.item.as_ref()).map_or(0, |i| i.itemid);
                let pos = [b.pos.x, b.pos.y, b.pos.z];
                let impact = Impact { uid: n.uid.0, prefab: n.prefab_id, itemid, pos, at, signals: Vec::new() };
                out.push(impact);
            }
            Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "signalfromserverex" => {
                let Some((PHYS_IMPACT, arg)) = signal_args(&r.args) else { continue };
                if let Some(i) = out.iter_mut().find(|i| i.uid == r.entity) {
                    i.signals.push((p.t - life.finish_loading, arg.to_owned()));
                }
            }
            _ => {}
        }
    }
    out.into_iter()
        .filter(|i| !i.signals.is_empty() || names.get(i.prefab).ends_with("/generic_world.prefab"))
        .collect()
}
