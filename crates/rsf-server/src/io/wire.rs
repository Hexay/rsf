//! WireTool's RPCs: start a wire at a slot, make the connection (`IOEntity.ConnectTo` with the
//! line), clear a slot (optionally handing the wire back to re-plug), cancel, recolour. The
//! tool's pending slot (`validatedWire*`) is [`PendingWire`]. Checks: `wire_check`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::protobuf::{IOEntityIOConnectionLineVec as LineVec, WireConnectionMessage};
use rsf_proto::generated::unityengine::{Vector3 as PVec3, Vector4};
use rsf_proto::{Limits, Message};

use super::spawn::IoProto;
use super::wire_check::{self as check, out_of_reach};
use super::{IoState, with_io};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex, Transform};

/// `validatedWireEntity` / `validatedWireSlot` / `validatedWireIsInput` of the held tool.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingWire {
    pub entity: u64,
    pub slot: i32,
    pub is_input: bool,
}

impl Default for PendingWire {
    fn default() -> Self {
        Self { entity: 0, slot: -1, is_input: false }
    }
}

fn pending(world: &World, tool: Entity) -> PendingWire {
    world.get::<PendingWire>(tool).copied().unwrap_or_default()
}

/// `WireTool.wireType` of the tool's prefab.
fn wire_type(world: &World, tool: Entity) -> i32 {
    let path = ctx::prefab(world, tool).map_or("", |p| p.path.as_str()).to_ascii_lowercase();
    if path.contains("hosetool") {
        1
    } else if path.contains("pipetool") {
        4
    } else {
        0
    }
}

/// An IO entity with a node, by net id.
fn io_entity(world: &World, id: u64) -> Option<Entity> {
    let e = *world.resource::<NetIndex>().0.get(&NetId(id))?;
    super::node_id(world, e).map(|_| e)
}

/// The slot's type and the far end's net id, `None` for a slot the entity lacks.
fn slot(world: &World, id: u64, k: i32, input: bool) -> Option<(i32, Option<u64>, i32)> {
    let n = world.resource::<IoState>().io.nodes.get(&id)?;
    let s = usize::try_from(k).ok().and_then(|k| if input { n.inputs.get(k) } else { n.outputs.get(k) })?;
    let alive = s.connected.filter(|c| world.resource::<IoState>().io.nodes.contains_key(c));
    Some((s.ty as i32, alive, s.connected_to_slot))
}

/// port: WireTool.RPC_WireStarted
#[crate::probe::hit]
pub fn rpc_wire_started(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let id = r.u64().or_kick(rpc)?;
    let k = r.i32().or_kick(rpc)?;
    let input = r.bool().or_kick(rpc)?;
    let Some(e) = io_entity(world, id) else { return Ok(()) };
    if !check::can_player_use_wires(world, rpc.player) {
        return Ok(());
    }
    let Some((ty, _, _)) = slot(world, id, k, input) else { return Ok(()) };
    let near = check::handle(world, e, k as usize, input).is_some_and(|h| !out_of_reach(world, rpc.player, h));
    if near && ty == wire_type(world, rpc.target) && check::can_modify(world, rpc.player, e) {
        world.entity_mut(rpc.target).insert(PendingWire { entity: id, slot: k, is_input: input });
    } else {
        tracing::debug!(target: "rsf_server::io::wire", "WireStarted {id}:{k} input {input} refused: near {near} type {ty}");
    }
    Ok(())
}

const INVISIBLE: i32 = 10;

/// port: WireTool.IntToColour
#[crate::probe::hit]
fn int_to_colour(i: i32) -> i32 {
    let i = if i < 0 {
        0
    } else if i > 11 {
        10
    } else {
        i
    };
    i % 11
}

fn v(p: &PVec3) -> Vec3 {
    v3(p.x, p.y, p.z)
}

