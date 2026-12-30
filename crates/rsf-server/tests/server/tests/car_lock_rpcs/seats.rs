//! Who gets a seat in a locked car: the lockable cockpit's, or the open trunk module's.

use super::*;

const WANTS_MOUNT: &str = "BaseMountable.RPC_WantsMount";

impl Car {
    /// The trunk module's own seat, `side` metres right of the cockpit's.
    fn trunk_seat(&mut self, side: f32) -> Entity {
        let trunk = self.trunk;
        let w = self.world();
        let at = Vec3::new(5.0 + side, 1.0, 5.0);
        let e = crate::entity::spawn::spawn_prefab(w, SEAT, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, e);
        crate::children::parenting::set_parent(w, e, Some(trunk), 0, true, false);
        e
    }

    fn swap(&mut self) {
        self.stay(1);
        super::super::death_marker::console(&mut self.h, 1, "vehicle.swapseats");
    }

    fn on(&mut self, seat: Entity) -> bool {
        let me = self.me;
        mounted_on(self.world(), seat) == Some(me)
    }
}

#[test]
fn a_stranger_gets_no_seat_behind_the_lock() {
    let mut c = Car::locked();
    let (seat, back) = (c.seat, c.trunk_seat(0.5));
    for asked in [seat, back] {
        c.send(asked, WANTS_MOUNT, None);
        assert!(!c.on(seat) && !c.on(back), "the cockpit's seat is the nearer one");
    }
}

#[test]
fn a_whitelisted_player_gets_the_seat() {
    let mut c = Car::locked();
    let (car, seat) = (c.car, c.seat);
    assert!(lock::try_add_player(c.world(), car, 7));
    c.send(seat, WANTS_MOUNT, None);
    assert!(c.on(seat));
}

#[test]
fn a_seat_swap_passes_the_lock_with_the_code_alone() {
    let mut c = Car::locked();
    let (car, seat, back) = (c.car, c.seat, c.trunk_seat(0.0));
    let me = c.me;
    crate::vehicle::mount::mount_player(c.world(), me, back, NEAR);
    c.swap();
    assert!(c.on(back) && !c.on(seat), "a stranger stays");
    assert!(lock::try_add_player(c.world(), car, 7));
    c.swap();
    assert!(c.on(seat));
}

#[test]
fn the_door_code_mounts_an_able_player_within_3_m() {
    let mut c = Car::locked();
    c.heal();
    let (car, me, seat) = (c.car, c.me, c.seat);
    assert_eq!(c.send(car, MOUNT_CODE, Some("0000")), Did::Refused);
    c.at(FAR);
    assert_eq!(c.send(car, MOUNT_CODE, Some("1234")), Did::Nothing, "MaxDistance(3)");
    assert!(!c.whitelisted());
    c.at(NEAR);
    c.world().get_mut::<Player>(me).unwrap().flags ^= WOUNDED;
    c.send(car, MOUNT_CODE, Some("1234"));
    assert!(c.whitelisted() && !c.on(seat), "the code counts, a wounded player mounts nothing");
    c.world().get_mut::<Player>(me).unwrap().flags ^= WOUNDED;
    c.send(car, MOUNT_CODE, Some("1234"));
    assert!(c.on(seat));
}
