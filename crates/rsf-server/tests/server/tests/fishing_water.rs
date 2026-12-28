//! The bobber as a PhysX body: it falls through the surface at the speed its flight gathered, and bobs.

use std::time::Duration;

use rsf_physics::v3;

use crate::deployable::ctx::is;
use crate::entity::Transform;
use crate::weapons::fishing::bobber;

const SEA: rsf_physics::Vec3 = v3(-470.0, -0.02, -470.0);

/// Its one point's offset and its splashes are recorded calls. One test: a process holds one PhysX.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_landed_bobber_bobs_about_the_surface() {
    const START: &str = "BuoyancyPoint.Start";
    const SPLASH: &str = "Buoyancy.BuoyancyFixedUpdateBatched";
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let bob = w.resource::<crate::truth::Prefabs>().id_of("assets/prefabs/tools/fishing rod/bobber/bobber.entity.prefab").unwrap();
    let ((offset, _), (splash, _)) = (super::fishing::recorded_call(1), super::fishing::recorded_call(2));
    let calls = [(START.to_owned(), vec![offset, offset]), (SPLASH.to_owned(), vec![splash])].into();
    w.insert_resource(crate::rand::Draws::tagged(calls, &[(START.to_owned(), vec![1, u64::from(bob)])].into()));
    let player = w.spawn_empty().id();
    let from = v3(SEA.x, 2.5, SEA.z - 6.0);
    let e = bobber::spawn(w, player, from, v3(0.0, 0.0, 1.0), SEA).unwrap();
    assert!(is(w, e, "FishingBobber"));
    let mut seen = Vec::new();
    for i in 1..400 {
        sim.step(Duration::from_millis(16) * i, Vec::new());
        let t = sim.world().get::<Transform>(e).unwrap();
        seen.push((t.position, t.rotation));
    }
    let landed = seen.iter().position(|(p, _)| p.z == SEA.z).unwrap();
    let after = &seen[landed..];
    let low = after.iter().map(|(p, _)| p.y).fold(f32::MAX, f32::min);
    let high = after.iter().map(|(p, _)| p.y).fold(f32::MIN, f32::max);
    assert!(low < SEA.y - 0.2 && high > SEA.y + 0.05, "landed at frame {landed}, then between {low} and {high}");
    assert!((after[after.len() - 1].0.y - SEA.y).abs() < 1.0, "it stays afloat");
    assert!(after.iter().all(|(_, r)| r.x == 0.0 && r.z == 0.0), "it stays upright");
    let draws = sim.world().resource::<crate::rand::Draws>();
    assert!(!draws.tag_open(u64::from(bob)), "the bobber's offset is ours' own");
    assert!(draws.tag_open(1), "the bobber took another prefab's offset");
    assert!(draws.sites[SPLASH].live.is_some(), "the splash is ours' own");
}
