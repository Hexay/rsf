//! rsf.pins `group_invokes_by_user`: a player's `UpdateNetworkGroup` invoke vanilla had pending
//! when the player joined the window (rsf_server::entity::network::seed_group_update). Vanilla
//! schedules it 5 s after a position tick that saw the transform change
//! (`TryScheduleUpdateNetworkGroup`) and a window's save keeps no invokes, so ours starts it at
//! the first move. The player's first own GroupChange less than 5 s after its join (Ready) can
//! only come from one scheduled before it (`Time.time` lag only delays an invoke). Gotcha: an
//! invoke that fires without moving the player sends nothing and stays unseen.
//! itemphys-poses-s40: 37667 and 45529 switch at +4.52 s, ours' first moves +0.41 / +2.89 s.

use std::collections::BTreeMap;

use capdiff::names::Names;
use rsf_net::{Direction, Packet};

use crate::group::Group;

/// `BaseEntity.TryScheduleUpdateNetworkGroup`'s delay (s).
const DELAY: f64 = 5.0;

/// An RPC after which a GroupChange can be a direct `UpdateNetworkGroup`: a respawn's
/// StartLoading, a mount/dismount's `SetParent`.
fn direct(rpc: &str) -> bool {
    rpc == "startloading" || rpc.contains("mount")
}

/// Per userid, `[join, run]` on the pins' clock: the join, and the pending invoke's run (its first
/// own GroupChange after FinishLoading with no direct `UpdateNetworkGroup` cause before it: a
/// respawn or teleport command, [`direct`] RPCs). siege-wire-s4: a dead joiner's `respawn`.
pub fn by_user(g: &Group, names: &Names) -> BTreeMap<String, [f64; 2]> {
    let o = g.origin();
    let mut out = BTreeMap::new();
    for m in &g.members {
        let s = &m.plan.session;
        let Some(own) = s.own_id else { continue };
        let joined = if m.preconnected { o } else { m.unix(m.plan.ready) };
        let after = s.packets.iter().filter(|p| p.t > m.life.finish_loading);
        let first = after
            .map_while(|p| match &p.packet {
                Some(Packet::RpcMessage(r)) if direct(&names.get(r.name_id)) => None,
                Some(Packet::ConsoleCommandC2S(c)) if ["respawn", "teleport"].iter().any(|k| c.0.trim_start().starts_with(k)) => None,
                Some(Packet::GroupChange(c)) if p.dir == Direction::ServerToClient && c.id == own => Some(Some(m.unix(p.t))),
                _ => Some(None),
            })
            .flatten()
            .next();
        if let Some(t) = first.filter(|&t| t - joined < DELAY) {
            out.insert(s.userid.to_string(), [joined - o, t - o]);
        }
    }
    out
}
