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

/// Three saves with a player aboard a boat: its position and parent come back out as vanilla's bytes, its angles as
/// one more `Quaternion.Euler` round trip leaves them.
#[test]
#[ignore = "needs out/botfarm/accept-boats-v4..v6, out/truth/26139947, out/physics|building|combat/26139947"]
fn vanillas_players_aboard_resave_where_they_were() {
    use rsf_proto::Message;
    for run in ["v4", "v5", "v6"] {
        let path = Path::new(OUT).join(format!("botfarm/accept-boats-{run}/r1/window.end.sav"));
        let vanilla = crate::world::sav::load(&path).unwrap();
        let sim = boot(&path);
        let ours = records(sim.world());
        let mut aboard = 0;
        for v in vanilla.entities.iter().filter(|r| crate::parent::disk::is_player(r)) {
            let o = ours.iter().find(|r| r.base_networkable.as_ref().map(|b| b.uid) == v.base_networkable.as_ref().map(|b| b.uid)).unwrap();
            let (vb, ob) = (v.base_entity.as_deref().unwrap(), o.base_entity.as_deref().unwrap());
            println!("{run} parent {:?}\n  vanilla {:?} {:?}\n  ours    {:?} {:?}", v.parent, vb.pos, vb.rot, ob.pos, ob.rot);
            assert_eq!(ob.pos.to_bytes().unwrap(), vb.pos.to_bytes().unwrap());
            assert_eq!(o.parent.as_ref().map(|p| p.to_bytes().unwrap()), v.parent.as_ref().map(|p| p.to_bytes().unwrap()));
            if v.parent.is_some() {
                aboard += 1;
                let once = crate::entity::saved::loaded_euler(crate::math::Vec3::from_proto(&vb.rot));
                assert_eq!(crate::math::Vec3::from_proto(&ob.rot), once);
            }
        }
        assert_eq!(aboard, 1);
    }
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
    let ship = crate::events::spawn(first.world_mut(), path, crate::math::Vec3::new(-400.0, 0.0, -400.0)).expect("cargo ship");
    {
        let mut s = first.world_mut().get_mut::<crate::events::cargo::CargoShip>(ship).unwrap();
        (s.dock_count, s.lifetime, s.loot_rounds_passed) = (1, 600.0, 2);
    }
    let approach = |d: &crate::events::cargo::data::CargoData| d.harbors.iter().map(|h| h.approach_node).collect::<Vec<_>>();
    let dumped = crate::events::cargo::data::CargoData::load(&Path::new(OUT).join("truth/26139947/cargo.1000.12345.json")).unwrap();
    let data = first.world().resource::<crate::events::cargo::data::CargoData>();
    assert!(data.approaches_calculated && !data.harbors.is_empty());
    assert_eq!(approach(data), approach(&dumped), "CargoShip.CalculateHarborApproachNodes");
    let plane_path = "assets/prefabs/npc/cargo plane/cargo_plane.prefab";
    let plane = crate::events::spawn(first.world_mut(), plane_path, crate::math::Vec3::new(0.0, 0.0, 0.0)).expect("cargo plane");
    {
        let mut p = first.world_mut().get_mut::<crate::events::cargo_plane::CargoPlane>(plane).unwrap();
        (p.seconds_taken, p.dropped) = (12.5, true);
    }
    let dir = Path::new(OUT).join("persist");
    std::fs::create_dir_all(&dir).unwrap();
    let ours = dir.join("m2-26139947.cargo.sav");
    std::fs::write(&ours, to_bytes(first.world()).0).unwrap();
    let want_ship = first.world().get::<crate::events::cargo::CargoShip>(ship).cloned().unwrap();
    let want_plane = *first.world().get::<crate::events::cargo_plane::CargoPlane>(plane).unwrap();
    let mut second = boot(&ours);
    let ships: Vec<_> = second.world_mut().query::<&crate::events::cargo::CargoShip>().iter(second.world()).cloned().collect();
    assert_eq!(ships.len(), 1, "the restored ship runs CargoShip.ServerInit");
    let got = (ships[0].layout, ships[0].dock_count, ships[0].lifetime, ships[0].loot_rounds_passed);
    assert_eq!(got, (want_ship.layout, 1, 600.0, 2), "CargoShip.Load");
    let planes: Vec<_> = second.world_mut().query::<&crate::events::cargo_plane::CargoPlane>().iter(second.world()).copied().collect();
    assert_eq!(planes.len(), 1);
    // Initialize re-rolls the path after Load; the drop and the progress stay
    let got = (planes[0].drop_position, planes[0].seconds_taken, planes[0].dropped);
    assert_eq!(got, (want_plane.drop_position, 12.5, true), "CargoPlane.Save/Load");
}
