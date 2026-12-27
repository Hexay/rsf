//! Deployables and seeds through `DoPlace` on the fixture, and `BuildingManager` ids: a workbench
//! on the terrain, a wooden door in a doorway, hemp seeds, and two buildings merged by a
//! foundation between them and split again when it goes.

use rsf_physics::{Vec3, v3 as pv3};

use super::building::{aim, aim_socket, builder, foundation, h, id_of, pose};
use super::building_fixture::*;
use super::building_harness::*;
use crate::entity::{NetId, NetIndex};

/// The terrain normal of the synthetic slope.
pub(super) fn slope_normal() -> Vec3 {
    pv3(-0.05, 1.0, 0.0).normalize_or_zero()
}

fn belt_has(b: &Builder, shortname: &str) -> bool {
    let w = b.h.sim.world();
    let id = w
        .resource::<crate::truth::ItemDefinitions>()
        .by_name(shortname)
        .unwrap()
        .itemid;
    b.amount(id) > 0
}

#[test]
fn a_workbench_deploys_on_the_terrain_and_uses_its_item() {
    let mut b = builder(0.0, 0.0, &[]);
    let held = b.hold("workbench1");
    let m = aim(&b, WORKBENCH, pv3(3.0, h(3.0), 0.0), slope_normal(), 0.0);
    let ps = b.place(held, &m);
    let wb =
        snapshot(&ps, WORKBENCH).unwrap_or_else(|| panic!("no workbench: {:?}", commands(&ps)));
    let (p, q) = pose(&wb);
    assert!((p - pv3(3.0, h(3.0), 0.0)).length() < 1e-4, "{p:?}");
    assert!(
        (q.rotate(pv3(0.0, 1.0, 0.0)) - slope_normal()).length() < 1e-3,
        "stands on the slope"
    );
    assert!(wb.workbench.is_some());
    assert_eq!(wb.base_combat.as_deref().unwrap().health, 500.0);
    assert_eq!(
        wb.decay_entity.as_deref().unwrap().building_id,
        0,
        "no block nearby"
    );
    assert!(!belt_has(&b, "workbench1"));
}

#[test]
fn a_door_hangs_in_a_doorway() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 85);
    let f = foundation(&mut b);
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let m = aim_socket(
        &b,
        DOORWAY,
        id_of(&f),
        "foundation/sockets/wall-female/1",
        fp,
        fq,
        pv3(0.0, 0.0, -1.5),
    );
    let ps = b.place(held, &m);
    let dw = snapshot(&ps, DOORWAY).unwrap_or_else(|| panic!("no doorway: {:?}", commands(&ps)));
    let (dp, dq) = pose(&dw);
    let held = b.hold("door.hinged.wood");
    let m = aim_socket(
        &b,
        DOOR,
        id_of(&dw),
        "wall.doorway/sockets/doorway-female/1",
        dp,
        dq,
        pv3(0.0, 1.0, 0.0),
    );
    let ps = b.place(held, &m);
    let door = snapshot(&ps, DOOR).unwrap_or_else(|| panic!("no door: {:?}", commands(&ps)));
    // The door's doorway socket sits where the doorway's does: same pivot.
    let (p, _) = pose(&door);
    assert!((p - dp).length() < 1e-3, "{p:?} vs {dp:?}");
    // canNpcOpen: InitializeNpcInteraction clears it on a door that can take a lock
    assert_eq!(
        door.door
            .as_deref()
            .map(|d| (d.can_npc_open, d.can_hand_open)),
        Some((false, true))
    );
    assert_eq!(door.decay_entity.as_deref().unwrap().building_id, 1);
    assert!(!belt_has(&b, "door.hinged.wood"));
}

/// The fixture with farming on (truth's plants.json), `None` without the dump.
pub(super) fn farm_builder() -> Option<Builder> {
    let plants = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947/plants.json");
    let Ok(plants) = rsf_farm::props::Plants::load(&plants) else {
        eprintln!("skipped: no plants.json (task truth)");
        return None;
    };
    let mut b = builder(0.0, 0.0, &[]);
    crate::farming::install_plants(b.h.sim.world_mut(), plants);
    Some(b)
}

