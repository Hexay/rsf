use std::collections::HashSet;
use std::sync::Arc;

use capdiff::names::Names;
use capdiff::session::{Pkt, Session};
use rsf_net::{Direction, Entities, GiveUserInformation, Packet};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, Entity};
use rsf_proto::generated::unityengine::Vector3;

use super::{RESERVED7, Track, tracks};
use crate::plan::{Life, Plan};
use crate::snapshot_viewers::viewers;

const CAR: u32 = 7;
const UID: u64 = 200;

fn pkt(t: f64, conn: u64, dir: Direction, packet: Packet) -> Pkt {
    Pkt { t, dir, ty: String::new(), len: 0, raw: Vec::new(), decoded: Some(Arc::new(packet)), shared: false, label: String::new(), unheard: false, frame_t: None, frame_time: None, frame_stamped: false, send_time: None, conn }
}

/// The car's snapshot at a time to a connection: its x, asleep.
type Seen = (f64, u64, f32, bool);

fn car(&(t, conn, x, asleep): &Seen) -> Pkt {
    let flags = if asleep { RESERVED7 } else { 0 };
    let entity = Entity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(UID), group: 42, prefab_id: CAR })),
        base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x, y: 0.0, z: 0.0 }, flags, ..Default::default() })),
        ..Default::default()
    };
    pkt(t, conn, Direction::ServerToClient, Packet::Entities(Box::new(Entities { num: 0, entity })))
}

fn session(conn: u64, packets: Vec<Pkt>) -> Session {
    Session { conn, start: 0.0, userid: conn + 700, own_id: None, packets, notes: Vec::new() }
}

/// The car's track, as seen by players 701 and 702 on connections 1 and 2.
fn track(snapshots: &[Seen]) -> Track {
    let user = |conn| pkt(0.0, conn, Direction::ClientToServer, Packet::GiveUserInformation(Box::new(GiveUserInformation { userid: conn + 700, ..Default::default() })));
    let own = |conn| session(conn, snapshots.iter().filter(|s| s.1 == conn).map(car).collect());
    let seen = viewers([own(1), own(2)].iter());
    let packets = [user(1), user(2)].into_iter().chain(snapshots.iter().map(car)).collect();
    let plan = Plan { session: session(1, packets), ready: 0.0, join: Vec::new(), lives: Vec::new() };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 0.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([(CAR, "assets/content/vehicles/modularcar/2module_car_spawned.entity.prefab".to_owned())]);
    tracks(&plan, &life, &names, (&HashSet::from([UID]), &HashSet::new()), &[], &seen).remove(0)
}

#[test]
fn a_snapshot_step_names_the_player_it_went_to() {
    let t = track(&[(1.0, 1, 0.0, false), (1.0, 2, 0.0, false), (5.0, 2, 1.0, false), (8.0, 1, 2.0, false)]);
    assert_eq!(t.steps.iter().map(|s| (s.t, s.viewer)).collect::<Vec<_>>(), [(5.0, 702), (8.0, 701)]);
}

/// accept-more-v4 #45: the send after a flip repeated the flags to four viewers, up to 32 ms apart.
#[test]
fn a_flap_is_pinned_once_for_all_its_viewers() {
    let both = |t, asleep| [(t, 1, 0.0, asleep), (t + 0.01, 2, 0.0, asleep)];
    let seen = [both(1.0, false), both(2.0, true), both(2.12, true), both(2.24, true)].concat();
    assert_eq!(track(&seen).stationary,[(1.0, false), (2.0, true), (2.12, true), (2.24, true)]);
}

#[test]
fn a_vine_swings_by_itself() {
    assert!(!super::is_tracked("assets/prefabs/building/swinging.vine/vineswingmountable.prefab"));
    assert!(super::is_tracked("assets/prefabs/deployable/hot air balloon/hotairballoon.prefab"));
}
