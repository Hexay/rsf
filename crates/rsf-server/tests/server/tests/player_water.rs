//! `player_water::factor` on the real map: the sea covers a player outside an underwater lab and
//! none inside one, at every lab volume of vanilla's scene dump (envvolumes).

use std::path::Path;

use rsf_physics::{Vec3 as PVec3, Volume, v3};

use crate::conn::auth::DevAuth;
use crate::world::player_water::factor;
use crate::{ServerConfig, Sim};

pub(super) const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");

pub(super) fn boot() -> Sim {
    boot_with(|_| {})
}

pub(super) fn boot_with(edit: impl FnOnce(&mut ServerConfig)) -> Sim {
    let out = Path::new(OUT);
    let mut c = ServerConfig::new(out.join("m2-26139947/proceduralmap.1000.12345.289.map"));
    c.truth = out.join("truth/26139947");
    let staged = std::env::var("RSF_WORLD_COLLIDERS").map(Into::into);
    c.colliders = Some(staged.unwrap_or_else(|_| out.join("physics/26139947/colliders5.bin")));
    edit(&mut c);
    let (map, content, combat) = crate::runtime::load_world(&c).unwrap();
    let mut sim = Sim::new(c, map, Box::new(DevAuth::default()), content);
    sim.world_mut().insert_resource(combat);
    sim
}

/// The dump's volume positions whose types hold `name`.
fn volumes(name: &str) -> Vec<PVec3> {
    let text = std::fs::read_to_string(Path::new(OUT).join("truth/26139947/envvolumes.1000.12345.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let f = |x: &serde_json::Value| f32::from_bits(u32::from_str_radix(x.as_str().unwrap(), 16).unwrap());
    let of_type = |x: &&serde_json::Value| x["typeNames"].to_string().contains(name);
    v["volumes"].as_array().unwrap().iter().filter(of_type).map(|x| v3(f(&x["position"][0]), f(&x["position"][1]), f(&x["position"][2]))).collect()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947 with its .wvis"]
fn a_lab_keeps_the_sea_out() {
    let mut sim = boot();
    let w = sim.world_mut();
    let phys = w.resource::<crate::physics::Physics>().clone();
    let labs = volumes("UnderwaterLab");
    assert!(!labs.is_empty());
    let open: Vec<&PVec3> = labs.iter().filter(|&&center| !phys.world.water_ignored(&Volume::Sphere { center, radius: 0.01 })).collect();
    assert!(open.is_empty(), "{} of {} lab volumes let the water in: {open:?}", open.len(), labs.len());
    let e = w.spawn_empty().id();
    for &p in &labs {
        assert_eq!(factor(w, e, p), Some(0.0), "{p:?}");
    }
    let sea = labs.iter().find(|p| p.y < -20.0).map(|p| v3(p.x, -3.0, p.z)).unwrap();
    assert_eq!(factor(w, e, sea), Some(1.0));
    assert_eq!(factor(w, e, v3(sea.x, 5.0, sea.z)), Some(0.0));
}