/// port: WireTool.RPC_MakeConnection → IOEntity.ConnectTo (with the line, colour and origin)
#[crate::probe::hit]
pub fn rpc_make_connection(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let m: WireConnectionMessage = rpc.read().game_proto(Limits::rpc()).or_kick(rpc)?;
    let (in_id, out_id) = (m.input_id.0, m.output_id.0);
    let (Some(input), Some(output)) = (io_entity(world, in_id), io_entity(world, out_id)) else { return Ok(()) };
    let points: Vec<Vec3> = m.line_points.iter().map(v).collect();
    let ty = wire_type(world, rpc.target);
    let (Some(si), Some(so)) = (slot(world, in_id, m.input_index, true), slot(world, out_id, m.output_index, false)) else { return Ok(()) };
    let root_only = world.resource::<IoState>().io.n(in_id).inputs[m.input_index as usize].root_connections_only;
    let out_root = world.resource::<IoState>().io.n(out_id).kind.is_root();
    let fails = [
        !check::can_player_use_wires(world, rpc.player),
        !check::validate_line(world, &points, input, output, rpc.player),
        si.1.is_some() || so.1.is_some(),
        si.0 != ty || so.0 != ty,
        root_only && !out_root,
        !check::can_modify(world, rpc.player, input) || !check::can_modify(world, rpc.player, output),
    ];
    if fails.iter().any(|&f| f) {
        tracing::debug!(target: "rsf_server::io::wire", "MakeConnection {out_id}:{} → {in_id}:{} refused: use/line/occupied/type/root/modify {fails:?}", m.output_index, m.input_index);
        return Ok(());
    }
    let p = pending(world, rpc.target);
    let (want, k) = if p.is_input { (in_id, m.input_index) } else { (out_id, m.output_index) };
    if want != p.entity || k != p.slot {
        tracing::debug!(target: "rsf_server::io::wire", "MakeConnection {want}:{k} refused: pending {}:{}", p.entity, p.slot);
        return Ok(());
    }
    world.entity_mut(rpc.target).insert(PendingWire { entity: 0, slot: -1, is_input: p.is_input });
    // default slack bounds (0, 2): only the count and range are checked; anchors are not ported
    if m.slack_levels.len() != points.len() || m.slack_levels.iter().any(|s| !(0.0..=2.0).contains(s)) || !m.line_anchors.is_empty() {
        return Ok(());
    }
    // Invisible is creative-only: the default colour instead
    let colour = match int_to_colour(m.wire_color) {
        INVISIBLE => 0,
        c => c,
    };
    connect_lines(world, output, input, &m, colour);
    with_io(world, |io| {
        rsf_io::conn::connect_to(io, out_id, in_id, m.output_index, m.input_index);
        if ty == rsf_io::graph::IoType::Industrial as i32 {
            rsf_io::conveyor::notify_industrial_network_changed(io, in_id);
            rsf_io::conveyor::notify_industrial_network_changed(io, out_id);
        }
    });
    Ok(())
}

/// port: IOEntity.ConnectTo(IOEntity,int,int) (entity, outputIndex, inputIndex) — no line points, Gray.
#[crate::probe::hit]
pub fn connect_plain(world: &mut World, output: Entity, input: Entity, out: i32, inp: i32) {
    let (Some(out_id), Some(in_id)) = (super::node_id(world, output), super::node_id(world, input)) else { return };
    let m = WireConnectionMessage { output_index: out, input_index: inp, ..Default::default() };
    connect_lines(world, output, input, &m, 0);
    with_io(world, |io| rsf_io::conn::connect_to(io, out_id, in_id, out, inp));
}

/// The visual half of `IOEntity.ConnectTo`: colour on both slots, the line on the output.
fn connect_lines(world: &mut World, output: Entity, input: Entity, m: &WireConnectionMessage, colour: i32) {
    let (k_in, k_out) = (m.input_index as usize, m.output_index as usize);
    let dir = check::handle_direction(world, input, k_in);
    let (origin, euler) = world.get::<Transform>(output).map_or((PVec3::default(), PVec3::default()), |t| (t.position.proto(), t.rotation.proto()));
    let far = world.get::<crate::entity::Networkable>(input).map(|n| n.id.0);
    if let Some(mut p) = world.get_mut::<IoProto>(output) {
        if p.1.len() <= k_out {
            p.1.resize(k_out + 1, None);
        }
        p.1[k_out] = far;
    }
    if let Some(mut p) = world.get_mut::<IoProto>(input)
        && let Some(s) = p.0.inputs.get_mut(k_in)
    {
        s.colour = colour;
    }
    if let Some(mut p) = world.get_mut::<IoProto>(output)
        && let Some(s) = p.0.outputs.get_mut(k_out)
    {
        s.colour = colour;
        s.line_point_list = m
            .line_points
            .iter()
            .zip(&m.slack_levels)
            .map(|(p, &w)| LineVec { vec: Vector4 { x: p.x, y: p.y, z: p.z, w } })
            .collect();
        s.slack_levels = m.slack_levels.clone();
        s.line_anchor_list.clear();
        s.world_space_rotation = dir;
        s.origin_position = origin;
        s.origin_rotation = euler;
    }
}

