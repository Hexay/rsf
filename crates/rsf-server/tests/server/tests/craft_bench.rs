//! Workbench levels: a bench entity's `TriggerWorkbench` box around the player's server collider
//! sets Workbench1..3 and `RPC_SetActiveWorkbench`, unlocks higher blueprints and speeds lower
//! ones up (`GetScaledDuration`: one level over ×0.5, two ×0.25).

use rsf_physics::{Collider, Geom, v3};

use super::craft_fixture::*;
use super::harness::*;
use crate::craft::workbench::{RPC_SET_ACTIVE_WORKBENCH, WORKBENCH_FLAGS};
use crate::entity::player::Player;
use crate::entity::spawn::spawn_prefab;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::moves::MAIN;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::truth::components::TriggerBox;
use crate::truth::{PrefabInfo, Prefabs};
use rsf_physics::layers::layer::PLAYER_SERVER;

const WORKBENCH1: u32 = 2_561_955_800;
const WORKBENCH2: u32 = 601_265_145;

/// `prefabs` plus the tier 1 (trigger from the built-in table) and tier 2 (trigger from
/// components.json) workbenches.
pub fn with_workbenches(prefabs: &Prefabs) -> Prefabs {
    let bench = |id: u32, level: i32, trigger: Option<TriggerBox>| {
        let mut p = PrefabInfo {
            id,
            path: format!("assets/prefabs/deployable/workbench{level}.deployed.prefab"),
            type_name: "Workbench".into(),
            chain: [
                "Workbench",
                "StorageContainer",
                "BaseCombatEntity",
                "BaseEntity",
            ]
            .map(String::from)
            .to_vec(),
            bounds: Some(rsf_physics::vanilla::Bounds {
                center: v3(0.0, 0.5, 0.0),
                extents: v3(1.0, 0.5, 0.5),
            }),
            ..Default::default()
        };
        p.fields.workbench_level = Some(level);
        p.components.workbench_trigger = trigger;
        p
    };
    let tier2 = TriggerBox {
        center: v3(0.0, 1.086, 0.8),
        size: v3(3.35, 2.116, 2.354),
        rotation: rsf_physics::Quat::IDENTITY,
    };
    Prefabs::new(prefabs.iter().cloned().chain([
        bench(WORKBENCH1, 1, None),
        bench(WORKBENCH2, 2, Some(tier2)),
    ]))
}

/// A bench 1 m behind the player (its trigger box reaches ~2 m in front of it) and the
/// player's server capsule, then one Network run.
fn at_bench(c: &mut Crafter, prefab: u32) -> (u64, Vec<crate::net::NetCommand>) {
    let p = c.pos;
    let w = c.h.sim.world_mut();
    let e = spawn_prefab(
        w,
        prefab,
        Vec3::new(p.x, p.y, p.z - 1.0),
        Vec3::ZERO,
        Vec3::new(1.0, 1.0, 1.0),
    )
    .unwrap();
    let bench = w.get::<Networkable>(e).unwrap().id.0;
    w.resource::<Physics>().world.add_dynamic(Collider {
        geom: Geom::Capsule {
            a: v3(p.x, p.y + 0.5, p.z),
            b: v3(p.x, p.y + 1.3, p.z),
            radius: 0.5,
            physx: None,
        },
        layer: PLAYER_SERVER,
        owner: A_ID,
        px: None,
    });
    let out = c.h.advance(NET);
    (bench, out)
}

fn flags(c: &Crafter) -> i32 {
    let w = c.h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(A_ID)];
    w.get::<Player>(e).unwrap().flags
}

fn active_bench_rpcs(out: &[crate::net::NetCommand]) -> Vec<u64> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            rsf_net::Packet::RpcMessage(r) if r.name_id == RPC_SET_ACTIVE_WORKBENCH => {
                Some(u64::from_le_bytes(r.args[..8].try_into().unwrap()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_level_1_blueprint_needs_a_tier_1_bench_in_reach() {
    let mut c = crafter();
    c.give(WOOD, 100, MAIN);
    let out = c.console(&add(HATCHET, 1));
    assert_eq!(replies(&out), ["You can't craft this item"]);
    let (bench, out) = at_bench(&mut c, WORKBENCH1);
    assert_eq!(active_bench_rpcs(&out), [bench]);
    assert_eq!(
        flags(&c) & (WORKBENCH_FLAGS[0] | WORKBENCH_FLAGS[1]),
        WORKBENCH_FLAGS[0]
    );
    let out = c.console(&add(HATCHET, 1));
    assert!(replies(&out).is_empty(), "{:?}", replies(&out));
    // GetCraftTime: min(30, 5 + 10 × max(1, 1)) = 15; the bench is not above the blueprint.
    let log = c.run(0.2);
    assert!(
        log.iter()
            .any(|(_, l)| l == r#"note.craft_start "1" "15" "1""#),
        "{log:?}"
    );
}

#[test]
fn leaving_the_trigger_clears_the_level_and_the_active_bench() {
    let mut c = crafter();
    let (bench, _) = at_bench(&mut c, WORKBENCH1);
    let w = c.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(bench)];
    crate::entity::kill::kill(w, e);
    let out = c.h.advance(NET);
    assert_eq!(active_bench_rpcs(&out), [0]);
    assert_eq!(flags(&c) & WORKBENCH_FLAGS[0], 0);
}

#[test]
fn a_player_who_leaves_the_game_at_a_bench_sleeps_without_its_level() {
    let mut c = crafter();
    at_bench(&mut c, WORKBENCH1);
    assert_ne!(flags(&c) & WORKBENCH_FLAGS[0], 0);
    c.h.disconnect(1);
    c.h.advance(NET);
    let asleep = crate::entity::player::flags::SLEEPING;
    assert_eq!(flags(&c) & (WORKBENCH_FLAGS[0] | asleep), asleep);
}

#[test]
fn one_level_above_halves_and_two_quarter_the_craft_time() {
    let mut c = crafter();
    c.give(WOOD, 100, MAIN);
    at_bench(&mut c, WORKBENCH2);
    assert_eq!(flags(&c) & WORKBENCH_FLAGS[1], WORKBENCH_FLAGS[1]);
    c.console(&add(PLANNER, 1));
    c.console(&add(HATCHET, 1));
    let log: Vec<String> = c.run(12.0).into_iter().map(|(_, l)| l).collect();
    let starts: Vec<&String> = log.iter().filter(|l| l.contains("craft_start")).collect();
    assert_eq!(
        starts,
        [
            r#"note.craft_start "1" "3.75" "1""#,
            r#"note.craft_start "2" "7.5" "1""#
        ]
    );
}
