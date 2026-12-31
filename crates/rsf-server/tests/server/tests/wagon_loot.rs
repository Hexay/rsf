//! A player opens a workcart's and a wagon's storage; a coupled wagon dies, or the server restarts under it.

use bevy_ecs::prelude::Entity;

use super::harness::Harness;
use super::train_couple::{COUPLED, apart, at, drive_into_it, has, wagon_of};
use super::train_drive::{Driver, aboard, both, in_cab};
use super::train_space::boot_with;
use crate::base::flags::{RESERVED2, RESERVED3};
use crate::deployable::ctx;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Transform};
use crate::item::container_flags::IS_LOCKED;
use crate::loot::source;

const MAP: &str = "m2-26139947/proceduralmap.1000.12345.289.map";
const ORE: &str = "assets/content/vehicles/trains/wagons/trainwagonunloadable.entity.prefab";
const FUEL: &str = "assets/content/vehicles/trains/wagons/trainwagonunloadablefuel.entity.prefab";
const LOW_GRADE: i32 = -946369541;
/// A wagon's couplings are 8.176 m ahead of its origin and 8.179 m behind.
const WAGONS_COUPLED: f32 = 8.176 + 8.179;

/// A client's RPC without arguments on `target`; the entity it has open then.
fn opens(d: &mut Driver, target: Entity, rpc: &str) -> Option<Entity> {
    let w = d.h.sim.world();
    let name_id = w.resource::<crate::truth::StringPool>().get(rpc);
    let m = rsf_net::RpcMessage { entity: ctx::net_id(w, target), name_id, args: vec![] };
    d.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    crate::loot::deposit::open_loot(d.h.sim.world(), d.player)
}

fn saved(d: &Driver, car: Entity) -> rsf_proto::generated::protobuf::BaseTrain {
    let info = crate::entity::save::SaveInfo::disk(0.0, 0);
    *crate::entity::save::save(d.h.sim.world(), car, info).unwrap().base_train.expect("baseTrain")
}

