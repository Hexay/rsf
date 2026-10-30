//! Upkeep and decay on the building fixture: vanilla's tax brackets and group multiplier, a small
//! base's upkeep cost and protected minutes, decay damage per tick for twig/wood/stone, and
//! upkeep paid from the cupboard keeping a block whole until the wood runs out.

use std::collections::HashMap;
use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_physics::v3 as pv3;

use super::building::{aim_socket, h, id_of, pose};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::Harness;
use super::privilege::{cupboard, entity};
use super::privilege_fixture::CUPBOARD;
use crate::combat::hurt::Combat;
use crate::config::ServerConfig;
use crate::privilege::convars::UpkeepConvars;
use crate::privilege::defs::{DecayDef, DecayDefs, DecayKind, Upkeep};
use crate::privilege::{DecayState, cupboard as tcmod, decay, upkeep};

/// A builder whose convars `f` sets (ticks are forced: `decay.tick` is out of reach), with the
/// fixture prefabs' decay.json attributes.
fn builder_with(f: impl FnOnce(&mut UpkeepConvars)) -> Builder {
    let h0 = Harness::with_content(
        |c| {
            c.spawn_point = Some(([0.0, h(0.0), 0.0], Some(0.0)));
            c.upkeep.tick = 1e9;
            f(&mut c.upkeep);
        },
        content(&[]),
    );
    let mut b = Builder::new(h0);
    let block = DecayDef {
        decay: Some(DecayKind::BuildingBlock {
            is_foundation: false,
        }),
        upkeep: Some(Upkeep {
            multiplier: 1.0,
            high_wall: false,
        }),
    };
    let tc = DecayDef {
        decay: Some(DecayKind::Deployable {
            delay: 48.0,
            duration: 48.0,
            tick_override: 0.0,
            decay_indoors: false,
            heal_rate: None,
        }),
        upkeep: None,
    };
    let defs = HashMap::from([(FOUNDATION, block), (WALL, block), (CUPBOARD, tc)]);
    b.h.sim.world_mut().insert_resource(DecayDefs(defs));
    b
}

fn health(b: &Builder, e: Entity) -> f32 {
    b.h.sim.world().get::<Combat>(e).unwrap().health
}

/// Restarts `e`'s decay clock now (as if it had just ticked).
fn sync(b: &mut Builder, e: Entity) {
    let w = b.h.sim.world_mut();
    let now = w.resource::<crate::sim::SimTime>().seconds();
    w.get_mut::<DecayState>(e).unwrap().last_decay_tick = now;
}

/// One second on, then a forced `DecayTick`: the expected damage of that tick when unprotected.
fn tick(b: &mut Builder, e: Entity, duration_h: f32, max: f32) -> f32 {
    b.h.advance(Duration::from_millis(1000));
    let w = b.h.sim.world_mut();
    let s = *w.get::<DecayState>(e).unwrap();
    let now = w.resource::<crate::sim::SimTime>().seconds();
    let scale = w.resource::<ServerConfig>().upkeep.scale;
    decay::decay_tick(w, e, true);
    (now - s.last_decay_tick) * scale / (duration_h * 3600.0) * max * s.variance
}

#[test]
fn tax_brackets_and_group_multiplier_are_vanillas() {
    let cv = UpkeepConvars::default();
    assert_eq!(upkeep::tax_rate(&cv, 2, true), 0.1);
    // (15 × 0.1 + 5 × 0.15) / 20 and (15 × 0.1 + 45 × 0.15) / 60.
    assert!((upkeep::tax_rate(&cv, 20, true) - 0.1125).abs() < 1e-6);
    assert!((upkeep::tax_rate(&cv, 60, true) - 0.1375).abs() < 1e-6);
    let g = |n| tcmod::group_upkeep_multiplier(&cv, n);
    assert_eq!((g(0), g(4)), (1.0, 1.0));
    assert!((g(5) - 1.02).abs() < 1e-6 && (g(12) - 1.2).abs() < 1e-6);
    assert_eq!(g(100), 3.0, "capped at upkeep_group_max_multiplier");
}