/// port: WireTool.RPC_CancelPendingWire
#[crate::probe::hit]
pub fn rpc_cancel_pending_wire(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    world.entity_mut(rpc.target).insert(PendingWire::default());
    Ok(())
}

/// port: WireTool.RPC_RequestChangeColor
#[crate::probe::hit]
pub fn rpc_request_change_color(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let id = r.u64().or_kick(rpc)?;
    let Some(e) = io_entity(world, id) else { return Ok(()) };
    let at = world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position.into());
    if out_of_reach(world, rpc.player, at) || !check::can_modify(world, rpc.player, e) {
        return Ok(());
    }
    let k = r.i32().or_kick(rpc)?;
    let input = r.bool().or_kick(rpc)?;
    let colour = int_to_colour(r.i32().or_kick(rpc)?);
    if colour == INVISIBLE {
        return Ok(());
    }
    let Some((_, Some(far), far_slot)) = slot(world, id, k, input) else { return Ok(()) };
    let Some(other) = world.resource::<IoState>().ents.get(&far).copied() else { return Ok(()) };
    for (ent, kk, inp) in [(e, k, input), (other, far_slot, !input)] {
        if let Some(mut p) = world.get_mut::<IoProto>(ent) {
            let slots = if inp { &mut p.0.inputs } else { &mut p.0.outputs };
            if let Some(s) = usize::try_from(kk).ok().and_then(|kk| slots.get_mut(kk)) {
                s.colour = colour;
            }
        }
        ctx::update(world, ent);
    }
    Ok(())
}

/// port: WireTool.RPC_RequestClear → AttemptClearSlot → IOEntity.Disconnect; with `reconnect`, the
/// wire's line goes back to the player (`RPC_OnWireDisconnected`) and the far slot is pending.
/// Not ported: the eye line-of-sight and visibility checks.
#[crate::probe::hit]
pub fn rpc_request_clear(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let id = r.u64().or_kick(rpc)?;
    let k = r.i32().or_kick(rpc)?;
    let input = r.bool().or_kick(rpc)?;
    let reconnect = r.bool().or_kick(rpc)?;
    let keep_pending = r.bool().or_kick(rpc)?;
    let Some(e) = io_entity(world, id) else { return Ok(()) };
    if !check::can_player_use_wires(world, rpc.player) {
        return Ok(());
    }
    let reach = check::handle(world, e, k.max(0) as usize, input).filter(|_| slot(world, id, k, input).is_some());
    let at = reach.unwrap_or_else(|| world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position.into()));
    if out_of_reach(world, rpc.player, at) {
        return Ok(());
    }
    let msg = if reconnect {
        match super::wire_reconnect::message(world, id, e, k, input) {
            Some(m) => Some(m),
            None => return Ok(()),
        }
    } else {
        None
    };
    if !check::can_clear(world, rpc.player, e) || !with_io(world, |io| rsf_io::conn::disconnect(io, id, k, input)) {
        return Ok(());
    }
    if let Some(m) = msg {
        if pending(world, rpc.target).entity == 0 {
            world.entity_mut(rpc.target).insert(PendingWire { entity: m.other_entity_id.0, slot: m.slot_index, is_input: m.is_input });
        }
        if let Ok(bytes) = m.to_bytes() {
            ctx::rpc_player(world, rpc.target, rpc.player, "RPC_OnWireDisconnected", Args(bytes));
        }
    } else if !keep_pending {
        world.entity_mut(rpc.target).insert(PendingWire::default());
    }
    Ok(())
}
