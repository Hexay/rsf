//! Our save of a restored vanilla world against vanilla's own save of it: out/m2-26139947's
//! `.sav` loaded exactly as the server starts (`runtime::load_world`), saved at once, compared
//! record by record with what vanilla's own load and save make of it (`persist::reload`); every other
//! difference class must be one named in `KNOWN`. Results: docs/server/PERSISTENCE.md.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::conn::auth::DevAuth;
use crate::persist::compare::{compare, flatten};
use crate::persist::reload;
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

fn cfg(map: &Path, save: &Path) -> ServerConfig {
    let out = Path::new(OUT);
    let mut c = ServerConfig::new(map.to_path_buf());
    c.save = Some(save.to_path_buf());
    c.truth = out.join("truth/26139947");
    c.colliders = Some(out.join("physics/26139947/colliders5.bin"));
    c.building = Some(out.join("building/26139947/placement.json"));
    c.combat = Some(out.join("combat/26139947/combat.json"));
    c
}

fn boot(save: &Path) -> Sim {
    boot_on(&Path::new(OUT).join("m2-26139947/proceduralmap.1000.12345.289.map"), save)
}

fn boot_on(map: &Path, save: &Path) -> Sim {
    let cfg = cfg(map, save);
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
    let mut ours = records(sim.world());
    let start = reload::Start { epoch: crate::persist::epoch_at(sim.world(), 0.0), wipe_id: vanilla.extra.and_then(|x| x.wipe_id) };
    let mut want = reload::reloaded(sim.world(), &start, &vanilla.entities);
    for (uid, was, now) in reload::dungeon_draws(sim.world(), &mut want, &ours) {
        assert!((was..=was + 60.0).contains(&now), "dungeon {uid}: HalloweenDungeon.cs:144 draws 0 to 60 s, not {was} to {now}");
    }
    let r = compare(&want, &ours, type_of(&sim));
    let load =sim.world().resource::<crate::entity::saved::LoadReport>();
    println!(
        "restored {} dormant {}\n{}",
        load.total_spawned(),
        load.total_deferred(),
        r.summary()
    );
    assert!(r.only_a.is_empty() && r.only_b.is_empty(), "records differ");
    assert!(r.same_order, "save-list order");
    let unknown = unexplained(&r);
    // the check sees a rotation one bit off and a field left out
    let turned = ours.iter_mut().filter_map(|e| e.base_entity.as_deref_mut()).find(|b| b.rot.y != 0.0).unwrap();
    turned.rot.y = f32::from_bits(turned.rot.y.to_bits() + 1);
    ours.iter_mut().find_map(|e| e.rc_entity.as_mut()).unwrap().password = None;
    let broken = unexplained(&compare(&want, &ours, type_of(&sim)));
    for path in ["base_entity.rot.y", "rc_entity.password"] {
        let n = |all: &[(String, String)]| all.iter().filter(|(_, p)| p == path).count();
        assert_eq!(n(&broken), n(&unknown) + 1, "{path}");
    }
    assert!(unknown.is_empty(), "unexplained: {unknown:?}");
}

fn unexplained(r: &crate::persist::compare::Report) -> Vec<(String, String)> {
    r.classes().into_keys().filter(|(t, p)| !KNOWN.iter().any(|(kt, kp, _)| kt == t && p.starts_with(kp))).collect()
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
    let resaved = records(second.world());
    let mut want = reload::reloaded(second.world(), &reload::Start::default(), &records(first.world()));
    for (uid, was, now) in reload::dungeon_draws(second.world(), &mut want, &resaved) {
        assert!((was..=was + 60.0).contains(&now), "dungeon {uid}: {was} to {now}");
    }
    let r = compare(&want, &resaved, type_of(&second));
    println!("{n} then {m} records\n{}", r.summary());
    assert!(r.identical(), "round trip differs");
    assert_eq!(again, reload::to_sav(second.world(), &want), "byte for byte");
}

/// `Epoch.Current` of a det run's first frame (its shopkeepers' `timeBorn`).
const DET_EPOCH: u32 = 1_767_229_200;

