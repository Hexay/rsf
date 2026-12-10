//! `+rsf.detinput <det-input.bin>`: a vanilla det run's recorded client input (tools/tap
//! InputLock, RSF_DET_INPUT=record) fed to lockstep at its recorded frames, no network: each
//! record is `frame since start, connection ordinal, length, bytes` (little-endian i32s). A
//! connection's RakNet new-connection packet (id 19) opens it; ours' replies go nowhere.

use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;

use bevy_ecs::prelude::*;
use bytes::Bytes;

use super::start::StartFrame;
use crate::net::{ConnId, NetEvent};
use crate::sim::SimTime;

/// RakNet's ID_NEW_INCOMING_CONNECTION.
const NEW_CONNECTION: u8 = 19;
/// Fed connections' ids, `CONN_BASE + ordinal`: far from the driver's own.
pub const CONN_BASE: u64 = 1 << 40;

#[derive(Resource, Debug, Default)]
pub struct InputFeed {
    recs: VecDeque<(i64, u64, Bytes)>,
}

pub fn load(path: &Path) -> Result<InputFeed, String> {
    let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut recs = VecDeque::new();
    let mut at = 0;
    let int = |at: usize| raw.get(at..at + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    while at < raw.len() {
        let (Some(f), Some(ord), Some(len)) = (int(at), int(at + 4), int(at + 8)) else { return Err(format!("{}: cut at {at}", path.display())) };
        let body = raw.get(at + 12..at + 12 + len as usize).ok_or(format!("{}: cut at {at}", path.display()))?;
        recs.push_back((i64::from(f), ord as u64, Bytes::copy_from_slice(body)));
        at += 12 + len as usize;
    }
    Ok(InputFeed { recs })
}

/// The recorded input of the frame about to step.
pub fn due(world: &mut World) -> Vec<NetEvent> {
    let Some(start) = world.get_resource::<StartFrame>().map(|s| s.frame) else { return Vec::new() };
    let f = (world.resource::<SimTime>().frame + 1) as i64 - start as i64;
    let Some(mut feed) = world.get_resource_mut::<InputFeed>() else { return Vec::new() };
    let mut out = Vec::new();
    while feed.recs.front().is_some_and(|r| r.0 <= f) {
        let Some((_, ord, data)) = feed.recs.pop_front() else { break };
        let conn = ConnId(CONN_BASE + ord);
        if data.first() == Some(&NEW_CONNECTION) {
            let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 40_000 + ord as u16));
            out.push(NetEvent::Connected { conn, addr });
        } else {
            out.push(NetEvent::Message { conn, data });
        }
    }
    out
}
