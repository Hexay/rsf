//! A catapult whose `waterloggedPoint` (1.5 m over its origin) is under bigmap's pond neither reloads nor
//! fires. Without the install or the map the test passes with a note.

use super::animal_croc::visitor;
use super::livestock_live::{spawn, world_with};
use crate::base::flags::{self, RESERVED4};
use crate::entity::Transform;
use crate::vehicle::catapult::{fire, reload, reload_progress, set_reload_progress};

const CATAPULT: &str = "assets/content/vehicles/siegeweapons/catapult/catapult.entity.prefab";
const POND: (f32, f32) = (-92.0, -552.0);
const POND_LEVEL: f32 = 7.080_495_4;

#[test]
fn a_waterlogged_catapult_neither_reloads_nor_fires() {
    let Some(h) = world_with(|_| ()) else { return };
    let (mut h, player) = visitor(h, POND, 20.0);
    let w = h.sim.world_mut();
    for (origin, works) in [(-1.0, true), (-2.0, false)] {
        let e = spawn(w, CATAPULT, POND);
        w.get_mut::<Transform>(e).unwrap().position.y = POND_LEVEL + origin;
        reload::reload_start(w, player, e);
        assert_eq!(flags::has(w, e, RESERVED4), works, "reloads, its origin {origin} m from the water level");
        flags::set(w, e, RESERVED4, false);
        set_reload_progress(w, e, 1.0);
        fire::wants_fire(w, player, e);
        assert_eq!(reload_progress(w, e) == 0.0, works, "fires, its origin {origin} m from the water level");
    }
}
