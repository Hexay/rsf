use rsf_net::{
    DestroyMode, Entities, EntityDestroy, EntityPosition, GroupEnter, GroupLeave, UNORDERED,
};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, BasePlayer};

use super::*;

const ME: u64 = 7656;

fn snapshot(id: u64, group: u32, userid: Option<u64>) -> Packet {
    Packet::Entities(Box::new(Entities {
        num: UNORDERED,
        entity: Entity {
            base_networkable: Some(Box::new(BaseNetworkable {
                uid: NetworkableId(id),
                group,
                prefab_id: 99,
            })),
            base_entity: Some(Box::new(BaseEntity {
                pos: Vector3 {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                },
                ..BaseEntity::default()
            })),
            base_player: userid.map(|u| {
                Box::new(BasePlayer {
                    userid: u,
                    name: Some("bot".into()),
                    player_flags: player_flags::SLEEPING,
                    ..BasePlayer::default()
                })
            }),
            ..Entity::default()
        },
    }))
}

#[test]
fn tracks_own_player_and_visibility() {
    let mut c = EntityCache::new(ME);
    assert!(c.apply(&Packet::GroupEnter(Box::new(GroupEnter(5)))));
    c.apply(&snapshot(10, 5, Some(ME)));
    c.apply(&snapshot(11, 5, None));
    c.apply(&snapshot(12, 6, Some(1)));
    assert_eq!(c.len(), 3);
    assert_eq!(c.players().count(), 2);
    let own = c.own_player().unwrap();
    assert_eq!(own.id, 10);
    assert_eq!(own.player.as_ref().unwrap().flags, player_flags::SLEEPING);

    let to = Vector3 {
        x: 4.0,
        y: 5.0,
        z: 6.0,
    };
    c.apply(&Packet::EntityPosition(Box::new(EntityPosition {
        id: 11,
        position: to.clone(),
        ..EntityPosition::default()
    })));
    assert_eq!(c.get(11).unwrap().pos, to);

    c.apply(&Packet::GroupLeave(Box::new(GroupLeave(5))));
    assert!(c.get(11).is_none(), "group members go with the group");
    assert!(c.own_player().is_some(), "our own player is never dropped");
    assert_eq!(c.groups(), 0);

    c.apply(&Packet::EntityDestroy(Box::new(EntityDestroy {
        id: 10,
        mode: DestroyMode::NONE,
    })));
    assert!(c.own_player().is_none());
    assert!(!c.apply(&Packet::QueueUpdate(Box::default())));
}
