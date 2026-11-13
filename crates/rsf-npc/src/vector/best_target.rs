//! `HumanNPC.GetBestTarget` vectors: the brain's fields on the NPC's node, sight from the senses'
//! LOS set (`IsLOS` traced by [`crate::senses::SenseHost::memory_is_los`]).

use serde_json::Value;

use super::host_impl::unrecorded;
use super::oracle::Oracle;
use super::value::{f, v3};
use crate::sense_query::best_target;
use crate::senses::Senses;

/// port: HumanNPC.GetBestTarget
pub(super) fn get_best_target(o: &mut Oracle) -> Value {
    let owner = o.owner;
    let me = o.position_of(owner).unwrap_or_else(|| unrecorded("owner position"));
    let eyes = o.node_v(owner, "eyes.position").and_then(v3).unwrap_or_else(|| unrecorded("eyes.position"));
    let fwd = crate::nav::Nav::eyes_body_forward(o);
    let range = o.node_v(owner, "Brain.SenseRange").map_or(0.0, f);
    let cone = o.node_v(owner, "Brain.VisionCone").map_or(0.0, f);
    let ids = |k: &str| o.node_v(owner, k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect::<Vec<_>>()).unwrap_or_default();
    let mut s = Senses::default();
    s.memory.players = ids("Brain.Senses.Memory.Players.*");
    s.memory.los = ids("Brain.Senses.Memory.LOS.*");
    best_target(&s, me, eyes, fwd, range, cone, o).map_or(Value::Null, Value::from)
}
