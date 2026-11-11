//! `BaseEntity.SV_RequestFile` and `ServerFileRequestQueue`: a client asks an entity for a stored
//! file (sign images, paintings) and gets it back on its response RPC, paced per connection by a
//! byte budget. No `FileStorage` is kept here, so every request is "not found": only a request
//! asking `respondIfNotFound` is answered, with an empty file.

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult, RpcMessage};

use crate::net::{ConnId, Outbox, Priority, SendInfo, SendMethod};
use crate::sim::SimTime;

/// `server.filerequestbytesburst`, `filerequestbytespersecond`, `filerequestqueuelength`.
const BYTES_BURST: f64 = 4_194_304.0;
const BYTES_PER_SECOND: f64 = 2_097_152.0;
const QUEUE_LENGTH: usize = 256;
/// `Send`'s minimum charge per request.
const MIN_CHARGE: f64 = 32_768.0;

#[derive(Debug, Clone)]
struct Request {
    entity: Entity,
    response: u32,
    crc: u32,
    kind: u8,
    part: u32,
    respond_if_not_found: bool,
}

#[derive(Debug)]
struct ConnState {
    budget: f64,
    last_refill: f64,
    queue: VecDeque<Request>,
}

/// `ServerFileRequestQueue.States`.
#[derive(Resource, Debug, Default)]
pub struct FileRequests(HashMap<ConnId, ConnState>);

/// port: BaseEntity.SV_RequestFile — `crc`, `type`, the response function's pooled id, then
/// `part` and `respondIfNotFound` when bytes remain; queued (`ServerFileRequestQueue.Request`).
#[crate::probe::hit]
pub fn sv_request_file(world: &mut World, conn: ConnId, target: Entity, msg: &RpcMessage) -> NetResult<()> {
    let mut r = NetReader::new(&msg.args);
    let (crc, kind, func) = (r.u32()?, r.u8()?, r.u32()?);
    let part = if r.remaining() > 0 { r.u32()? } else { 0 };
    let respond_if_not_found = r.remaining() > 0 && r.bool()?;
    // StringPool.Get(uint) then the reply's StringPool.Get(string): an unknown id answers on 0.
    let pool = world.resource::<crate::truth::StringPool>();
    let response = pool.get(pool.name(func));
    let req = Request { entity: target, response, crc, kind, part, respond_if_not_found };
    let now = f64::from(world.resource::<SimTime>().seconds());
    let mut states = world.get_resource_or_init::<FileRequests>();
    let state = states.0.entry(conn).or_insert(ConnState {
        budget: BYTES_BURST,
        last_refill: now,
        queue: VecDeque::new(),
    });
    refill(state, now);
    if !(state.queue.is_empty() && state.budget > 0.0) {
        if state.queue.len() < QUEUE_LENGTH {
            state.queue.push_back(req);
        }
        return Ok(());
    }
    if send(world, conn, &req)
        && let Some(s) = world.resource_mut::<FileRequests>().0.get_mut(&conn)
    {
        s.budget -= MIN_CHARGE;
    }
    Ok(())
}

/// port: ServerFileRequestQueue.Cycle — each frame: drain what the budget allows, forget idle
/// connections (and gone ones).
#[crate::probe::hit]
pub fn cycle(world: &mut World) {
    let Some(mut states) = world.remove_resource::<FileRequests>() else {
        return;
    };
    let now = f64::from(world.resource::<SimTime>().seconds());
    let live: Vec<ConnId> = world.resource::<crate::conn::Connections>().0.keys().copied().collect();
    let mut conns: Vec<ConnId> = states.0.keys().copied().collect();
    conns.sort_unstable();
    for c in conns {
        let Some(state) = states.0.get_mut(&c) else { continue };
        if !live.contains(&c) {
            states.0.remove(&c);
            continue;
        }
        refill(state, now);
        while state.budget > 0.0 {
            let Some(req) = state.queue.pop_front() else { break };
            if send(world, c, &req) {
                state.budget -= MIN_CHARGE;
            }
        }
        if state.queue.is_empty() && state.budget >= BYTES_BURST {
            states.0.remove(&c);
        }
    }
    world.insert_resource(states);
}

fn refill(state: &mut ConnState, now: f64) {
    let dt = now - state.last_refill;
    state.last_refill = now;
    state.budget = BYTES_BURST.min(state.budget + dt * BYTES_PER_SECOND);
}

/// port: BaseEntity.SendRequestedFile — `crc, length, bytes, part, type` on channel 2; nothing
/// is stored, so it answers only `respondIfNotFound` (an empty file). `false` when the entity is
/// gone (`ServerFileRequestQueue.Send` charges nothing then).
#[crate::probe::hit]
fn send(world: &mut World, conn: ConnId, req: &Request) -> bool {
    let Some(id) = world.get::<super::Networkable>(req.entity).map(|n| n.id) else {
        return false;
    };
    if !req.respond_if_not_found {
        return true;
    }
    let mut args = req.crc.to_le_bytes().to_vec();
    args.extend(0u32.to_le_bytes());
    args.extend(req.part.to_le_bytes());
    args.push(req.kind);
    let msg = RpcMessage { entity: id.0, name_id: req.response, args };
    let info = SendInfo { method: SendMethod::Reliable, priority: Priority::Normal, channel: 2 };
    world.resource_mut::<Outbox>().send_payload(conn, &msg, info);
    true
}
