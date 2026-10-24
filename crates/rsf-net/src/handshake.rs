//! Connection lifecycle messages (research/08 §3). Citations are build 25902425,
//! `out/decomp/25902425/src/`; staging 25675327 has the same layouts.

use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{Approval, ClientReady, WorldMessage};

use crate::{MessageType, NetError, NetReader, NetResult, NetWriter, Payload};

/// `Rust.Protocol.network` (2635 since build 26139947; 2634 in 25675327/25902425).
pub const PROTOCOL: u32 = 2635;
/// First byte of GiveUserInformation (ServerMgr.cs:539).
pub const USER_INFO_MAGIC: u8 = 228;

/// S→C 157, empty (Facepunch.Network/Network/Server.cs:238).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RequestUserInformation;

impl Payload for RequestUserInformation {
    const TYPE: MessageType = MessageType::RequestUserInformation;

    fn read(r: NetReader<'_>) -> NetResult<Self> {
        r.finish()?;
        Ok(Self)
    }

    fn write(&self, w: NetWriter) -> NetResult<Vec<u8>> {
        Ok(w.finish())
    }
}

/// C→S 158, read by `ServerMgr.OnGiveUserInformation` (ServerMgr.cs:531-604).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GiveUserInformation {
    pub userid: u64,
    pub protocol: u32,
    /// `String(128)`; empty throws "Invalid OS".
    pub os: String,
    /// `String(256)`; empty after CR/LF/TAB→space + Trim kicks "Invalid Username".
    pub username: String,
    /// `String(128)`. The game skips it when < 4 bytes remain, but the token read then throws,
    /// so a valid packet always carries it.
    pub branch: String,
    /// `BytesWithSize(512)`; empty kicks "Invalid Token".
    pub token: Vec<u8>,
    /// `StringRaw(128)`.
    pub anticheat_id: String,
    /// `StringRaw(2048)`.
    pub anticheat_token: String,
    pub client_changeset: i32,
    pub client_build_time: i64,
    /// `String(256)`.
    pub language: String,
}

impl Payload for GiveUserInformation {
    const TYPE: MessageType = MessageType::GiveUserInformation;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        if r.u8()? != USER_INFO_MAGIC {
            return Err(NetError::Rejected("Invalid Connection Protocol"));
        }
        let userid = r.u64()?;
        let protocol = r.u32()?;
        let os = r.string()?;
        let username = r.string()?;
        if os.is_empty() {
            return Err(NetError::Rejected("Invalid OS"));
        }
        if username.replace(['\n', '\r', '\t'], " ").trim().is_empty() {
            return Err(NetError::Rejected("Invalid Username"));
        }
        let branch = r.string()?;
        let token = r.bytes_with_size(512)?;
        if token.is_empty() {
            return Err(NetError::Rejected("Invalid Token"));
        }
        let v = Self {
            userid,
            protocol,
            os,
            username,
            branch,
            token,
            anticheat_id: r.string_raw(128)?,
            anticheat_token: r.string_raw(2048)?,
            client_changeset: r.i32()?,
            client_build_time: r.i64()?,
            language: r.string()?,
        };
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u8(USER_INFO_MAGIC)
            .u64(self.userid)
            .u32(self.protocol)
            .string(&self.os)
            .string(&self.username)
            .string(&self.branch)
            .bytes_with_size(&self.token)
            .string(&self.anticheat_id)
            .string(&self.anticheat_token)
            .i32(self.client_changeset)
            .i64(self.client_build_time)
            .string(&self.language);
        Ok(w.finish())
    }
}

/// S→C 143: `ProtoBuf.Approval`, unprefixed (ServerMgr.cs:2037-2072).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Approved(pub Approval);

impl Payload for Approved {
    const TYPE: MessageType = MessageType::Approved;

    fn read(r: NetReader<'_>) -> NetResult<Self> {
        Ok(Self(r.proto(Limits::NONE)?))
    }

    fn write(&self, w: NetWriter) -> NetResult<Vec<u8>> {
        w.finish_proto(&self.0)
    }
}

/// C→S 144: `ProtoBuf.ClientReady` under the RPC limits and a 512-element repeated budget
/// (ServerMgr.cs:152, 427-429).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ready(pub ClientReady);

impl Ready {
    pub const LIMITS: Limits = Limits {
        repeated_elements: Some(512),
        ..Limits::rpc()
    };
}

impl Payload for Ready {
    const TYPE: MessageType = MessageType::Ready;

    fn read(r: NetReader<'_>) -> NetResult<Self> {
        Ok(Self(r.proto(Self::LIMITS)?))
    }

    fn write(&self, w: NetWriter) -> NetResult<Vec<u8>> {
        w.finish_proto(&self.0)
    }
}

/// S→C 166 (ConnectionQueue.cs:98-105).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QueueUpdate {
    pub queued: u16,
    pub position: u16,
}

impl Payload for QueueUpdate {
    const TYPE: MessageType = MessageType::QueueUpdate;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let v = Self {
            queued: r.u16()?,
            position: r.u16()?,
        };
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u16(self.queued).u16(self.position);
        Ok(w.finish())
    }
}

/// S→C 165: `i32 count, count × (String name, String value)` (ServerMgr.cs:2162-2203).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConsoleReplicatedVars(pub Vec<(String, String)>);

impl Payload for ConsoleReplicatedVars {
    const TYPE: MessageType = MessageType::ConsoleReplicatedVars;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let n = usize::try_from(r.i32()?).map_err(|_| NetError::Rejected("negative count"))?;
        // Each pair is at least 8 bytes; cap the allocation by what the packet can hold.
        let mut vars = Vec::with_capacity(n.min(r.remaining() / 8));
        for _ in 0..n {
            vars.push((r.string()?, r.string()?));
        }
        r.finish()?;
        Ok(Self(vars))
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.i32(self.0.len() as i32);
        for (k, v) in &self.0 {
            w.string(k).string(v);
        }
        Ok(w.finish())
    }
}

/// C→S 164: `i32`, 1 = Request (WorldNetworking.cs:13-19).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorldRequest(pub i32);

impl WorldRequest {
    pub const REQUEST: i32 = 1;
}

impl Payload for WorldRequest {
    const TYPE: MessageType = MessageType::World;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let v = Self(r.i32()?);
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.i32(self.0);
        Ok(w.finish())
    }
}

/// S→C 164: `ProtoBuf.WorldMessage` (WorldNetworking.cs:66-71).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorldData(pub WorldMessage);

impl Payload for WorldData {
    const TYPE: MessageType = MessageType::World;

    fn read(r: NetReader<'_>) -> NetResult<Self> {
        Ok(Self(r.proto(Limits::NONE)?))
    }

    fn write(&self, w: NetWriter) -> NetResult<Vec<u8>> {
        w.finish_proto(&self.0)
    }
}
