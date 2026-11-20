use rsf_server::persist::save_list::*;
use bevy_ecs::prelude::*;

fn order(l: &SaveList) -> Vec<Entity> {
    l.iter()
        .filter_map(|s| match s {
            Slot::Live(e) => Some(*e),
            Slot::Dormant(_) => None,
        })
        .collect()
}

#[test]
fn freed_slots_are_reused_last_freed_first_and_an_emptied_set_resets() {
    let mut w = World::new();
    let es: Vec<Entity> = (0..4).map(|_| w.spawn_empty().id()).collect();
    let mut l = SaveList::default();
    for &e in &es {
        l.add(Slot::Live(e));
    }
    l.remove(es[1]);
    l.remove(es[2]);
    let a = w.spawn_empty().id();
    let b = w.spawn_empty().id();
    l.add(Slot::Live(a));
    l.add(Slot::Live(b));
    assert_eq!(order(&l), vec![es[0], b, a, es[3]]);
    for e in [es[0], a, b, es[3]] {
        l.remove(e);
    }
    assert!(l.is_empty());
    l.add(Slot::Live(es[2]));
    assert_eq!(order(&l), vec![es[2]]);
}
