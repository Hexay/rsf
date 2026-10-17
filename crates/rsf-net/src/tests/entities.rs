use rsf_proto::generated::global::{EffectData, NetworkableId};
use rsf_proto::generated::protobuf::{BaseNetworkable, Entity};

use super::golden;
use crate::{
    DestroyMode, Direction, Effect, Entities, EntityDestroy, EntityFlags, EntityPosition,
    GroupChange, GroupDestroy, GroupEnter, GroupLeave, NetError, PackedSyncVar, Packet, Payload,
    RpcMessage, SyncVar, UNORDERED, Vector3,
};

#[test]
fn entities_counter_then_entity() -> Result<(), NetError> {
    let e = Entities {
        num: 7,
        entity: Entity {
            base_networkable: Some(Box::new(BaseNetworkable {
                uid: NetworkableId(5),
                group: 2,
                prefab_id: 3,
            })),
            ..Default::default()
        },
    };
    let b = e.encode()?;
    assert_eq!(b[..5], [145, 7, 0, 0, 0]);
    assert_eq!(b[5], 0x0a, "Entity.baseNetworkable tag");
    assert_eq!(Entities::decode(&b)?, e);
    assert_eq!(UNORDERED, 0xffff_ffff);
    Ok(())
}

#[test]
fn entities_proto_stops_at_zero_key() -> Result<(), NetError> {
    // Deserialize(stream) stops at a 0x00 key; anything after it is trailing.
    assert_eq!(
        Entities::decode(&[145, 1, 0, 0, 0, 0]).map(|e| e.num),
        Ok(1)
    );
    assert_eq!(
        Entities::decode(&[145, 1, 0, 0, 0, 0, 9]),
        Err(NetError::TrailingBytes(1))
    );
    Ok(())
}

#[test]
fn entity_destroy_layout() -> Result<(), NetError> {
    golden(
        &EntityDestroy {
            id: 0x0102,
            mode: DestroyMode::GIB,
        },
        &[146, 2, 1, 0, 0, 0, 0, 0, 0, 1],
    )
}

fn pos(parent: Option<u64>) -> EntityPosition {
    EntityPosition {
        id: 9,
        position: Vector3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        },
        rotation: Vector3::default(),
        time: 0.5,
        parent,
    }
}

#[test]
fn entity_position_with_and_without_parent() -> Result<(), NetError> {
    let mut wire = vec![150, 9, 0, 0, 0, 0, 0, 0, 0];
    for f in [1.0f32, 2.0, 3.0, 0.0, 0.0, 0.0, 0.5] {
        wire.extend_from_slice(&f.to_le_bytes());
    }
    golden(&pos(None), &wire)?;
    wire.extend_from_slice(&4u64.to_le_bytes());
    golden(&pos(Some(4)), &wire)?;
    wire.pop();
    assert_eq!(
        EntityPosition::decode(&wire),
        Err(NetError::TrailingBytes(7))
    );
    Ok(())
}

#[test]
fn entity_flags_layout() -> Result<(), NetError> {
    golden(
        &EntityFlags { id: 1, flags: -1 },
        &[163, 1, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff],
    )
}

#[test]
fn group_messages() -> Result<(), NetError> {
    golden(&GroupEnter(0x0a0b), &[159, 0x0b, 0x0a, 0, 0])?;
    golden(&GroupLeave(1), &[160, 1, 0, 0, 0])?;
    golden(&GroupDestroy(1), &[148, 1, 0, 0, 0])?;
    golden(
        &GroupChange { id: 2, group: 3 },
        &[147, 2, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0],
    )
}

#[test]
fn rpc_header_and_opaque_args() -> Result<(), NetError> {
    let r = RpcMessage {
        entity: 1,
        name_id: 0xdeadbeef,
        args: vec![1, 2, 3],
    };
    golden(
        &r,
        &[149, 1, 0, 0, 0, 0, 0, 0, 0, 0xef, 0xbe, 0xad, 0xde, 1, 2, 3],
    )?;
    // Both directions share the layout.
    let b = r.encode()?;
    assert_eq!(
        Packet::decode(Direction::ClientToServer, &b)?,
        Packet::RpcMessage(Box::new(r))
    );
    assert!(RpcMessage::decode(&[149, 1, 0, 0, 0, 0, 0, 0, 0, 1]).is_err());
    Ok(())
}

#[test]
fn effect_is_effect_data() -> Result<(), NetError> {
    let e = Effect(EffectData {
        r#type: 1,
        pooledstringid: 42,
        ..Default::default()
    });
    let b = e.encode()?;
    assert_eq!(b[0], 153);
    assert_eq!(Effect::decode(&b)?, e);
    Ok(())
}

#[test]
fn sync_vars_keep_their_values_raw() -> Result<(), NetError> {
    golden(
        &SyncVar {
            entity: 1,
            var: 2,
            value: vec![9],
        },
        &[167, 1, 0, 0, 0, 0, 0, 0, 0, 2, 9],
    )?;
    golden(
        &PackedSyncVar {
            entity: 1,
            mask: 0b101,
            values: vec![7, 8],
        },
        &[168, 1, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 7, 8],
    )
}
