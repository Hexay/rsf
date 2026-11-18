//! Our save of a restored vanilla world against vanilla's own save of it: out/m2-26139947's
//! `.sav` loaded exactly as the server starts (`runtime::load_world`), saved at once, compared
//! record by record; every difference class must be one named in `KNOWN`. Then save → load →
//! save is byte-identical. Results: docs/server/PERSISTENCE.md.

use std::path::{Path, PathBuf};

use crate::conn::auth::DevAuth;
use crate::persist::compare::compare;
use crate::persist::write::{records, to_bytes};
use crate::{ServerConfig, Sim};

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");

/// `(type, field path prefix, why)`: the differences vanilla's save and ours are known to have.
const KNOWN: &[(&str, &str, &str)] = &[
    (
        "EnvSync",
        "environment.engine_time",
        "RealTimeSinceStartup of the saving server: vanilla's ran 245 s, ours saves at start",
    ),
    (
        "HarborCraneContainerPickup",
        "harbor_crane.time",
        "GetNetworkTime of the saving server, as engine_time",
    ),
];

fn cfg(save: &Path) -> ServerConfig {
    let out = Path::new(OUT);
    let mut c = ServerConfig::new(out.join("m2-26139947/proceduralmap.1000.12345.289.map"));
    c.save = Some(save.to_path_buf());
    c.truth = out.join("truth/26139947");
    c.colliders = Some(out.join("physics/26139947/colliders5.bin"));
    c.building = Some(out.join("building/26139947/placement.json"));
    c.combat = Some(out.join("combat/26139947/combat.json"));
    c
}

fn boot(save: &Path) -> Sim {
    let cfg = cfg(save);
    let (map, content, combat) = crate::runtime::load_world(&cfg).unwrap();
    let mut sim = Sim::new(cfg, map, Box::new(DevAuth::default()), content);
    sim.world_mut().insert_resource(combat);
    sim
}

fn type_of(sim: &Sim) -> impl Fn(u32) -> String + '_ {
    |p| {
        sim.world()
            .resource::<crate::truth::Prefabs>()
            .get(p)
            .map_or("?".into(), |i| i.type_name.clone())
    }
}

fn vanilla_save() -> PathBuf {
    Path::new(OUT).join("m2-26139947/proceduralmap.1000.12345.289.sav")
}

#[test]
#[ignore = "needs out/m2-26139947 (tools/map-sav.ps1), out/truth/26139947, out/physics|building|combat/26139947"]
fn our_save_of_vanillas_world_matches_vanillas_save() {
    let path = vanilla_save();
    let vanilla = crate::world::sav::load(&path).unwrap();
    let sim = boot(&path);
    let ours = records(sim.world());
    let r = compare(&vanilla.entities, &ours, type_of(&sim));
    let load = sim.world().resource::<crate::entity::saved::LoadReport>();
    println!(
        "restored {} dormant {}\n{}",
        load.total_spawned(),
        load.total_deferred(),
        r.summary()
    );
    let unknown: Vec<_> = r
        .classes()
        .into_keys()
        .filter(|(t, p)| !KNOWN.iter().any(|(kt, kp, _)| kt == t && p.starts_with(kp)))
        .collect();
    assert!(unknown.is_empty(), "unexplained: {unknown:?}");
    assert!(r.only_a.is_empty() && r.only_b.is_empty(), "records differ");
    assert!(r.same_order, "save-list order");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/physics|building|combat/26139947"]
fn a_restored_vanilla_world_resaves_byte_identical() {
    let first = boot(&vanilla_save());
    let (bytes, n) = to_bytes(first.world());
    let dir = Path::new(OUT).join("persist");
    std::fs::create_dir_all(&dir).unwrap();
    let ours = dir.join("m2-26139947.resave.sav");
    std::fs::write(&ours, &bytes).unwrap();
    let second = boot(&ours);
    let (again, m) = to_bytes(second.world());
    let r = compare(&records(first.world()), &records(second.world()), type_of(&second));
    println!("{n} then {m} records\n{}", r.summary());
    assert!(r.identical(), "round trip differs");
    assert_eq!(again, bytes, "byte for byte");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/physics|building|combat/26139947"]
fn a_saved_cargo_ship_restores() {
    // its ServerInit reads CargoData, loaded before the save's entities init (vehicles26's panic)
    let mut first = boot(&vanilla_save());
    let path = "assets/content/vehicles/boats/cargoship/cargoshiptest.prefab";
    crate::events::spawn(first.world_mut(), path, crate::math::Vec3::new(-400.0, 0.0, -400.0)).expect("cargo ship");
    let dir = Path::new(OUT).join("persist");
    std::fs::create_dir_all(&dir).unwrap();
    let ours = dir.join("m2-26139947.cargo.sav");
    std::fs::write(&ours, to_bytes(first.world()).0).unwrap();
    let mut second = boot(&ours);
    let ships = second.world_mut().query::<&crate::events::cargo::CargoShip>().iter(second.world()).count();
    assert_eq!(ships, 1, "the restored ship runs CargoShip.ServerInit");
}
