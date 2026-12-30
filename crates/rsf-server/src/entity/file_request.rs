//! `BaseEntity.SV_RequestFile` and `ServerFileRequestQueue`: a client asks an entity for a stored
//! file (sign images, photos, paintings) and gets it back on its response RPC, paced per connection by a
//! byte budget. The files are `entity::file_storage`'s.

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::{FileStorage, Kind};
use rsf_net::{NetReader, NetResult, RpcMessage};

use super::file_storage;
use super::saved::Restored;
use crate::net::{ConnId, Outbox, Priority, SendInfo, SendMethod};
use crate::sim::SimTime;

/// `server.filerequestbytesburst`, `filerequestbytespersecond`, `filerequestqueuelength`.
const BYTES_BURST: f64 = 4_194_304.0;
const BYTES_PER_SECOND: f64 = 2_097_152.0;
const QUEUE_LENGTH: usize = 256;
/// `Send`'s minimum charge per request.
const MIN_CHARGE: u32 = 32_768;

/// `ServerFileRequestQueue.RequestKind`.
#[derive(Debug, Clone)]
enum What {
    File { response: u32, crc: u32, kind: u8, part: u32, respond_if_not_found: bool },
    EntityImage,
}

#[derive(Debug, Clone)]
struct Request {
    entity: Entity,
    what: What,
}

#[derive(Debug)]
struct ConnState {
    budget: f64,
    last_refill: f64,
    queue: VecDeque<Request>,
}

/// `ServerFileRequestQueue.States` and `FileStorage.server`, the files they send.
#[derive(Resource, Default)]
pub struct FileRequests {
    states: HashMap<ConnId, ConnState>,
    pub(super) files: FileStorage,
    pub(super) db_tried: bool,
    pub(super) db_complete: bool,
    /// `BaseSculpture.ServerUpdateProcessQueue` with each one's voxels, not yet stored.
    pub(crate) sculpts: Vec<(Entity, Vec<u8>)>,
    pub(crate) blocks: crate::deployable::signs::sculpture_mesh::Blocks,
    /// `RustEmojiLibrary.allServerEmoji`; `None` until its folder is read.
    pub(crate) emoji: Option<Vec<crate::notify::server_emoji::Emoji>>,
}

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
    request(world, conn, Request { entity: target, what: What::File { response, crc, kind, part, respond_if_not_found } });
    Ok(())
}

/// port: ImageStorageEntity.ImageRequested
#[crate::probe::hit]
pub fn image_requested(world: &mut World, conn: ConnId, target: Entity) {
    request(world, conn, Request { entity: target, what: What::EntityImage });
}

/// port: ServerFileRequestQueue.Request
#[crate::probe::hit]
fn request(world: &mut World, conn: ConnId, req: Request) {
    let now = f64::from(world.resource::<SimTime>().seconds());
    let mut requests = world.get_resource_or_init::<FileRequests>();
    let state = requests.states.entry(conn).or_insert(ConnState {
        budget: BYTES_BURST,
        last_refill: now,
        queue: VecDeque::new(),
    });
    refill(state, now);
    if !(state.queue.is_empty() && state.budget > 0.0) {
        if state.queue.len() < QUEUE_LENGTH {
            state.queue.push_back(req);
        }
        return;
    }
    let charge = send(world, conn, &req);
    if let Some(s) = world.resource_mut::<FileRequests>().states.get_mut(&conn) {
        s.budget -= charge;
    }
}

