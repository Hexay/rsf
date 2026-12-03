//! Entity and visibility messages, server to client (research/08 §5, §6). Citations are build
//! 25902425, `out/decomp/25902425/src/Assembly-CSharp/`.

use rsf_proto::Limits;
use rsf_proto::generated::global::EffectData;
use rsf_proto::generated::protobuf::Entity;

use crate::{MessageType, NetReader, NetResult, NetWriter, Payload, Vector3};

/// `Entities.num` for an unordered snapshot (BaseNetworkable.cs:714).
pub const UNORDERED: u32 = u32::MAX;

/// 145: `u32 entityUpdates` (per-connection counter), then `ProtoBuf.Entity`
/// (BaseNetworkable.cs:711-756, BasePlayer.cs:5560-5564).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entities {
    pub num: u32,
    pub entity: Entity,
}

impl Payload for Entities {
    const TYPE: MessageType = MessageType::Entities;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let num = r.u32()?;
        Ok(Self {
            num,
            entity: r.proto(Limits::NONE)?,
        })
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u32(self.num);
        w.finish_proto(&self.entity)
    }
}

/// `Entities` around an already serialized `ProtoBuf.Entity`: a network cache's bytes, written as is
/// (`BaseNetworkable.ToStreamForNetwork`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedEntities {
    pub num: u32,
    pub entity: std::sync::Arc<[u8]>,
}

impl Payload for CachedEntities {
    const TYPE: MessageType = MessageType::Entities;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let num = r.u32()?;
        Ok(Self { num, entity: r.rest().into() })
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u32(self.num);
        w.raw(&self.entity);
        Ok(w.finish())
    }
}

/// `BaseNetworkable.DestroyMode : byte`; any byte is kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DestroyMode(pub u8);

impl DestroyMode {
    pub const NONE: Self = Self(0);
    pub const GIB: Self = Self(1);
}

/// 146: `u64 id, u8 mode` (BaseNetworkable.cs:654-666, BaseEntity.cs:2415-2418).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EntityDestroy {
    pub id: u64,
    pub mode: DestroyMode,
}

impl Payload for EntityDestroy {
    const TYPE: MessageType = MessageType::EntityDestroy;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let v = Self {
            id: r.u64()?,
            mode: DestroyMode(r.u8()?),
        };
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u64(self.id).u8(self.mode.0);
        Ok(w.finish())
    }
}

/// 150: `u64 id, V3 pos, V3 euler, f32 time[, u64 parent]`; the parent is written only when
/// valid, so its presence is "8 more bytes" (BaseNetworkable.cs:860-878, BasePlayer.cs:16117-16130).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EntityPosition {
    pub id: u64,
    pub position: Vector3,
    pub rotation: Vector3,
    pub time: f32,
    pub parent: Option<u64>,
}

impl Payload for EntityPosition {
    const TYPE: MessageType = MessageType::EntityPosition;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let mut v = Self {
            id: r.u64()?,
            position: r.vector3()?,
            rotation: r.vector3()?,
            time: r.f32()?,
            parent: None,
        };
        if r.remaining() >= 8 {
            v.parent = Some(r.u64()?);
        }
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u64(self.id)
            .vector3(&self.position)
            .vector3(&self.rotation)
            .f32(self.time);
        if let Some(p) = self.parent {
            w.u64(p);
        }
        Ok(w.finish())
    }
}

/// 163: `u64 id, i32 flags` (BaseEntity.cs:1754-1758).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EntityFlags {
    pub id: u64,
    pub flags: i32,
}

impl Payload for EntityFlags {
    const TYPE: MessageType = MessageType::EntityFlags;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let v = Self {
            id: r.u64()?,
            flags: r.i32()?,
        };
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u64(self.id).i32(self.flags);
        Ok(w.finish())
    }
}

/// 147: `u64 id, u32 group` (BaseNetworkable.cs:694-709).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GroupChange {
    pub id: u64,
    pub group: u32,
}

impl Payload for GroupChange {
    const TYPE: MessageType = MessageType::GroupChange;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        let v = Self {
            id: r.u64()?,
            group: r.u32()?,
        };
        r.finish()?;
        Ok(v)
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u64(self.id).u32(self.group);
        Ok(w.finish())
    }
}

macro_rules! group_message {
    ($($(#[$doc:meta])* $name:ident;)*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name(pub u32);

        impl Payload for $name {
            const TYPE: MessageType = MessageType::$name;

            fn read(mut r: NetReader<'_>) -> NetResult<Self> {
                let v = Self(r.u32()?);
                r.finish()?;
                Ok(v)
            }

            fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
                w.u32(self.0);
                Ok(w.finish())
            }
        }
    )*};
}

group_message! {
    /// 159: `u32 group` (ServerMgr.cs:1918-1927).
    GroupEnter;
    /// 160: `u32 group`, always followed by GroupDestroy (ServerMgr.cs:1929-1942).
    GroupLeave;
    /// 148: `u32 group`.
    GroupDestroy;
}

/// 149, both directions: `u64 entity, u32 StringPool id`, then RPC-specific arguments
/// (BaseEntity.cs:2719-2721, ServerMgr.cs:480-498).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RpcMessage {
    pub entity: u64,
    pub name_id: u32,
    pub args: Vec<u8>,
}

impl Payload for RpcMessage {
    const TYPE: MessageType = MessageType::RPCMessage;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        Ok(Self {
            entity: r.u64()?,
            name_id: r.u32()?,
            args: r.rest(),
        })
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u64(self.entity).u32(self.name_id).raw(&self.args);
        Ok(w.finish())
    }
}

/// 153: `EffectData` (EffectNetwork.cs:28-79; `Effect : EffectData`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Effect(pub EffectData);

impl Payload for Effect {
    const TYPE: MessageType = MessageType::Effect;

    fn read(r: NetReader<'_>) -> NetResult<Self> {
        Ok(Self(r.proto(Limits::NONE)?))
    }

    fn write(&self, w: NetWriter) -> NetResult<Vec<u8>> {
        w.finish_proto(&self.0)
    }
}

/// 167: `u64 entity, u8 var`, then the value (`WriteSyncVar`, typed per var) (BaseEntity.cs:3804-3827).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyncVar {
    pub entity: u64,
    pub var: u8,
    pub value: Vec<u8>,
}

impl Payload for SyncVar {
    const TYPE: MessageType = MessageType::SyncVar;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        Ok(Self {
            entity: r.u64()?,
            var: r.u8()?,
            value: r.rest(),
        })
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u64(self.entity).u8(self.var).raw(&self.value);
        Ok(w.finish())
    }
}

/// 168: `u64 entity, u32 var bitmask`, then each set var's value in bit order (BaseEntity.cs:3767-3801).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PackedSyncVar {
    pub entity: u64,
    pub mask: u32,
    pub values: Vec<u8>,
}

impl Payload for PackedSyncVar {
    const TYPE: MessageType = MessageType::PackedSyncVar;

    fn read(mut r: NetReader<'_>) -> NetResult<Self> {
        Ok(Self {
            entity: r.u64()?,
            mask: r.u32()?,
            values: r.rest(),
        })
    }

    fn write(&self, mut w: NetWriter) -> NetResult<Vec<u8>> {
        w.u64(self.entity).u32(self.mask).raw(&self.values);
        Ok(w.finish())
    }
}
