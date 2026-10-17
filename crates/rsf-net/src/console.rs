//! Console, disconnect, voice and EAC messages. Citations are build 25902425,
//! `out/decomp/25902425/src/Assembly-CSharp/`.

use crate::{MessageType, NetError, NetReader, NetResult, NetWriter, Payload, STRING_BUFFER};

macro_rules! string_message {
    ($($(#[$doc:meta])* $name:ident = $t:ident;)*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name(pub String);

        impl Payload for $name {
            const TYPE: MessageType = MessageType::$t;

            fn read(mut r: NetReader<'_>) -> NetResult<Self> {
                let v = Self(r.string()?);
                r.finish()?;
                Ok(v)
            }

            fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
                w.string(&self.0);
                Ok(w.finish())
            }
        }
    )*};
}

string_message! {
    /// S→C 151: a command's reply text (ConsoleNetwork.cs:48-57).
    ConsoleMessage = ConsoleMessage;
    /// S→C 152: a built command line such as `chat.add …` (ConsoleNetwork.cs:59-143).
    ConsoleCommandS2C = ConsoleCommand;
    /// 154, both directions. S→C precedes the transport close (Raknet/Server.cs:92-99); C→S is
    /// read as `String(4096)` (ServerMgr.cs:350-358).
    DisconnectReason = DisconnectReason;
}

/// C→S 152: `StringRaw(server.maxpacketsize_command)` (ConsoleNetwork.cs:19-27).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConsoleCommandC2S(pub String);

impl ConsoleCommandC2S {
    /// `server.maxpacketsize_command` default.
    pub const MAX: u32 = 100_000;
}

impl Payload for ConsoleCommandC2S {
    const TYPE: MessageType = MessageType::ConsoleCommand;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        if r.remaining() > Self::MAX as usize {
            return Err(NetError::Rejected("Dropping client command due to size"));
        }
        let v = Self(r.string_raw(Self::MAX)?);
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.string(&self.0);
        Ok(w.finish())
    }
}

/// C→S 161: `BytesSegmentWithSize(1 MiB)`; over `server.maxpacketsize_voicedata` (8096) is
/// dropped by the handler, not the reader (ServerMgr.cs:509-520).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VoiceDataC2S(pub Vec<u8>);

impl Payload for VoiceDataC2S {
    const TYPE: MessageType = MessageType::VoiceData;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let v = Self(r.bytes_with_size(1 << 20)?);
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.bytes_with_size(&self.0);
        Ok(w.finish())
    }
}

/// S→C 161: `u64 speaker entity, BytesWithSize` (BasePlayer.cs:15236-15238).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VoiceDataS2C {
    pub entity: u64,
    pub data: Vec<u8>,
}

impl Payload for VoiceDataS2C {
    const TYPE: MessageType = MessageType::VoiceData;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let v = Self {
            entity: r.u64()?,
            data: r.bytes_with_size(crate::MAX_WRITE_BYTES as u32)?,
        };
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u64(self.entity).bytes_with_size(&self.data);
        Ok(w.finish())
    }
}

/// 162, both directions: `u32 len + bytes`, opaque EOS anti-cheat data (EACServer.cs:268-270,
/// 451-467). Never sent on an insecure server.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Eac(pub Vec<u8>);

impl Payload for Eac {
    const TYPE: MessageType = MessageType::EAC;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let v = Self(r.bytes_with_size(STRING_BUFFER)?);
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.bytes_with_size(&self.0);
        Ok(w.finish())
    }
}
