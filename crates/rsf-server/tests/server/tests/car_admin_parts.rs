//! An admin car's engine works whenever its parts arrive (`EngineStorage.OnInventoryFirstCreated`, `OnItemAddedOrRemoved`).

use std::time::Duration;

use crate::deployable::ctx;
use crate::math::Vec3;
use crate::vehicle::engine::storage::Loadout;

/// The parts come with `HandleAdminBonus` in the frame the car is spawned in, before any look at the engine.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn parts_given_in_the_spawn_frame_make_the_engine_usable() {
    let mut sim = super::player_water::boot_with(|_| {});
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of("assets/content/vehicles/modularcar/admin_prefabs/2_modules/car_2mod_01.prefab").unwrap();
    let ground = crate::world::terrain_meta_maps::height_map(w).unwrap().height(0.0, 0.0);
    let car = crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, ground + 1.0, 0.0), Vec3::ZERO).unwrap();
    crate::vehicle::modular_car::admin_bonus(w, car);
    for i in 1..=4 {
        sim.step(Duration::from_micros(62_500) * i, Vec::new());
    }
    let w = sim.world_mut();
    let modules = crate::children::children_of(w, car);
    let parts: Vec<_> = modules.into_iter().flat_map(|m| crate::children::children_of(w, m)).collect();
    let storage = parts.into_iter().find(|&s| ctx::is(w, s, "EngineStorage")).expect("no engine");
    let parts = w.get::<crate::loot::LootInventory>(storage).unwrap().0.items.len();
    let l = w.get::<Loadout>(storage).unwrap().0;
    assert_eq!(parts, 8);
    assert!(l.is_usable && l.acceleration_boost == 1.0 && l.top_speed_boost == 1.0 && l.fuel_economy_boost == 1.0, "{l:?}");
}