/// What the seconds between load and save change again: NPCs wake after 3 s and land, the deep sea's countdown runs, bodies
/// settle and animals walk.
const RAN: &[(&[&str], &str)] = &[
    (&["NPCMissionProvider", "NPCShopKeeper", "NPCSimpleMissionProvider", "VehicleVendor"], "base_player.player_flags"),
    (&["NPCMissionProvider", "NPCShopKeeper", "NPCSimpleMissionProvider", "VehicleVendor"], "base_player.model_state.flags"),
    (&["DeepSeaManager"], "base_entity.sync_vars"),
    (&["BaseCorpse", "Bike", "HotAirBalloon", "ModularCar", "MotorRowboat", "RidableHorse", "Sheep"], "base_entity.rot"),
];

/// The model against vanilla alone:a det run boots from `world.sav` and saves `det-end.sav` seconds later.
#[test]
#[ignore = "needs out/regress/det-q-io-small and det-vehicle-drive, out/m2-26139947, out/truth/26139947, out/physics|building|combat/26139947"]
fn the_model_of_vanillas_load_makes_vanillas_next_save() {
    // for the prefabs' truth alone
    let sim = boot(&vanilla_save());
    let mut all_wrong = Vec::new();
    for run in ["det-q-io-small", "det-vehicle-drive"] {
        let dir = Path::new(OUT).join("regress").join(run);
        let saved = crate::world::sav::load(&dir.join("world.sav")).unwrap();
        let end = crate::world::sav::load(&dir.join("det-end.sav")).unwrap().entities;
        let start = reload::Start { epoch: DET_EPOCH, wipe_id: saved.extra.and_then(|x| x.wipe_id) };
        let model = reload::reloaded(sim.world(), &start, &saved.entities);
        let fields = |all: &[_]| -> HashMap<u64, BTreeMap<String, String>> { all.iter().map(|e| (reload::uid(e), flatten(&format!("{e:?}")))).collect() };
        let (was, end) = (fields(&saved.entities), fields(&end));
        let r = compare(&saved.entities, &model, type_of(&sim));
        let types: HashMap<u64, String> = saved.entities.iter().map(|e| (reload::uid(e), type_of(&sim)(e.base_networkable.as_ref().unwrap().prefab_id))).collect();
        let (mut same, mut kept, mut wrong) = (0, 0, BTreeMap::<(bool, String, String), Vec<String>>::new());
        let predicted: HashMap<(u64, &str), Option<&String>> = r.differ.iter().flat_map(|(u, _, f)| f.iter().map(|(p, _, now)| ((*u, p.as_str()), now.as_ref()))).collect();
        for (uid, was) in &was {
            let Some(end) = end.get(uid) else { continue };
            let paths: std::collections::BTreeSet<&String> = was.keys().chain(end.keys()).chain(r.differ.iter().filter(|d| d.0 == *uid).flat_map(|d| d.2.iter().map(|f| &f.0))).collect();
            for path in paths {
                let model = predicted.get(&(*uid, path.as_str()));
                let want = model.copied().unwrap_or_else(|| was.get(path));
                match (want == end.get(path), model.is_some()) {
                    (true, true) => same += 1,
                    (true, false) => kept += 1,
                    (false, changed) => wrong.entry((changed, types[uid].clone(), path.clone())).or_default().push(format!("{uid}: saved {:?}, model {want:?}, vanilla {:?}", was.get(path), end.get(path))),
                }
            }
        }
        println!("MODEL {run}: {same} changed fields as vanilla's, {kept} unchanged as vanilla's");
        for ((changed, ty, path), v) in &wrong {
            println!("MODEL {run} {} {ty} {path}: {} ({})", if *changed { "WRONG" } else { "UNCHANGED" }, v.len(), v.iter().min().unwrap());
        }
        all_wrong.extend(wrong.into_keys().filter(|(changed, ty, path)| *changed && !RAN.iter().any(|(types, p)| types.contains(&ty.as_str()) && path.starts_with(p))));
    }
    assert!(all_wrong.is_empty(), "fields the model changes otherwise than vanilla: {all_wrong:?}");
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
