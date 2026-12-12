//! The server→client RPCs the client acts on. Ids are `StringPool` hashes of the lowercased names
//! (out/truth/25675327/stringpool.json `byName`); arguments are raw LE (NetworkWriteEx.cs).

use rsf_net::{NetReader, NetResult, RpcMessage, Vector3};

pub mod ids {
    pub const START_LOADING: u32 = 2_808_526_587;
    pub const FINISH_LOADING: u32 = 2_811_987_493;
    pub const FORCE_VIEW_ANGLES_TO: u32 = 2_929_370_717;
    pub const FORCE_POSITION_TO: u32 = 3_278_437_942;
    pub const FORCE_POSITION_TO_PARENT_OFFSET: u32 = 616_869_704;
    /// `RootMotionPlayer` (server) → `NPCAnimController.OnRpcMessage` (client).
    pub const CL_PLAY_MONTAGE_DELAYED: u32 = 3_725_377_128;
    pub const CL_PLAY_ADDITIVE_MONTAGE: u32 = 358_758_114;
    pub const CL_STOP_MONTAGE: u32 = 520_200_773;
    /// C→S keep-alive (BasePlayer.cs:11383); Ticks already refresh `lastTickTime`.
    pub const CLIENT_KEEP_CONNECTION_ALIVE: u32 = 935_768_323;
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerRpc {
    StartLoading,
    FinishLoading,
    /// `transform.forward` (BasePlayer.EnterGame).
    ForceViewAnglesTo(Vector3),
    /// Antihack or teleport correction; the parent is 0 when unparented.
    ForcePosition {
        pos: Vector3,
        parent: u64,
    },
    /// An animal montage: `Animator.StringToHash` of a state name; `additive` plays on layer 1.
    PlayMontage {
        state: u32,
        additive: bool,
    },
    StopMontage,
    Other(u32),
}

impl ServerRpc {
    pub fn parse(m: &RpcMessage) -> NetResult<Self> {
        let mut r = NetReader::new(&m.args);
        Ok(match m.name_id {
            ids::START_LOADING => Self::StartLoading,
            ids::FINISH_LOADING => Self::FinishLoading,
            ids::FORCE_VIEW_ANGLES_TO => Self::ForceViewAnglesTo(r.vector3()?),
            ids::FORCE_POSITION_TO => Self::ForcePosition {
                pos: r.vector3()?,
                parent: 0,
            },
            ids::FORCE_POSITION_TO_PARENT_OFFSET => Self::ForcePosition {
                pos: r.vector3()?,
                parent: r.u64()?,
            },
            ids::CL_PLAY_MONTAGE_DELAYED | ids::CL_PLAY_ADDITIVE_MONTAGE => Self::PlayMontage {
                state: r.u32()?,
                additive: m.name_id == ids::CL_PLAY_ADDITIVE_MONTAGE,
            },
            ids::CL_STOP_MONTAGE => Self::StopMontage,
            other => Self::Other(other),
        })
    }
}
