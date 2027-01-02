//! The NPCs that list their missions (`NPCSimpleMissionProvider`): one picked, accepted, done and handed in through the
//! client's RPCs, with build 26139947's missions and conversations.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use serde_json::{Value, json};

use super::car_lift_car::spawn;
use super::damage_fixture::COMBAT;
use super::missions_fixture::*;
use crate::combat::data::CombatData;
use crate::combat::{damage, hit::HitInfo};
use crate::conn::convars::ConsoleVars;
use crate::entity::player::Player;
use crate::entity::{Networkable, Transform};
use crate::gather::give::{GiveReason, create, give_split};
use crate::item::give::GiveOptions;
use crate::loot::panel::RPC_OPEN_LOOT;
use crate::math::Vec3;
use crate::npc::talking::SERVER_BEGIN_TALKING;
use crate::truth::StringPool;

const STATION: &str = "fishingvillage24x7.facepunch.com";

/// The dump's missions, each item reward ten of the test's own.
fn content(edit: impl FnOnce(&mut Vec<Value>)) -> Option<crate::sim::Content> {
    content_of(|all| {
        for m in all.iter_mut() {
            m["prerequisiteMissions"] = json!([]);
            for choice in m["defaultRewardChoices"].as_array_mut().unwrap() {
                choice["rewards"] = json!([{"RewardType": "Item", "Item": {"itemDef": "item:test.prize", "amount": 10.0, "isBP": false}}]);
            }
        }
        edit(all);
    })
}

fn talk(npc: u32) -> Option<Talk> {
    Some(Talk::beside(npc, content(|_| {})?, |_| {}))
}

fn mission(all: &mut [Value], id: u32) -> &mut Value {
    all.iter_mut().find(|m| m["$id"] == id).unwrap()
}

/// The list's entry, then its "I'll do it".
fn accept(t: &mut Talk, list: i32, node: i32, mission: u32) -> Vec<Packet> {
    t.rpc(SERVER_BEGIN_TALKING, &[]);
    t.press_with(list, 0, mission);
    let out = t.press(node, 0);
    t.think();
    out
}

/// Every mission point where the player stands.
fn arrive(t: &mut Talk) {
    let w = t.h.sim.world_mut();
    let at = w.get::<Transform>(t.me).unwrap().position;
    w.get_mut::<Player>(t.me).unwrap().missions.accepted[0].mission_points = vec![("movepos1".into(), at.into())];
    t.think();
}

fn give(t: &mut Talk, item: i32, amount: i32, reason: GiveReason) {
    let w = t.h.sim.world_mut();
    let item = create(w, item, amount).unwrap();
    give_split(w, t.me, item, reason, GiveOptions::None);
}

/// Something spawned beside the player.
fn beside(t: &mut Talk, prefab: u32, x: f32) -> Entity {
    let w = t.h.sim.world_mut();
    let at = w.get::<Transform>(t.me).unwrap().position;
    spawn(w, prefab, Vec3::new(at.x + x, at.y, at.z - 1.0), None)
}

fn rpc_id(key: &str) -> u32 {
    *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0
}

fn hand_in(t: &mut Talk) {
    let out = t.rpc(SERVER_BEGIN_TALKING, &[]);
    assert_eq!(sent(&out), Some((4, -1)));
    assert_eq!(t.amount(PRIZE), 10);
}

#[test]
fn a_boar_killed_ends_the_hunters_hunt() {
    let Some(mut t) = talk(HUNTER) else { return };
    let w = t.h.sim.world_mut();
    let combat = CombatData::from_json(COMBAT, w.resource::<StringPool>()).unwrap();
    w.insert_resource(combat);
    accept(&mut t, 10, 1, BOAR_HUNT);
    assert_eq!((t.saved().missions[0].mission_id, t.done()), (BOAR_HUNT, vec![false, false]));
    for (killer, done) in [(None, false), (Some(t.me), true)] {
        let boar = beside(&mut t, BOAR, 0.0);
        let w = t.h.sim.world_mut();
        let at: rsf_physics::Vec3 = w.get::<Transform>(boar).unwrap().position.into();
        let mut hit = HitInfo::new_damage(killer, boar, damage::BULLET, 10_000.0, at, at);
        crate::melee::on_attacked(w, boar, &mut hit);
        t.think();
        assert_eq!(t.done(), [done, false], "killed by {killer:?}");
    }
    hand_in(&mut t);
}

#[test]
fn a_mission_it_does_not_offer_ends_the_conversation() {
    let Some(mut t) = talk(HUNTER) else { return };
    t.rpc(SERVER_BEGIN_TALKING, &[]);
    t.press_with(10, 0, TACKLE);
    assert!(t.h.sim.world().get::<crate::npc::talking::TalkingTo>(t.me).is_none());
    t.think();
    t.rpc(SERVER_BEGIN_TALKING, &[]);
    t.press_with(10, 0, BOAR_HUNT);
    assert!(t.h.sim.world().get::<crate::npc::talking::TalkingTo>(t.me).is_some());
}

