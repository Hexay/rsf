//! A live scarecrow (real map, truth, colliders and nav mesh) that throws its beancan at a player from its own chase state.

use std::path::Path;
use std::time::Duration;

use bevy_ecs::prelude::*;

use super::harness::Harness;
use crate::entity::player::Player;
use crate::entity::{Networkable, Transform};
use crate::item_physics::physx::{PhysxBody, thrown_only};
use crate::math::Vec3;
use crate::weapons::flight::Body;

const SCARECROW: &str = "assets/prefabs/npc/scarecrow/scarecrow.prefab";
const BEANCAN: &str = "assets/prefabs/weapons/beancan grenade/grenade.beancan.deployed.prefab";
/// Open ground of the 2000 m map (`livestock_live::BARE`).
pub(super) const AT: (f32, f32) = super::livestock_live::BARE;
const FRAME: Duration = Duration::from_millis(33);
const TARGET: u64 = 100;

pub(super) fn boot() -> Harness {
    let sim = super::player_water::boot_with(|c| {
        let out = Path::new(super::player_water::OUT);
        c.map = out.join("m2-26139947-2000/proceduralmap.2000.2026.289.map");
        c.combat = Some(out.join("..").join(crate::config::DEFAULT_COMBAT));
        c.ai.prefabs = Some(out.join("../data/ai/prefabs-26139947.jsonl"));
        c.ai.navmesh = Some(out.join("m2-26139947-2000/proceduralmap.2000.2026.289.navmesh"));
        let native = std::fs::canonicalize(out).unwrap().join("../../rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so");
        c.ai.rustnative = Some(native);
        c.ai.npc_live = true;
        (c.physx, c.physx_thrown) = (false, true);
    });
    let mut h = Harness::from_sim(sim);
    thrown_only::boot(h.sim.world_mut());
    h
}

pub(super) fn ground(w: &World, x: f32, z: f32) -> Vec3 {
    Vec3::new(x, w.resource::<crate::world::WorldInfo>().height.height(x, z), z)
}

fn grenade(w: &mut World, id: u32) -> Option<Entity> {
    w.query::<(Entity, &Networkable)>().iter(w).find(|(_, n)| n.prefab_id == id).map(|(e, _)| e)
}

fn flat(a: Vec3, b: Vec3) -> f32 {
    (a.x - b.x).hypot(a.z - b.z)
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_scarecrow_throws_a_turning_beancan_at_its_target() {
    let mut h = boot();
    let at = ground(h.sim.world(), AT.0, AT.1);
    h.join(1, TARGET);
    h.wake(1, at);
    let player = super::damage_fixture::player(&h, 1);
    let w = h.sim.world_mut();
    let ids = w.resource::<crate::truth::Prefabs>();
    let (scarecrow, beancan) = (ids.id_of(SCARECROW).unwrap(), ids.id_of(BEANCAN).unwrap());
    // one chase in five wants to throw
    for k in 0..12u8 {
        let a = f32::from(k) * std::f32::consts::TAU / 12.0;
        let p = ground(w, at.x + 16.0 * a.cos(), at.z + 16.0 * a.sin());
        crate::entity::spawn::create_entity(w, scarecrow, p, Vec3::ZERO).unwrap();
    }
    let mut thrown: Option<Entity> = None;
    let mut path: Vec<(Vec3, rsf_physics::Vec3)> = Vec::new();
    for _ in 0..900 {
        h.advance(FRAME);
        let w = h.sim.world_mut();
        w.get_mut::<Transform>(player).unwrap().position = at;
        w.get_mut::<Player>(player).unwrap().health = 100.0;
        thrown = thrown.or_else(|| grenade(w, beancan));
        let Some(e) = thrown else { continue };
        let Some(b) = w.get::<Body>(e) else { break };
        assert!(path.len() < 4 || matches!(w.get::<PhysxBody>(e), Some(PhysxBody::Live { .. })), "PhysX has it");
        path.push((w.get::<Transform>(e).unwrap().position, b.angular));
    }
    assert!(path.len() > 20, "nobody threw in 30 s, or its beancan went at once: {} frames", path.len());
    let (from, spin) = (path[0].0, path[4].1);
    let last = path[path.len() - 1].0;
    let nearest = path.iter().map(|p| flat(p.0, at)).fold(f32::MAX, f32::min);
    println!("from {from:?} to {last:?} in {} frames, spin {spin:?}, nearest {nearest} m, target {at:?}", path.len());
    assert!(spin.length() > 1.0, "it turns: {spin:?}");
    assert!(flat(from, at) > 2.0, "from the thrower, {} m off", flat(from, at));
    assert!(nearest < flat(from, at) * 0.5, "it flew to its target");
}
