//! The crafting fixture: the synthetic truth plus crafting items and blueprints, a joined awake
//! player, and decoders for the console lines and replies it receives.

use std::time::Duration;

use rsf_net::{ConsoleCommandC2S, Packet, Payload};

use super::harness::*;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIds, NetIndex, Transform};
use crate::item::Item;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;
use crate::testing::synthetic_truth_files;
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::{Blueprint, Blueprints};

pub const WOOD: i32 = -151_838_493;
pub const CLOTH: i32 = -858_312_878;
pub const PLANNER: i32 = 1_525_520_776;
pub const BANDAGE: i32 = -2_072_273_936;
/// A level-1 blueprint (the hatchet's id; synthetic recipe).
pub const HATCHET: i32 = 1_326_180_354;
/// A blueprint that is not a default one.
pub const PICKAXE: i32 = -1_302_129_395;

fn extra_items() -> String {
    let item = |id: i32, name: &str, stack: i32, cat: &str, comp: &str| {
        format!(
            r#"{{"itemid":{id},"shortname":"{name}","stackable":{stack},"category":"{cat}","flags":"0","itemType":"Generic","condition":{{"enabled":false,"max":0.0}},"components":[{comp}]}}"#
        )
    };
    let held = r#"{"$type":"ItemModEntity","entityPrefab":""}"#;
    let consume = r#"{"$type":"ItemModConsume"}"#;
    [
        item(PLANNER, "building.planner", 1, "Tool", held),
        item(BANDAGE, "bandage", 3, "Medical", consume),
        item(HATCHET, "hatchet", 1, "Tool", held),
        item(PICKAXE, "pickaxe", 1, "Tool", held),
    ]
    .join(",")
}

fn bp(itemid: i32, ingredients: &[(i32, f32)], time: f32, level: i32) -> Blueprint {
    Blueprint {
        itemid,
        ingredients: ingredients.to_vec(),
        user_craftable: true,
        workbench_level_required: level,
        time,
        amount_to_create: 1,
        ..Default::default()
    }
}

/// The synthetic truth plus crafting items, their blueprints (vanilla's recipes for the planner
/// and bandage) and the workbench prefabs of `craft_bench`.
pub fn craft_content() -> Content {
    let mut files = synthetic_truth_files();
    let items = files[3].trim_end().trim_end_matches(']').to_owned();
    files[3] = format!("{items},{}]", extra_items());
    let mut truth = crate::truth::parse(&files).unwrap();
    truth.prefabs = super::craft_bench::with_workbenches(&truth.prefabs);
    truth.blueprints = Blueprints::new(
        [
            bp(PLANNER, &[(WOOD, 20.0)], 15.0, 0),
            bp(BANDAGE, &[(CLOTH, 4.0)], 5.0, 0),
            bp(HATCHET, &[(WOOD, 10.0)], 30.0, 1),
            bp(PICKAXE, &[(WOOD, 10.0)], 30.0, 0),
        ],
        &[PLANNER, BANDAGE, HATCHET],
    );
    Content {
        truth,
        ..Default::default()
    }
}

pub struct Crafter {
    pub h: Harness,
    pub pos: Vec3,
}

/// Joined and awake, inventory updates running.
pub fn crafter() -> Crafter {
    let mut h = Harness::with_content(|_| {}, craft_content());
    h.join(1, 7);
    let pos = {
        let w = h.sim.world();
        let e = w.resource::<NetIndex>().0[&NetId(A_ID)];
        w.get::<Transform>(e).unwrap().position
    };
    h.wake(1, pos);
    h.advance(Duration::from_millis(1100));
    Crafter { h, pos }
}

impl Crafter {
    pub fn give(&mut self, itemid: i32, amount: i32, container: usize) {
        let w = self.h.sim.world_mut();
        let uid = w.resource_mut::<NetIds>().take().0;
        let def = w.resource::<ItemDefinitions>().get(itemid).unwrap().clone();
        let defs = w.resource::<ItemDefinitions>().clone();
        let e = w.resource::<NetIndex>().0[&NetId(A_ID)];
        let mut inv = w.get_mut::<PlayerInventory>(e).unwrap();
        inv.containers
            .give(&defs, Item::new(uid, &def, amount, 0), Some(container))
            .unwrap();
    }

    pub fn console(&mut self, line: &str) -> Vec<NetCommand> {
        self.h
            .send(1, ConsoleCommandC2S(line.into()).encode().unwrap())
    }

    /// `secs` of 50 ms loops; every console line sent to the player with its sim time.
    pub fn run(&mut self, secs: f32) -> Vec<(f32, String)> {
        let mut out = Vec::new();
        for _ in 0..(secs / 0.05).round() as usize {
            let cmds = self.h.advance(Duration::from_millis(50));
            let t = self.h.now.as_secs_f32();
            out.extend(lines(&cmds).into_iter().map(|l| (t, l)));
        }
        out
    }

    /// `run`'s lines alone.
    pub fn run_lines(&mut self, secs: f32) -> Vec<String> {
        self.run(secs).into_iter().map(|(_, l)| l).collect()
    }

    pub fn inventory(&self) -> &PlayerInventory {
        let w = self.h.sim.world();
        let e = w.resource::<NetIndex>().0[&NetId(A_ID)];
        w.get::<PlayerInventory>(e).unwrap()
    }

    /// The amounts of `itemid` in container `k`, in item order.
    pub fn stacks(&self, k: usize, itemid: i32) -> Vec<i32> {
        self.inventory().containers.0[k]
            .items
            .iter()
            .filter(|i| i.itemid == itemid)
            .map(|i| i.amount)
            .collect()
    }

    pub fn amount(&self, itemid: i32) -> i32 {
        (0..3).flat_map(|k| self.stacks(k, itemid)).sum()
    }
}

/// Console commands to connection 1, as sent.
pub fn lines(out: &[NetCommand]) -> Vec<String> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::ConsoleCommandS2C(c) => Some(c.0),
            _ => None,
        })
        .collect()
}

/// `ReplyWith` texts to connection 1.
pub fn replies(out: &[NetCommand]) -> Vec<String> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::ConsoleMessage(m) => Some(m.0),
            _ => None,
        })
        .collect()
}

/// The client's `craft.add` as the real client sends it (fallback on).
pub fn add(itemid: i32, amount: i32) -> String {
    format!(r#"craft.add "{itemid}" "{amount}" "0" "True" "0""#)
}

/// `craft.add` without the fallback.
pub fn add_exact(itemid: i32, amount: i32) -> String {
    format!(r#"craft.add "{itemid}" "{amount}" "0" "False" "0""#)
}
