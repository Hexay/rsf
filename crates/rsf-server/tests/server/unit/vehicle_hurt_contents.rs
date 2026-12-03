use bevy_ecs::prelude::*;

use rsf_server::vehicle::hurt_contents::*;

#[test]
fn freed_slots_reused_most_recent_first() {
    let e: Vec<Entity> = (1..=5).map(|i| Entity::from_raw_u32(i).unwrap()).collect();
    let mut c = Contents::default();
    for &x in &e[..4] {
        c.enter(x, 0.0);
    }
    c.retain(|x| x != e[0] && x != e[2]);
    c.enter(e[4], 1.0);
    c.enter(e[0], 1.0);
    let order: Vec<Entity> = c.iter().map(|(x, _)| x).collect();
    assert_eq!(order, vec![e[0], e[1], e[4], e[3]]);
    c.retain(|_| false);
    c.enter(e[3], 2.0);
    c.enter(e[1], 2.0);
    assert_eq!(c.iter().map(|(x, _)| x).collect::<Vec<_>>(), vec![e[3], e[1]]);
}

#[test]
fn remove_keeps_freed_slots_when_empty() {
    let e: Vec<Entity> = (1..=3).map(|i| Entity::from_raw_u32(i).unwrap()).collect();
    let mut c = Contents::default();
    c.enter(e[0], 0.0);
    c.enter(e[1], 0.0);
    c.remove(e[0]);
    c.remove(e[1]);
    c.enter(e[2], 0.0);
    c.enter(e[0], 0.0);
    assert_eq!(c.iter().map(|(x, _)| x).collect::<Vec<_>>(), vec![e[0], e[2]]);
}

#[test]
fn set_keeps_the_slot() {
    let e: Vec<Entity> = (1..=3).map(|i| Entity::from_raw_u32(i).unwrap()).collect();
    let mut c: Contents<[f32; 3]> = Contents::default();
    for &x in &e {
        c.enter(x, [0.0; 3]);
    }
    c.set(e[0], [1.0, 2.0, 3.0]);
    c.enter(e[0], [9.0; 3]);
    assert_eq!(c.iter().collect::<Vec<_>>(), vec![(e[0], [1.0, 2.0, 3.0]), (e[1], [0.0; 3]), (e[2], [0.0; 3])]);
}