fn storage(d: &Driver, car: Entity, field: &str) -> Entity {
    let w = d.h.sim.world();
    let id = crate::vehicle::loot::storage_id(w, car, field).expect("a storage");
    w.resource::<NetIndex>().0[&NetId(id)]
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_player_in_the_cab_opens_the_workcarts_item_storage() {
    both(|physx| {
        let mut d = in_cab(physx, 30, 5.0, true);
        let car = d.car;
        let want = storage(&d, car, "itemStoragePrefab");
        let player = d.player;
        let w = d.h.sim.world_mut();
        // the box is 7.5 m from the seat, out of a looter's reach
        let beside = crate::entity::bounds::world_frame(w, want).0;
        w.get_mut::<Transform>(player).unwrap().position = beside.into();
        assert_eq!(opens(&mut d, car, "RPC_OpenItemStorage"), Some(want), "physx {physx}");
    });
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_fresh_wagon_is_full_and_a_player_opens_it() {
    let mut d = in_cab(false, 30, 5.0, true);
    for (path, dist) in [(ORE, 40.0), (FUEL, 65.0)] {
        let wagon = wagon_of(&mut d, path, dist, true);
        let hold = storage(&d, wagon, "storagePrefab");
        let w = d.h.sim.world();
        let c = source::get(w, None, hold).expect("an inventory");
        let (item, held) = c.items.first().map(|i| (i.itemid, c.items.iter().map(|i| i.amount).sum::<i32>())).expect("an empty wagon");
        println!("measured {path}: {held} of {item} in {} stacks", c.items.len());
        assert!(c.flags & IS_LOCKED != 0, "unlocked");
        assert!(path != FUEL || item == LOW_GRADE, "{item} in the fuel wagon");
        let sent = saved(&d, wagon);
        assert!(sent.loot_percent > 0.0 && sent.loot_percent <= 1.0, "lootPercent {}", sent.loot_percent);
        assert_eq!(sent.loot_type_index == 1001, path == FUEL, "lootTypeIndex {}", sent.loot_type_index);

        assert_eq!(opens(&mut d, wagon, "RPC_Open"), None, "opened from {} m", apart(d.at(), at(&d, wagon)));
        let beside = at(&d, wagon);
        let player = d.player;
        d.h.sim.world_mut().get_mut::<Transform>(player).unwrap().position = beside;
        assert_eq!(opens(&mut d, wagon, "RPC_Open"), Some(hold));
        let from_cab = d.at();
        d.h.sim.world_mut().get_mut::<Transform>(player).unwrap().position = from_cab;
        crate::loot::panel::clear(d.h.sim.world_mut(), player);
    }
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn an_empty_wagon_does_not_open() {
    let mut d = in_cab(false, 30, 5.0, true);
    let wagon = wagon_of(&mut d, ORE, 40.0, true);
    let hold = storage(&d, wagon, "storagePrefab");
    crate::admin::containers::with_inventory(d.h.sim.world_mut(), hold, crate::admin::containers::clear);
    let (beside, player) = (at(&d, wagon), d.player);
    d.h.sim.world_mut().get_mut::<Transform>(player).unwrap().position = beside;
    assert_eq!(opens(&mut d, wagon, "RPC_Open"), None);
    assert_eq!(saved(&d, wagon).loot_percent, 0.0);
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_coupled_wagon_dies_and_the_workcart_drives_on() {
    both(|physx| {
        let (mut d, wagon, _) = drive_into_it(physx, true);
        d.hold(0, 40);
        crate::entity::kill::kill(d.h.sim.world_mut(), wagon);
        d.hold(0, 2);
        assert!(!has(&d, d.car, RESERVED2), "still coupled");
        let saved = d.h.sim.world().get::<Restored>(d.car).unwrap().0.base_train.clone().expect("baseTrain");
        assert_eq!(saved.front_coupling_id.0, 0, "baseTrain names a dead car");
        let from = d.at();
        d.hold(0, 80);
        println!("measured physx {physx}: {} m in 80 ticks alone, {} m/s", apart(from, d.at()), d.speed());
        assert!(apart(from, d.at()) > 3.0, "it stands");
    });
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn wagons_are_coupled_again_after_a_restart() {
    both(|physx| {
        // the workcart itself is never saved (`enableSaving` off)
        let mut d = aboard(physx, 30, 5.0, true, 100);
        let near = 5.0 + COUPLED + 3.0;
        let pair = [(ORE, near + WAGONS_COUPLED + 3.0), (FUEL, near)].map(|(path, dist)| wagon_of(&mut d, path, dist, true));
        let joined = |d: &Driver| has(d, pair[0], RESERVED3) && has(d, pair[1], RESERVED2);
        d.start(1);
        for _ in 0..600 {
            d.hold(0, 1);
            if joined(&d) {
                break;
            }
        }
        assert!(joined(&d), "not coupled before");
        let loot = pair.map(|e| saved(&d, e)).map(|b| (b.loot_type_index, b.loot_percent));
        d.h.disconnect(1);
        let ids = pair.map(|e| NetId(ctx::net_id(d.h.sim.world(), e)));
        let stood = pair.map(|e| at(&d, e));
        let file = std::env::temp_dir().join(format!("rsf-train-{physx}-{}.sav", std::process::id()));
        std::fs::write(&file, crate::persist::write::to_bytes(d.h.sim.world()).0).unwrap();
        drop(d);
        let sim = boot_with(MAP, |c| {
            c.physx = physx;
            c.physx_rides = physx;
            c.save = Some(file.clone());
        });
        std::fs::remove_file(&file).unwrap();
        let mut h = Harness::from_sim(sim);
        let cars = ids.map(|id| h.sim.world().resource::<NetIndex>().0.get(&id).copied().expect("loaded"));
        for _ in 0..64 {
            h.advance(std::time::Duration::from_micros(62_500));
        }
        let w = h.sim.world();
        let now = cars.map(|e| w.get::<Transform>(e).expect("alive").position);
        println!("measured physx {physx}: moved {} and {} m over the restart", apart(stood[0], now[0]), apart(stood[1], now[1]));
        assert!(ctx::has(w, cars[0], RESERVED3) && ctx::has(w, cars[1], RESERVED2), "apart after the restart");
        let info = || crate::entity::save::SaveInfo::disk(0.0, 0);
        let kept = cars.map(|e| crate::entity::save::save(w, e, info()).unwrap().base_train.expect("baseTrain"));
        assert_eq!(kept.map(|b| (b.loot_type_index, b.loot_percent)), loot, "another load after the restart");
        assert!((apart(now[0], now[1]) - apart(stood[0], stood[1])).abs() < 0.3, "{} m apart", apart(now[0], now[1]));
    });
}
