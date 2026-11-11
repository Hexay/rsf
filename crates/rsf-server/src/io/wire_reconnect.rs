//! `RPC_RequestClear`'s `WireReconnectMessage`: the cleared wire's line as the player re-plugs it
//! from the far end (line points in the far entity's order, end points and end anchors dropped).

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{IOEntityIOConnection as ProtoSlot, WireReconnectMessage};
use rsf_proto::generated::unityengine::Vector3;

use super::IoState;
use super::spawn::IoProto;

fn proto_slot(world: &World, e: Entity, k: usize, input: bool) -> Option<ProtoSlot> {
    let p = &world.get::<IoProto>(e)?.0;
    (if input { &p.inputs } else { &p.outputs }).get(k).cloned()
}

/// The message for clearing slot `k` of node `id` (entity `e`); `None` where vanilla returns (an
/// unwired slot) or would throw (a line under two points).
pub fn message(world: &World, id: u64, e: Entity, k: i32, input: bool) -> Option<WireReconnectMessage> {
    let s = world.resource::<IoState>();
    let n = s.io.nodes.get(&id)?;
    let slot = usize::try_from(k).ok().and_then(|k| if input { n.inputs.get(k) } else { n.outputs.get(k) })?;
    let other_id = slot.connected.filter(|c| s.io.nodes.contains_key(c))?;
    let other = *s.ents.get(&other_id)?;
    let far = slot.connected_to_slot;
    let mine = proto_slot(world, e, k as usize, input)?;
    let theirs = proto_slot(world, other, far as usize, !input)?;
    let (src, reverse) = if mine.line_point_list.is_empty() { (&theirs, true) } else { (&mine, input) };
    let mut points: Vec<Vector3> = src.line_point_list.iter().map(|l| Vector3 { x: l.vec.x, y: l.vec.y, z: l.vec.z }).collect();
    let mut slack = if mine.slack_levels.is_empty() { theirs.slack_levels.clone() } else { mine.slack_levels.clone() };
    slack.pop()?;
    if reverse {
        points.reverse();
        slack.reverse();
    }
    if points.len() < 2 {
        return None;
    }
    points.remove(0);
    points.pop();
    slack.pop()?;
    Some(WireReconnectMessage {
        other_entity_id: NetworkableId(other_id),
        slot_index: far,
        is_input: !input,
        line_points: points,
        wire_color: mine.colour,
        line_anchors: Vec::new(),
        slack_levels: slack,
        cleared_entity_id: NetworkableId(id),
    })
}
