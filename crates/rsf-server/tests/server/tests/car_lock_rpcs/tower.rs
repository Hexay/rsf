//! `SiegeTower.SV_RequestRaise`: only a tipped-over tower takes the raise command.

use super::*;
use crate::base::flags::{self, RESERVED16, RESERVED18};
use crate::vehicle::siege_raise::Raise;

const RAISE: &str = "SiegeTower.SV_RequestRaise";

impl Car {
    fn tower(&mut self, tilt: f32) -> Entity {
        let w = self.world();
        let e = crate::entity::spawn::spawn_prefab(w, TOWER, Vec3::new(5.0, 1.0, 5.0), Vec3::new(tilt, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, e);
        self.h.advance(Duration::from_millis(200));
        e
    }

    fn raising(&mut self, tower: Entity) -> bool {
        self.world().get::<Raise>(tower).unwrap().wanted
    }
}

#[test]
fn a_tower_on_its_side_takes_the_raise_command() {
    let mut c = Car::locked();
    let e = c.tower(90.0);
    assert!(flags::has(c.world(), e, RESERVED16) && !flags::has(c.world(), e, RESERVED18));
    c.at(FAR);
    c.send(e, RAISE, None);
    assert!(!c.raising(e), "MaxDistance(3)");
    c.at(NEAR);
    c.send(e, RAISE, None);
    assert!(c.raising(e));
}

#[test]
fn a_leaning_or_standing_tower_does_not() {
    let mut c = Car::locked();
    for (tilt, tipping) in [(0.0, false), (70.0, true)] {
        let e = c.tower(tilt);
        assert_eq!((flags::has(c.world(), e, RESERVED16), flags::has(c.world(), e, RESERVED18)), (false, tipping));
        c.send(e, RAISE, None);
        assert!(!c.raising(e));
    }
}