/// port: ServerFileRequestQueue.Cycle — each frame: drain what the budget allows, forget idle
/// connections (and gone ones).
#[crate::probe::hit]
pub fn cycle(world: &mut World) {
    let Some(mut requests) = world.get_resource_mut::<FileRequests>().filter(|r| !r.states.is_empty()) else {
        return;
    };
    let mut states = std::mem::take(&mut requests.states);
    let now = f64::from(world.resource::<SimTime>().seconds());
    let live: Vec<ConnId> = world.resource::<crate::conn::Connections>().0.keys().copied().collect();
    let mut conns: Vec<ConnId> = states.keys().copied().collect();
    conns.sort_unstable();
    for c in conns {
        let Some(state) = states.get_mut(&c) else { continue };
        if !live.contains(&c) {
            states.remove(&c);
            continue;
        }
        refill(state, now);
        while state.budget > 0.0 {
            let Some(req) = state.queue.pop_front() else { break };
            state.budget -= send(world, c, &req);
        }
        if state.queue.is_empty() && state.budget >= BYTES_BURST {
            states.remove(&c);
        }
    }
    world.resource_mut::<FileRequests>().states = states;
}

fn refill(state: &mut ConnState, now: f64) {
    let dt = now - state.last_refill;
    state.last_refill = now;
    state.budget = BYTES_BURST.min(state.budget + dt * BYTES_PER_SECOND);
}

/// port: ServerFileRequestQueue.Send — what it takes from the budget: nothing when the entity is gone.
#[crate::probe::hit]
fn send(world: &mut World, conn: ConnId, req: &Request) -> f64 {
    if world.get::<super::Networkable>(req.entity).is_none() {
        return 0.0;
    }
    let sent = match req.what {
        What::File { response, crc, kind, part, respond_if_not_found } => {
            send_requested_file(world, conn, req.entity, (response, crc, kind, part), respond_if_not_found)
        }
        What::EntityImage => send_requested_image(world, conn, req.entity),
    };
    f64::from(sent.max(MIN_CHARGE))
}

fn reply(world: &mut World, conn: ConnId, e: Entity, name_id: u32, args: Vec<u8>) {
    let Some(entity) = world.get::<super::Networkable>(e).map(|n| n.id.0) else { return };
    let info = SendInfo { method: SendMethod::Reliable, priority: Priority::Normal, channel: 2 };
    world.resource_mut::<Outbox>().send_payload(conn, &RpcMessage { entity, name_id, args }, info);
}

/// `(uint)array.Length`; an upload is at most `rsf_net::BYTES_MAX`.
fn length(data: &[u8]) -> u32 {
    u32::try_from(data.len()).unwrap_or(u32::MAX)
}

/// port: BaseEntity.SendRequestedFile — `crc, length, bytes, part, type` on channel 2; a missing file
/// answers only `respondIfNotFound`, empty.
#[crate::probe::hit]
fn send_requested_file(
    world: &mut World,
    conn: ConnId,
    e: Entity,
    (response, crc, kind, part): (u32, u32, u8, u32),
    respond_if_not_found: bool,
) -> u32 {
    let found = file_storage::get(world, e, crc, kind, part);
    if found.is_none() && !respond_if_not_found {
        return 0;
    }
    let data = found.as_deref().unwrap_or_default();
    let mut args = crc.to_le_bytes().to_vec();
    args.extend(length(data).to_le_bytes());
    args.extend(data);
    args.extend(part.to_le_bytes());
    args.push(kind);
    reply(world, conn, e, response, args);
    length(data)
}

/// port: ImageStorageEntity.SendRequestedImage — `ReceiveImage(length, bytes)` of a photo or a carried sign's first
/// picture; nothing without an image.
#[crate::probe::hit]
fn send_requested_image(world: &mut World, conn: ConnId, e: Entity) -> u32 {
    let (crc, kind) = match crate::deployable::signs::content::crc_to_load(world, e) {
        Some(crc) => (crc, Kind::Png),
        None => (world.get::<Restored>(e).and_then(|r| r.0.photo.as_deref()).map_or(0, |p| p.image_crc), Kind::Jpg),
    };
    let Some(data) = file_storage::get(world, e, crc, kind as u8, 0) else {
        tracing::debug!("Image entity has no image!");
        return 0;
    };
    let mut args = length(&data).to_le_bytes().to_vec();
    args.extend(&data[..]);
    let name = world.resource::<crate::truth::StringPool>().get("ReceiveImage");
    reply(world, conn, e, name, args);
    length(&data)
}
