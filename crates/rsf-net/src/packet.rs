//! Direction-aware dispatch over every message layout.

use crate::console::{
    ConsoleCommandC2S, ConsoleCommandS2C, ConsoleMessage, DisconnectReason, Eac, VoiceDataC2S,
    VoiceDataS2C,
};
use crate::entities::{
    Effect, Entities, EntityDestroy, EntityFlags, EntityPosition, GroupChange, GroupDestroy,
    GroupEnter, GroupLeave, PackedSyncVar, RpcMessage, SyncVar,
};
use crate::handshake::{
    Approved, ConsoleReplicatedVars, GiveUserInformation, QueueUpdate, Ready,
    RequestUserInformation, WorldData, WorldRequest,
};
use crate::{MessageType, NetError, NetReader, NetResult, Payload, packet_type};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    ServerToClient,
    ClientToServer,
}

macro_rules! packets {
    (
        s2c { $($s:ident($st:ty),)* }
        c2s { $($c:ident($ct:ty),)* }
        both { $($b:ident($bt:ty),)* }
    ) => {
        /// One decoded game packet, boxed (`Entities` is ~1 KiB). `Tick` stays raw: it needs a
        /// per-connection baseline, see [`crate::TickStream`].
        #[derive(Debug, Clone, PartialEq)]
        pub enum Packet {
            $($s(Box<$st>),)*
            $($c(Box<$ct>),)*
            $($b(Box<$bt>),)*
            Tick(Vec<u8>),
        }

        impl Packet {
            /// Strict decode of a whole packet (id byte included).
            pub fn decode(dir: Direction, packet: &[u8]) -> NetResult<Self> {
                let t = packet_type(packet)?;
                let r = NetReader::new(&packet[1..]);
                if t == MessageType::Tick && dir == Direction::ClientToServer {
                    return Ok(Self::Tick(packet[1..].to_vec()));
                }
                $(if t == <$bt>::TYPE { return Ok(Self::$b(Box::new(<$bt>::read(r)?))); })*
                match dir {
                    Direction::ServerToClient => {
                        $(if t == <$st>::TYPE { return Ok(Self::$s(Box::new(<$st>::read(r)?))); })*
                    }
                    Direction::ClientToServer => {
                        $(if t == <$ct>::TYPE { return Ok(Self::$c(Box::new(<$ct>::read(r)?))); })*
                    }
                }
                Err(NetError::Unhandled(t))
            }

            pub fn encode(&self) -> NetResult<Vec<u8>> {
                match self {
                    $(Self::$s(v) => v.encode(),)*
                    $(Self::$c(v) => v.encode(),)*
                    $(Self::$b(v) => v.encode(),)*
                    Self::Tick(raw) => {
                        let mut p = vec![MessageType::Tick.wire()];
                        p.extend_from_slice(raw);
                        Ok(p)
                    }
                }
            }

            pub fn message_type(&self) -> MessageType {
                match self {
                    $(Self::$s(_) => <$st>::TYPE,)*
                    $(Self::$c(_) => <$ct>::TYPE,)*
                    $(Self::$b(_) => <$bt>::TYPE,)*
                    Self::Tick(_) => MessageType::Tick,
                }
            }
        }
    };
}

packets! {
    s2c {
        RequestUserInformation(RequestUserInformation),
        Approved(Approved),
        Entities(Entities),
        EntityDestroy(EntityDestroy),
        GroupChange(GroupChange),
        GroupDestroy(GroupDestroy),
        EntityPosition(EntityPosition),
        ConsoleMessage(ConsoleMessage),
        ConsoleCommandS2C(ConsoleCommandS2C),
        Effect(Effect),
        GroupEnter(GroupEnter),
        GroupLeave(GroupLeave),
        VoiceDataS2C(VoiceDataS2C),
        EntityFlags(EntityFlags),
        WorldData(WorldData),
        ConsoleReplicatedVars(ConsoleReplicatedVars),
        QueueUpdate(QueueUpdate),
        SyncVar(SyncVar),
        PackedSyncVar(PackedSyncVar),
    }
    c2s {
        GiveUserInformation(GiveUserInformation),
        Ready(Ready),
        ConsoleCommandC2S(ConsoleCommandC2S),
        WorldRequest(WorldRequest),
        VoiceDataC2S(VoiceDataC2S),
    }
    both {
        RpcMessage(RpcMessage),
        DisconnectReason(DisconnectReason),
        Eac(Eac),
    }
}