#[test]
fn harvested_wood_counts_and_found_wood_does_not() {
    let Some(mut t) = talk(LUMBERJACK) else { return };
    accept(&mut t, 8, 5, HARVEST);
    arrive(&mut t);
    give(&mut t, WOOD, 2000, GiveReason::PickedUp);
    t.think();
    assert_eq!(t.done(), [true, false, false]);
    give(&mut t, WOOD, 1999, GiveReason::ResourceHarvested);
    t.think();
    assert_eq!(t.done(), [true, false, false]);
    give(&mut t, WOOD, 1, GiveReason::ResourceHarvested);
    t.think();
    assert_eq!(t.done(), [true, true, false]);
    hand_in(&mut t);
    assert_eq!(t.amount(WOOD), 2000);
}

#[test]
fn the_tenth_crate_freed_ends_the_divers_errand() {
    let Some(mut t) = talk(DIVER) else { return };
    accept(&mut t, 8, 3, FREE_CRATES);
    arrive(&mut t);
    let crates = [beside(&mut t, CRATE, 0.0), beside(&mut t, CRATE, 0.5)];
    let mut p = t.h.sim.world_mut().get_mut::<Player>(t.me).unwrap();
    p.missions.accepted[0].objective_statuses[1].progress_current = 8.0;
    for (e, done) in crates.into_iter().zip([false, true]) {
        t.rpc_on(e, rpc_id("FreeableLootContainer.RPC_FreeCrateTimer"), &[]);
        for _ in 0..12 {
            t.h.advance(Duration::from_millis(500));
        }
        t.rpc_on(e, rpc_id("FreeableLootContainer.RPC_FreeCrate"), &[]);
        t.think();
        assert_eq!(t.done(), [true, done, false]);
    }
    hand_in(&mut t);
}

#[test]
fn opening_the_treasure_ends_the_hunt_without_a_hand_in() {
    let Some(dir) = truth_dir("treasure") else { return };
    let Some(content) = content(|all| mission(all, TREASURE)["positionGenerators"] = at_the_point("movepos1")) else { return };
    let mut t = Talk::beside(HUNTER, content, |c| c.truth = dir.0.clone());
    accept(&mut t, 10, 6, TREASURE);
    assert!(t.h.sim.world().get::<Player>(t.me).unwrap().missions.accepted.is_empty(), "it costs scrap");
    give(&mut t, SCRAP, 25, GiveReason::PickedUp);
    accept(&mut t, 10, 6, TREASURE);
    assert_eq!(t.done(), [false]);
    let w = t.h.sim.world_mut();
    let e = w.query::<(Entity, &Networkable)>().iter(w).find(|(_, n)| n.prefab_id == TREASURE_BOX).unwrap().0;
    let out = t.rpc_on(e, RPC_OPEN_LOOT, &[]);
    assert_eq!(rpc_args(&out, COMPLETE), [TREASURE.to_le_bytes()]);
}

/// Two static boxes in the lab: the first is the mission's, the other its bonus.
#[test]
fn the_labs_boomboxes_play_the_fishing_village() {
    let Some(dir) = truth_dir("labs") else { return };
    let volume = json!({"type": 64, "layer": 18, "center": bits([0.0; 3]), "size": bits([9000.0; 3]), "$active": true, "position": bits([0.0; 3]),
        "rotation": bits([0.0, 0.0, 0.0, 1.0]), "lossyScale": bits([1.0; 3]),
        "collider": {"type": "BoxCollider", "enabled": true, "center": bits([0.0; 3]), "size": bits([9000.0; 3])}});
    let file = crate::truth::env_volumes::env_volumes_file(super::harness::SIZE, super::harness::SEED);
    std::fs::write(dir.0.join(file), json!({"volumes": [volume]}).to_string()).unwrap();
    let Some(content) = content(|all| mission(all, LABS)["positionGenerators"] = at_the_point("Lab Position")) else { return };
    let mut t = Talk::beside(DIVER, content, |c| c.truth = dir.0.clone());
    let vars = json!([{"fullName": "boombox.serverurllist", "current": format!("village,{STATION}"), "type": "String", "flags": ["ServerAdmin"], "variable": true}]);
    t.h.sim.world_mut().insert_resource(ConsoleVars::from_json(&vars.to_string()).unwrap());
    let boxes = [beside(&mut t, BOOMBOX, 0.0), beside(&mut t, BOOMBOX, 0.5)];
    accept(&mut t, 8, 9, LABS);
    assert_eq!(t.done(), [true, false, false, false]);
    let url = [&(STATION.len() as u32).to_le_bytes()[..], STATION.as_bytes()].concat();
    for (e, bonus) in boxes.into_iter().zip([false, true]) {
        t.rpc_on(e, rpc_id("DeployableBoomBox.ServerTogglePlay"), &[1]);
        t.think();
        t.rpc_on(e, rpc_id("DeployableBoomBox.Server_UpdateRadioIP"), &url);
        t.think();
        assert_eq!(t.done()[2], false, "another station");
        t.rpc_on(e, rpc_id("DeployableBoomBox.ServerTogglePlay"), &[1]);
        t.think();
        assert_eq!(t.done(), [true, true, bonus, false]);
    }
    let out = t.rpc(SERVER_BEGIN_TALKING, &[]);
    // index 0, the node the conversation has for this mission's end, "completed"
    assert_eq!(rpc_args(&out, START)[0][..9], [&0i32.to_le_bytes()[..], &10i32.to_le_bytes(), &[1]].concat());
    assert_eq!(sent(&out), Some((4, -1)));
}