#[test]
fn a_small_bases_upkeep_and_protected_minutes() {
    let mut b = builder_with(|_| {});
    b.give_main("wood", 300);
    let f = super::building::foundation(&mut b);
    let (tc, _) = cupboard(&mut b, &f);
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let m = aim_socket(
        &b,
        WALL,
        id_of(&f),
        "foundation/sockets/wall-female/1",
        fp,
        fq,
        pv3(0.0, 0.0, -1.5),
    );
    assert!(snapshot(&b.place(held, &m), WALL).is_some());
    let tce = entity(&b, tc).unwrap();
    // Two twig blocks at 50 wood each, bracket 0 (10%): 10 wood per upkeep period.
    let w = b.h.sim.world_mut();
    assert_eq!(upkeep::cost_amounts(w, tce), vec![(WOOD, 10.0)]);
    assert_eq!(
        upkeep::calculate_protected_minutes(w, tce),
        0.0,
        "an empty cupboard"
    );
    let mut item = crate::entity::inventory::create_item(w, "wood").unwrap();
    item.amount = 100;
    w.get_mut::<crate::loot::LootInventory>(tce)
        .unwrap()
        .0
        .insert(item)
        .unwrap();
    // 100 wood / 10 per day × 1440 minutes.
    assert_eq!(upkeep::calculate_protected_minutes(w, tce), 14400.0);
    let mut out = b.h.advance(Duration::from_millis(1100));
    out.extend(b.h.advance_updates());
    let bp = super::privilege::privilege_of(&super::harness::packets(&out, 1), tc)
        .expect("the deposit's delayed update");
    assert_eq!(bp.protected_minutes, 14400.0);
}

#[test]
fn unprotected_blocks_take_decay_damage_per_tick() {
    let mut b = builder_with(|c| c.scale = 600.0);
    b.give_main("wood", 250);
    b.give_main("stones", 300);
    let f = id_of(&super::building::foundation(&mut b));
    let e = entity(&b, f).unwrap();
    sync(&mut b, e);
    // Twig: 1 h, 10 hp; no delay, outside, no cupboard.
    let d = tick(&mut b, e, 1.0, 10.0);
    assert!(
        (health(&b, e) - (10.0 - d)).abs() < 1e-4,
        "{} vs {}",
        health(&b, e),
        10.0 - d
    );
    assert!((d - 600.0 / 3600.0 * 10.0).abs() < 0.1);
    let w = b.h.sim.world_mut();
    crate::building::hammer::change_grade_and_skin(w, e, 1, 0);
    let d = tick(&mut b, e, 3.0, 250.0);
    assert!((health(&b, e) - (250.0 - d)).abs() < 1e-3);
    crate::building::hammer::change_grade_and_skin(b.h.sim.world_mut(), e, 2, 0);
    let d = tick(&mut b, e, 5.0, 500.0);
    assert!((health(&b, e) - (500.0 - d)).abs() < 1e-3);
}

#[test]
fn upkeep_from_the_cupboard_protects_until_it_runs_out() {
    // A 1-minute upkeep period: each 600 s bought for a twig foundation costs 50 wood.
    let mut b = builder_with(|c| {
        c.scale = 600.0;
        c.upkeep_period_minutes = 1.0;
    });
    b.give_main("wood", 50);
    let fs = super::building::foundation(&mut b);
    let (tc, _) = cupboard(&mut b, &fs);
    let (e, tce) = (entity(&b, id_of(&fs)).unwrap(), entity(&b, tc).unwrap());
    let w = b.h.sim.world_mut();
    let mut item = crate::entity::inventory::create_item(w, "wood").unwrap();
    // A tick runs a hair over 1 s (600.x s bought): 101 covers two, the owed fraction carries.
    item.amount = 101;
    w.get_mut::<crate::loot::LootInventory>(tce)
        .unwrap()
        .0
        .insert(item)
        .unwrap();
    let wood = |b: &Builder| -> i32 {
        let inv =
            b.h.sim
                .world()
                .get::<crate::loot::LootInventory>(tce)
                .unwrap();
        inv.0.items.iter().map(|i| i.amount).sum()
    };
    sync(&mut b, e);
    for left in [51, 1] {
        tick(&mut b, e, 1.0, 10.0);
        assert_eq!((wood(&b), health(&b, e)), (left, 10.0), "protected");
    }
    let d = tick(&mut b, e, 1.0, 10.0);
    assert!(
        (health(&b, e) - (10.0 - d)).abs() < 1e-4,
        "decays once unpaid"
    );
    assert_eq!(wood(&b), 0, "the owed upkeep takes what is left");
}