#[test]
fn a_planted_seed_runs_its_updates() {
    let Some(mut b) = farm_builder() else { return };
    b.h.sim.world_mut().resource_mut::<crate::farming::FarmConvars>().0.planttick = 0.5;
    let (uid, held) = b.give("seed.hemp", 1, crate::item::moves::BELT);
    let player = b.player();
    crate::entity::inventory::update_active_item(b.h.sim.world_mut(), player, uid);
    b.place(held, &aim(&b, HEMP, pv3(2.0, h(2.0), 0.0), slope_normal(), 0.0));
    for _ in 0..30 {
        b.h.advance(std::time::Duration::from_millis(100));
    }
    let w = b.h.sim.world();
    let fm = &w.resource::<crate::farming::Farming>().0;
    let g = fm.growables.values().next().expect("the hemp is in the farm");
    // ≥ 5 RunUpdates of planttick × planttickscale (0.5 × 1) seconds each
    assert!(g.age >= 2.0, "age {}", g.age);
}

#[test]
fn seeds_plant_once_per_spot() {
    let Some(mut b) = farm_builder() else { return };
    let (uid, held) = b.give("seed.hemp", 2, crate::item::moves::BELT);
    let player = b.player();
    crate::entity::inventory::update_active_item(b.h.sim.world_mut(), player, uid);
    let m = aim(&b, HEMP, pv3(2.0, h(2.0), 0.0), slope_normal(), 0.0);
    let ps = b.place(held, &m);
    let hemp = snapshot(&ps, HEMP).unwrap_or_else(|| panic!("no hemp: {:?}", commands(&ps)));
    assert_eq!(hemp.base_combat.as_deref().unwrap().health, 10.0);
    assert_eq!(hemp.growable_entity.as_deref().unwrap().state, 0);
    assert_eq!(b.amount(-237_809_779), 1);
    let ps = b.place(held, &m);
    assert!(snapshot(&ps, HEMP).is_none(), "another plant within 0.5 m");
    assert_eq!(b.spawned(HEMP).len(), 1);
}

#[test]
fn a_foundation_between_two_buildings_merges_them_and_its_removal_splits_them() {
    // Along z the synthetic terrain is level, so neighbours share a height.
    let mut b = builder(7.0, 3.0, &[]);
    b.give_main("wood", 150);
    let e = super::building::eyes(&b);
    // `CreateBuilding.rotation` that turns the aim's yaw to 0 (local +z = world +z).
    let yaw_to = |z: f32| -(4.0 - e.x).atan2(z - e.z).to_degrees();
    let place_on_terrain = |b: &mut Builder, z: f32| {
        let held = b.hold("building.planner");
        let m = aim(
            b,
            FOUNDATION,
            pv3(4.0, h(4.0), z),
            pv3(0.0, 1.0, 0.0),
            yaw_to(z),
        );
        let ps = b.place(held, &m);
        snapshot(&ps, FOUNDATION)
            .unwrap_or_else(|| panic!("no foundation at {z}: {:?}", commands(&ps)))
    };
    let a = place_on_terrain(&mut b, 0.0);
    let c = place_on_terrain(&mut b, 6.0);
    let bid =
        |s: &rsf_proto::generated::protobuf::Entity| s.decay_entity.as_deref().unwrap().building_id;
    assert_eq!((bid(&a), bid(&c)), (1, 2));
    let (ap, aq) = pose(&a);
    let held = b.hold("building.planner");
    let m = aim_socket(
        &b,
        FOUNDATION,
        id_of(&a),
        "foundation/sockets/foundation-mid/3",
        ap,
        aq,
        pv3(0.0, 0.0, 1.5),
    );
    let ps = b.place(held, &m);
    let mid = snapshot(&ps, FOUNDATION)
        .unwrap_or_else(|| panic!("no middle foundation: {:?}", commands(&ps)));
    assert!(
        (pose(&mid).0 - pv3(4.0, h(4.0), 3.0)).length() < 1e-3,
        "{:?}",
        pose(&mid).0
    );
    let world_bid = |b: &Builder, id: u64| {
        let w = b.h.sim.world();
        let e = w.resource::<NetIndex>().0[&NetId(id)];
        w.get::<crate::building::Decay>(e).unwrap().building_id
    };
    assert_eq!(
        (
            world_bid(&b, id_of(&a)),
            world_bid(&b, id_of(&mid)),
            world_bid(&b, id_of(&c))
        ),
        (1, 1, 1)
    );
    let me = b.h.sim.world().resource::<NetIndex>().0[&NetId(id_of(&mid))];
    crate::entity::kill::kill(b.h.sim.world_mut(), me);
    let (na, nc) = (world_bid(&b, id_of(&a)), world_bid(&b, id_of(&c)));
    assert!(
        na != nc && na > 2 && nc > 2,
        "split into new buildings: {na} {nc}"
    );
}
