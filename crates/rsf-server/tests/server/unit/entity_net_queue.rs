use std::collections::HashSet;

use bevy_ecs::prelude::Entity;
use rsf_server::entity::NetId;
use rsf_server::entity::net_queue::NetworkQueue;

fn ids(q: &NetworkQueue) -> Vec<u64> {
    q.iter().map(|id| id.0).collect()
}

/// Entity `i` stands for `NetId(i)`.
fn entities() -> Vec<Entity> {
    let mut w = bevy_ecs::world::World::new();
    (0..10).map(|_| w.spawn_empty().id()).collect()
}

#[test]
fn net_queue_freed_slots_refill_lifo() {
    let es = entities();
    let mut q = NetworkQueue::default();
    for i in 1..=5 {
        q.add(NetId(i));
    }
    let mut sched = HashSet::new();
    assert_eq!(q.gather(1, &mut sched, |id| Some(es[id.0 as usize])).len(), 2);
    assert_eq!(ids(&q), [3, 4, 5]);
    q.add(NetId(6));
    q.add(NetId(7));
    q.add(NetId(8));
    assert_eq!(ids(&q), [7, 6, 3, 4, 5, 8]);
    q.add(NetId(6));
    assert_eq!(q.len(), 6);
}

#[test]
fn net_queue_full_pass_clears_slots() {
    let es = entities();
    let mut q = NetworkQueue::default();
    for i in 1..=3 {
        q.add(NetId(i));
    }
    let mut sched = HashSet::new();
    assert_eq!(q.gather(5, &mut sched, |id| (id.0 != 3).then(|| es[id.0 as usize])).len(), 2);
    assert!(q.is_empty());
    q.add(NetId(4));
    q.add(NetId(5));
    assert_eq!(ids(&q), [4, 5]);
}

#[test]
fn net_queue_gone_and_scheduled_leave_uncounted() {
    let mut q = NetworkQueue::default();
    for i in 1..=6 {
        q.add(NetId(i));
    }
    let es = entities();
    let mut sched = HashSet::from([es[2]]);
    let found = q.gather(1, &mut sched, |id| (id.0 != 1).then(|| es[id.0 as usize]));
    assert_eq!(found, [es[3], es[4]]);
    assert_eq!(ids(&q), [5, 6]);
    q.add(NetId(7));
    assert_eq!(ids(&q), [7, 5, 6]);
}
