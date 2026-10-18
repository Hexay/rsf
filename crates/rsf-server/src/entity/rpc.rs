//! Server→client RPCs. Names travel as `StringPool.Get(name)`: the manifest's pooled-string hash,
//! looked up case-insensitively (out/truth/25675327/stringpool.json `byName`, lowercase keys).

use crate::math::Vec3;
use crate::net::{ConnId, Outbox, SendInfo};
use rsf_net::RpcMessage;

use super::NetId;

pub const START_LOADING: u32 = 2_808_526_587;
pub const FINISH_LOADING: u32 = 2_811_987_493;
pub const FORCE_VIEW_ANGLES_TO: u32 = 2_929_370_717;
pub const ON_RESPAWN_INFORMATION: u32 = 1_760_224_946;
pub const RECEIVE_FOG_OF_WAR_IMAGES: u32 = 1_125_079_051;
pub const CLIENT_SET_PET_PREFAB_ID: u32 = 416_930_135;
pub const UPDATE_RICH_PRESENCE_STATE: u32 = 746_372_041;
pub const CLIENT_RECEIVE_MARKERS: u32 = 2_807_226_359;

/// port: BaseEntity.ClientRPC(RpcTarget,MemoryStream) (RpcTarget.Player) — `u64 entity, u32 name`, then raw args.
pub fn client_rpc(outbox: &mut Outbox, conn: ConnId, entity: NetId, name_id: u32, args: Vec<u8>) {
    let msg = RpcMessage {
        entity: entity.0,
        name_id,
        args,
    };
    outbox.send_payload(conn, &msg, SendInfo::RELIABLE);
}

/// `NetworkWriteEx.WriteObject(Vector3)`: three raw f32.
pub fn vector_arg(v: Vec3) -> Vec<u8> {
    [v.x, v.y, v.z]
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect()
}

/// `BaseEntity.ClientRPCList<uint>`: `i32 count`, then each value raw.
pub fn u32_list_arg(values: &[u32]) -> Vec<u8> {
    let mut out = (values.len() as i32).to_le_bytes().to_vec();
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}
