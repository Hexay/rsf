//! Unit tests of the core-tail breadth ports: `conn::connection_queue_port`,
//! `entity::visibility::grid_port`, `occlusion::grid::grid_port`, `io::recycler_port`,
//! `notify::relationship_port`.

use rsf_server::conn::connection_queue_port::*;
use rsf_server::entity::visibility::grid_port as vg;
use rsf_server::io::recycler_port as rc;
use rsf_server::net::ConnId;
use rsf_server::occlusion::grid::grid_port as og;

fn conn(id: u64) -> QueuedConn {
    QueuedConn { id: ConnId(id), userid: 100 + id, skip_queue: false }
}

const NO_JUMP: JumpInfo = JumpInfo { developer: false, group: None };

#[test]
fn queue_joins_at_once_until_full_then_queues() {
    let mut q = ConnectionQueue::default();
    let mut fx = Vec::new();
    q.join(conn(1), NO_JUMP, 1, 0.0, &mut fx);
    assert_eq!(q.joining_count(), 1);
    assert_eq!(fx.last(), Some(&QueueEffect::JoinGame(ConnId(1))));
    fx.clear();
    q.join(conn(2), NO_JUMP, 1, 0.0, &mut fx);
    assert_eq!(q.queued(), 1);
    assert!(q.is_queued(102) && !q.is_joining(102));
    q.joined_game(ConnId(1));
    assert_eq!(q.joining_count(), 0);
}

#[test]
fn reservations_expire_and_are_found_once() {
    let mut q = ConnectionQueue::default();
    q.add_reservation(7, 60, 0.0);
    q.add_reservation(7, 60, 1.0);
    assert_eq!(q.reserved_count(), 1);
    q.cleanup_expired_reserved_slots(1000.0);
    assert_eq!(q.reserved_count(), 0);
}

#[test]
fn room_group_ids_round_trip() {
    let id = vg::room_group_id(5);
    assert!(vg::is_room_group_id(id));
    assert_eq!(vg::room_group_index(id), 5);
    assert!(!vg::is_room_group_id(vg::encode_coord(10, 20, 0)));
    assert_eq!(vg::encode_coord(1, 2, 3), (3 << 28) | (1 << 14) | 2);
}

#[test]
fn occlusion_axis_rounds_half_to_even() {
    assert_eq!(og::get_grid_axis(0.0, 0.0), 0);
    for x in [13.0, 250.0, 777.7] {
        assert_eq!(og::get_grid_axis(x, 0.0), -og::get_grid_axis(-x, 0.0), "banker's rounding is symmetric");
    }
}

#[test]
fn recycler_ids_and_flags() {
    assert_eq!(rc::weaver_id("CurrentReceivedPowergridStage"), 0);
    assert_eq!(rc::weaver_id("RecyclerTypeSyncVar"), 1);
    assert!(rc::should_invalidate_cache(1) && !rc::should_invalidate_cache(2));
    let r11 = rsf_server::base::flags::RESERVED11;
    assert!(rc::on_flags_changed(r11, 0));
    assert!(!rc::on_flags_changed(0, r11));
    use rc::SafeTrigger::*;
    assert!(rc::is_in_safe_zone(None, &[SafeZone]));
    assert!(!rc::is_in_safe_zone(Some(false), &[SafeZone]));
    assert!(!rc::is_in_safe_zone(None, &[SafeZone, Override { combat_active: true }]));
    assert!(rc::is_in_safe_zone(None, &[Override { combat_active: false }, SafeZone]));
}

#[test]
fn relationship_manager_singleton() {
    use rsf_server::notify::relationship_port::*;
    let mut w = bevy_ecs::world::World::new();
    let (a, b) = (w.spawn_empty().id(), w.spawn_empty().id());
    let mut s = ManagerState::default();
    assert!(on_enable(&mut s, a));
    assert!(!on_enable(&mut s, b));
    assert_eq!(server_instance(&s), Some(a));
    init_shared(&mut s, "server/x");
    assert_eq!(database(&s), Some("server/x/relationship.289.db"));
    assert_eq!(server_init(), Some((0.05, 5.0)));
}
