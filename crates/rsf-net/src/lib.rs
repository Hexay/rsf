//! Game message layer above the transport: `Message.Type` ids (+140 on the wire), a
//! `NetRead`/`NetWrite` byte codec and typed payload codecs for every message.
//! Wire spec: research/08-protocol-handshake.md; capture tooling: docs/net/TAP.md.

mod codec;
mod console;
mod entities;
mod game_read;
mod handshake;
pub mod junk;
mod message_type;
mod packet;
pub mod tap;
mod tick;
mod writer;

pub use codec::{
    MAX_WRITE_BYTES, NetError, NetReader, NetResult, STRING_BUFFER, Vector3, packet_type,
};
pub use console::{
    ConsoleCommandC2S, ConsoleCommandS2C, ConsoleMessage, DisconnectReason, Eac, VoiceDataC2S,
    VoiceDataS2C,
};
pub use entities::{
    CachedEntities, DestroyMode, Effect, Entities, EntityDestroy, EntityFlags, EntityPosition, GroupChange,
    GroupDestroy, GroupEnter, GroupLeave, PackedSyncVar, RpcMessage, SyncVar, UNORDERED,
};
pub use game_read::{BYTES_MAX, SEGMENT_MAX};
pub use handshake::{
    Approved, ConsoleReplicatedVars, GiveUserInformation, PROTOCOL, QueueUpdate, Ready,
    RequestUserInformation, USER_INFO_MAGIC, WorldData, WorldRequest,
};
pub use message_type::{MessageType, WIRE_OFFSET};
pub use packet::{Direction, Packet};
pub use tick::{Tick, TickStream};
pub use writer::{NetWriter, sanitize};

/// One message's payload layout. `encode` returns the whole packet, id byte included.
pub trait Payload: Sized {
    const TYPE: MessageType;

    fn read(r: NetReader<'_>) -> NetResult<Self>;

    fn write(&self, w: NetWriter) -> NetResult<Vec<u8>>;

    fn decode(packet: &[u8]) -> NetResult<Self> {
        Self::read(NetReader::packet(packet, Self::TYPE)?)
    }

    fn encode(&self) -> NetResult<Vec<u8>> {
        self.write(NetWriter::new(Self::TYPE))
    }
}

#[cfg(test)]
mod tests;
