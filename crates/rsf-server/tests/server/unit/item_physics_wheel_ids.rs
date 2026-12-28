use bevy_ecs::prelude::*;
use rsf_server::item_physics::physx::wheel_ids::{Rig, WheelIds};

fn rig(wheels: usize) -> Rig {
    Rig { wheels, ..Rig::default() }
}

fn sidecar() -> Rig {
    Rig { wheels: 3, child_wheels: vec![1], joints: 1, child_first: false }
}

fn ids(rigs: &[Rig]) -> (WheelIds, Vec<Entity>) {
    let mut w = WheelIds::default();
    let es: Vec<Entity> = (0..rigs.len()).map(|i| Entity::from_raw_u32(u32::try_from(i).expect("few") + 1).expect("entity")).collect();
    for (i, (e, r)) in es.iter().zip(rigs).enumerate() {
        w.enter(*e, i as u64, r.clone());
    }
    (w, es)
}

#[test]
fn a_car_past_128_shapes_draws_anew_once() {
    let (mut w, e) = ids(&[rig(4), rig(4), rig(4)]);
    assert_eq!(e.iter().map(|&e| w.root(e).expect("on")[0]).collect::<Vec<_>>(), [1, 3, 5]);
    w.crossed(e[1]);
    assert_eq!(w.root(e[1]), Some(&[6][..]));
    w.step_done();
    w.crossed(e[1]);
    assert_eq!(w.root(e[1]), Some(&[6][..]), "it has its aggregate");
}

#[test]
fn the_last_wheel_switched_off_frees_the_ids_and_the_next_vehicle_takes_them_after_the_step() {
    let (mut w, e) = ids(&[rig(1), rig(1), rig(1)]);
    w.wheels(e[0], false);
    assert_eq!(w.root(e[0]), None);
    w.wheels(e[1], false);
    w.wheels(e[1], true);
    assert_eq!(w.root(e[1]), Some(&[3][..]), "nothing freed comes back before the step");
    w.step_done();
    w.wheels(e[0], true);
    assert_eq!(w.root(e[0]), Some(&[1][..]), "the last one freed first");
}

#[test]
fn a_sidecar_keeps_its_joint_and_wakes_with_its_wheels_apart() {
    let (mut w, e) = ids(&[sidecar()]);
    assert_eq!((w.root(e[0]), w.children(e[0]), w.joints(e[0])), (Some(&[1][..]), &[vec![2]][..], &[3][..]));
    w.wheels(e[0], false);
    w.step_done();
    w.wheels(e[0], true);
    assert_eq!((w.root(e[0]), w.children(e[0]), w.joints(e[0])), (Some(&[2][..]), &[vec![1]][..], &[3][..]));
}

/// tools/tap cids of ramland-6: with 5 8 6 4 0 free (first to last) and 11 ids in use, the door takes 5, the ram draws 8,
/// then 6, then keeps 4 0, and the joint is a fresh 11.
#[test]
fn a_rams_door_draws_before_its_own_wheels_and_the_joint_last() {
    let (mut w, e) = ids(&vec![rig(1); 11]);
    for i in [0, 4, 6, 8, 5] {
        w.leave(e[i]);
    }
    w.step_done();
    w.enter(e[0], 4665, Rig { wheels: 8, child_wheels: vec![2], joints: 1, child_first: true });
    assert_eq!((w.children(e[0]), w.root(e[0]), w.joints(e[0])), (&[vec![5]][..], Some(&[4, 0][..]), &[11][..]));
}

#[test]
fn a_killed_vehicle_frees_all_it_held() {
    let (mut w, e) = ids(&[sidecar(), rig(2)]);
    assert_eq!(w.root(e[1]), Some(&[4][..]));
    w.leave(e[0]);
    assert!(!w.holds(e[0]) && w.holders() == [e[1]]);
    w.step_done();
    w.enter(e[0], 9, rig(2));
    assert_eq!(w.root(e[0]), Some(&[3][..]));
}
