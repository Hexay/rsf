//! `rsf.physx.rides`: which vehicles with a vehiclebodies.json record are simulated as plain rigid bodies.

use super::physx_player_boat::{boot, one_scene};
use crate::item_physics::physx::rides;
use crate::math::Vec3;

const ROWBOAT: &str = "assets/content/vehicles/boats/rowboat/rowboat.prefab";
const LOCOMOTIVE: &str = "assets/content/vehicles/trains/locomotive/locomotive.entity.prefab";
const ATTACK_HELI: &str = "assets/content/vehicles/attackhelicopter/attackhelicopter.entity.prefab";

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn only_helicopters_are_plain_bodies() {
    let _lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    w.resource_mut::<crate::config::ServerConfig>().physx_rides = true;
    let spawned = [ROWBOAT, LOCOMOTIVE, ATTACK_HELI].map(|path| {
        let id = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
        let data = w.resource::<crate::vehicle::conditionals::data::ModuleData>();
        assert!(data.rides.contains_key(&id), "no vehiclebodies.json record for {path}");
        crate::entity::spawn::create_entity(w, id, Vec3::new(0.0, 100.0, 0.0), Vec3::ZERO).unwrap()
    });
    let wanted = rides::wanted(w);
    assert_eq!(spawned.map(|e| wanted.contains(&e)), [false, false, true]);
}
