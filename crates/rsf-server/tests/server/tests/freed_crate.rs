//! An underwater crate on the dumped map: tied down it stays, untied it floats up.

use std::time::Duration;

use crate::deployable::ctx::Rpc;
use crate::entity::Transform;
use crate::loot::freeable::{rpc_free_crate, rpc_free_crate_timer};
use crate::math::Vec3;

const SEA: (f32, f32) = (-470.0, -470.0);
const DEPTH: f32 = -8.0;

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn an_untied_crate_floats_up_to_the_surface() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of("assets/bundled/prefabs/radtown/crate_underwater_basic.prefab").unwrap();
    let e = crate::entity::spawn::create_entity(w, prefab, Vec3::new(SEA.0, DEPTH, SEA.1), Vec3::ZERO).unwrap();
    let player = w.spawn_empty().id();
    let mut frame = 0;
    let mut run = |sim: &mut crate::Sim, seconds: f32| {
        for _ in 0..(seconds / 0.0625) as u32 {
            frame += 1;
            sim.step(Duration::from_micros(62_500) * frame, Vec::new());
        }
        sim.world().get::<Transform>(e).unwrap().position.y
    };
    let rpc = |key| Rpc { player, target: e, key, args: &[] };
    run(&mut sim, 2.0);
    rpc_free_crate_timer(sim.world_mut(), &rpc("FreeableLootContainer.RPC_FreeCrateTimer")).unwrap();
    assert_eq!(run(&mut sim, 6.0), DEPTH, "tied down it stays");
    rpc_free_crate(sim.world_mut(), &rpc("FreeableLootContainer.RPC_FreeCrate")).unwrap();
    let y = run(&mut sim, 30.0);
    assert!((-0.8..0.5).contains(&y), "it bobs at {y}");
}
