//! The boundary between the sim and the transport: what the net task delivers ([`NetEvent`]),
//! what the sim asks of it ([`NetCommand`]), and the per-loop queues the sim keeps them in.
//! The sim never sees a socket or a RakNet type; [`driver`] does the mapping.

pub mod capture;
pub mod driver;
pub mod query;

use std::net::SocketAddr;

use bevy_ecs::prelude::Resource;
use bytes::Bytes;
use rsf_net::Payload;

/// One transport connection, allocated by the driver; never reused within a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConnId(pub u64);

#[derive(Debug, Clone, PartialEq)]
pub enum NetEvent {
    Connected {
        conn: ConnId,
        addr: SocketAddr,
    },
    /// A whole game packet, id byte first.
    Message {
        conn: ConnId,
        data: Bytes,
    },
    Disconnected {
        conn: ConnId,
        reason: String,
    },
}

/// `Network.SendMethod` (Facepunch.Network/Network/SendInfo.cs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendMethod {
    Reliable,
    ReliableUnordered,
    Unreliable,
}

/// `Network.Priority`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Normal,
    Immediate,
}

/// `Network.SendInfo` minus the recipients.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendInfo {
    pub method: SendMethod,
    pub priority: Priority,
    pub channel: u8,
}

impl SendInfo {
    /// `new SendInfo(connection)`.
    pub const RELIABLE: Self = Self {
        method: SendMethod::Reliable,
        priority: Priority::Normal,
        channel: 0,
    };
    /// Kicks and EntityPosition (Raknet/Server.cs:95-99, BasePlayer.cs:16131-16135).
    pub const IMMEDIATE_UNORDERED: Self = Self {
        method: SendMethod::ReliableUnordered,
        priority: Priority::Immediate,
        channel: 0,
    };
}

#[derive(Debug, Clone, PartialEq)]
pub enum NetCommand {
    Send {
        conn: ConnId,
        data: Bytes,
        info: SendInfo,
    },
    /// Close the transport connection after what is queued; the driver reports no event for it.
    Close { conn: ConnId },
}

/// Events delivered since the last loop, drained by `conn::dispatch`.
#[derive(Resource, Debug, Default)]
pub struct Inbox(pub Vec<NetEvent>);

/// Commands produced this loop, flushed to the driver (or a test) after every schedule run.
#[derive(Resource, Debug, Default)]
pub struct Outbox(pub Vec<NetCommand>);

impl Outbox {
    pub fn send(&mut self, conn: ConnId, data: Bytes, info: SendInfo) {
        self.0.push(NetCommand::Send { conn, data, info });
    }

    /// Encodes once; every recipient shares the bytes.
    pub fn broadcast(
        &mut self,
        conns: impl IntoIterator<Item = ConnId>,
        data: &Bytes,
        info: SendInfo,
    ) {
        for conn in conns {
            self.send(conn, data.clone(), info);
        }
    }

    pub fn send_payload<P: Payload>(&mut self, conn: ConnId, p: &P, info: SendInfo) {
        if let Some(data) = encode(p) {
            self.send(conn, data, info);
        }
    }

    pub fn close(&mut self, conn: ConnId) {
        self.0.push(NetCommand::Close { conn });
    }

    pub fn take(&mut self) -> Vec<NetCommand> {
        std::mem::take(&mut self.0)
    }
}

/// Encoding only fails on a malformed proto we built ourselves: log it and drop the packet.
pub fn encode<P: Payload>(p: &P) -> Option<Bytes> {
    match p.encode() {
        Ok(b) => Some(Bytes::from(b)),
        Err(e) => {
            tracing::error!("encoding {:?}: {e}", P::TYPE);
            None
        }
    }
}
