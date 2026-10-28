//! When vanilla's `InventoryUpdate` invoke ran for the player (rsf_server::entity::inventory pins
//! `inventory_ticks`): its period is `0.1 × Random.Range(0.99, 1.01)` per wake and server hitches
//! shift it, so the server follows the recorded runs instead of its own grid.

use capdiff::names::Names;
use rsf_net::{Direction, Packet};

use crate::plan::{Life, Plan};

/// A reply this close after a client packet is that packet's (an RPC's immediate update), not a tick.
const IMMEDIATE: f64 = 0.004;

/// Seconds after the life's FinishLoading of each observed run: `note.craft_start` /
/// `note.craft_done` (ItemCrafter.ServerUpdate) and own `UpdatedItemContainer`s no client packet
/// caused.
pub fn inventory_ticks(plan: &Plan, life: &Life, names: &Names) -> Vec<f64> {
    let own = plan.session.own_id;
    let mut last_in = f64::NEG_INFINITY;
    let mut out: Vec<f64> = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.t < life.end) {
        if p.dir == Direction::ClientToServer {
            if !matches!(p.packet, Some(Packet::Tick(_))) {
                last_in = p.t;
            }
            continue;
        }
        if p.t < life.finish_loading {
            continue;
        }
        let tick = match &p.packet {
            Some(Packet::ConsoleCommandS2C(c)) => {
                c.0.starts_with("note.craft_start") || c.0.starts_with("note.craft_done")
            }
            Some(Packet::RpcMessage(r)) => {
                Some(r.entity) == own
                    && names.get(r.name_id) == "updateditemcontainer"
                    && p.t - last_in > IMMEDIATE
            }
            _ => false,
        };
        let at = p.t - life.finish_loading;
        if tick && out.last().is_none_or(|&l| at - l > IMMEDIATE) {
            out.push(at);
        }
    }
    out
}
