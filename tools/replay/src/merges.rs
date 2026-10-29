//! Vanilla's dropped-item merges (`DroppedItem.OnDroppedOn`) for the server's `rsf.pins`
//! `merges` (rsf_server::item_physics::merge): which item landed on which, and when, decided by
//! PhysX contacts no sphere reproduces. A merge is a `generic_world` destroy followed in the same
//! frame by the `stack.world.fx` effect on the stack it joined.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::plan::{Life, Plan};

const STACK_FX: &str = "assets/bundled/prefabs/fx/notice/stack.world.fx.prefab";
/// `di.Kill()` and the effect go out back to back in one frame.
const SAME_FRAME: f64 = 0.005;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Merge {
    /// Seconds after the life's FinishLoading.
    pub at: f64,
    /// Vanilla uid of the item that landed (destroyed).
    pub from: u64,
    /// Vanilla uid of the stack it joined.
    pub into: u64,
    /// Whether each was spawned in the life (an `impacts` body: ours has its own uid) or came
    /// with the world (saved: ours keeps vanilla's uid).
    pub from_fresh: bool,
    pub into_fresh: bool,
}

/// Each merge in the life, in order. `fresh` = the uids of the life's `impacts` bodies.
pub fn merges(plan: &Plan, life: &Life, names: &Names, fresh: &HashSet<u64>) -> Vec<Merge> {
    let world_item = |prefab: u32| names.get(prefab).ends_with("/generic_world.prefab");
    let mut prefab: HashMap<u64, u32> = HashMap::new();
    let mut last_destroy: Option<(f64, u64)> = None;
    let mut out = Vec::new();
    let server = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t < life.end);
    for p in server {
        match &p.packet {
            Some(Packet::Entities(e)) => {
                if let Some(n) = &e.entity.base_networkable {
                    prefab.insert(n.uid.0, n.prefab_id);
                }
            }
            Some(Packet::EntityDestroy(d)) => {
                last_destroy = prefab.get(&d.id).is_some_and(|&f| world_item(f)).then_some((p.t, d.id));
            }
            Some(Packet::Effect(e)) if names.get(e.0.pooledstringid) == STACK_FX => {
                let into = e.0.entity.0;
                let Some((t, from)) = last_destroy.take().filter(|&(t, from)| p.t - t <= SAME_FRAME && from != into) else {
                    continue;
                };
                if t >= life.finish_loading {
                    let fresh = |uid| fresh.contains(&uid);
                    let at = p.t - life.finish_loading;
                    out.push(Merge { at, from, into, from_fresh: fresh(from), into_fresh: fresh(into) });
                }
            }
            _ => {}
        }
    }
    out
}
