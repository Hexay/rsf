//! Learning at the benches as a client does it, every step an RPC through its guards: the research
//! table and its loot panel, the tech tree, experiments, studying a looted and a nested item.

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer::PLAYER_SERVER;
use rsf_physics::math::unity::normalized_managed;
use rsf_physics::{Collider, Geom, v3};

use super::blueprints::*;
use super::craft_fixture::*;
use super::harness::*;
use crate::entity::Transform;
use crate::entity::bounds::{center_point, eyes_position};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::loot::LootInventory;
use crate::loot::panel::RPC_OPEN_LOOT;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::physics::Physics;

const RESEARCH_RPC: &str = "ResearchTable.DoResearch";
const EXPERIMENT_RPC: &str = "Workbench.RPC_BeginExperiment";

impl Lab {
    pub(super) fn uid(&self, itemid: i32) -> u64 {
        self.c.inventory().containers.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == itemid).unwrap().uid
    }

    pub(super) fn container(&self, e: Entity) -> u64 {
        self.c.h.sim.world().get::<LootInventory>(e).unwrap().0.uid
    }

    pub(super) fn uid_in(&self,e: Entity, slot: i32) -> u64 {
        let inv = &self.c.h.sim.world().get::<LootInventory>(e).unwrap().0;
        inv.items[inv.slot(slot).unwrap()].uid
    }

    pub(super) fn move_item(&mut self,uid: u64, container: u64, slot: i8, amount: u32) {
        let args = [&uid.to_le_bytes()[..], &container.to_le_bytes(), &[slot.cast_unsigned()], &amount.to_le_bytes(), &0i32.to_le_bytes()];
        self.send(self.player, MOVE_ITEM, args.concat());
    }

    /// A research table in reach, open, with a pickaxe and `scrap` moved in from the player.
    fn table(&mut self, scrap: i32) -> Entity {
        let t = self.spawn(RESEARCH, 1.5);
        self.c.give(PICKAXE, 1, 0);
        self.c.give(SCRAP, scrap, 0);
        self.send(t, RPC_OPEN_LOOT, Vec::new());
        let (into, pick, coins) = (self.container(t), self.uid(PICKAXE), self.uid(SCRAP));
        self.move_item(pick, into, 1, 1);
        assert_eq!(self.slot(t, 1), None, "slot 1 is for scrap");
        self.move_item(pick, into, 0, 1);
        self.move_item(coins, into, 1, scrap.cast_unsigned());
        assert_eq!((self.slot(t, 0), self.slot(t, 1)), (Some((PICKAXE, 1, 0)), Some((SCRAP, scrap, 0))));
        t
    }

    /// A workbench the player stands in the trigger of.
    pub(super) fn bench(&mut self) -> Entity {
        self.bench_behind(1.0)
    }

    /// A workbench facing the player's back `metres` away; the player's collider can be in its trigger.
    pub(super) fn bench_behind(&mut self, metres: f32) -> Entity {
        let p = self.c.pos;
        let e = self.spawn(BENCH, -metres);
        let geom = Geom::Capsule { a: v3(p.x, p.y + 0.5, p.z), b: v3(p.x, p.y + 1.3, p.z), radius: 0.5, physx: None };
        let body = Collider { geom, layer: PLAYER_SERVER, owner: A_ID, px: None };
        self.c.h.sim.world_mut().resource::<Physics>().world.add_dynamic(body);
        self.c.run(0.6);
        e
    }

    pub(super) fn unlock(&mut self, bench: Entity, node: i32, level: i32, bypass: bool) -> Vec<NetCommand> {
        // Any own update carries the list, an empty one too: what was due before the call goes first.
        self.c.h.advance(NET);
        let args = [&node.to_le_bytes()[..], &level.to_le_bytes(), &[u8::from(bypass)]].concat();
        let mut out = self.call(bench, "Workbench.RPC_TechTreeUnlock", args);
        out.extend(self.c.h.advance(NET));
        out
    }
}

#[test]
fn research_from_the_panel_costs_scrap_and_leaves_a_blueprint_to_study_there() {
    let mut l = Lab::new();
    let t = l.table(50);
    l.call(t, RESEARCH_RPC, Vec::new());
    l.c.run(9.0);
    let (pick, main) = (l.uid_in(t, 0), l.c.inventory().containers.0[0].uid);
    l.move_item(pick, main, -1, 1);
    assert_eq!(l.slot(t, 0), Some((PICKAXE, 1, 0)), "locked while it works");
    l.c.run(1.2);
    assert_eq!(l.slot(t, 0), Some((BP_BASE, 1, PICKAXE)));
    assert_eq!(l.slot(t, 1), Some((SCRAP, 20, 0)));
    let out = l.study(l.uid_in(t, 0));
    assert_eq!(Lab::sent(&out), Some(vec![PICKAXE]));
    assert_eq!(l.slot(t, 0), None, "used up in the table");
}

/// At an angle to the table's axes: a ray exactly along one of them skips a slab in `OBB.Trace`.
#[test]
fn research_needs_the_table_in_reach_not_only_in_sight() {
    let mut l = Lab::new();
    let t = l.table(50);
    let mut starts_from = |metres: f32| {
        let w = l.c.h.sim.world_mut();
        let table = w.get::<Transform>(t).unwrap().position;
        let feet = Vec3::new(table.x - 0.6 * metres, table.y, table.z - 0.8 * metres);
        crate::entity::antihack::teleport(w, l.player, feet);
        let d = normalized_managed(center_point(w, t) - eyes_position(w, l.player));
        w.get_mut::<Player>(l.player).unwrap().view_angles =
            Vec3::new(-d.y.asin().to_degrees(), d.x.atan2(d.z).to_degrees(), 0.0);
        l.call(t, RESEARCH_RPC, Vec::new());
        crate::base::flags::has(l.c.h.sim.world(), t, crate::base::flags::ON)
    };
    assert!(!starts_from(9.0));
    assert!(starts_from(2.0));
}

#[test]
fn research_short_of_scrap_changes_nothing() {
    let mut l = Lab::new();
    let t = l.table(29);
    l.call(t, RESEARCH_RPC, Vec::new());
    l.c.run(0.1);
    assert!(crate::base::flags::has(l.c.h.sim.world(), t, crate::base::flags::ON), "it starts all the same");
    l.c.run(10.2);
    assert_eq!((l.slot(t, 0), l.slot(t, 1)), (Some((PICKAXE, 1, 0)), Some((SCRAP, 29, 0))));
}

#[test]
fn the_tech_tree_unlocks_the_whole_path_for_its_price() {
    let mut l = Lab::new();
    let b = l.bench();
    l.c.give(SCRAP, 44, 0);
    assert_eq!(Lab::sent(&l.unlock(b, 3, 0, false)), None, "15 + 30 scrap");
    assert_eq!(l.c.amount(SCRAP), 44);
    l.c.give(SCRAP, 6, 0);
    let out = l.unlock(b, 3, 0, false);
    assert_eq!(Lab::sent(&out), Some(vec![PICKAXE, HATCHET]));
    assert_eq!(unlocked_rpcs(&l, &out), [Vec::<u8>::new()], "one RPC without an argument");
    assert_eq!(l.c.amount(SCRAP), 5);
    l.c.give(SCRAP, 55, 0);
    assert_eq!(Lab::sent(&l.unlock(b, 4, 0, false)), Some(vec![PICKAXE, HATCHET, BOLT]), "only what is missing is paid");
    assert_eq!(l.c.amount(SCRAP), 0);
    let out = l.unlock(b, 4, 0, false);
    assert_eq!(unlocked_rpcs(&l, &out).len(), 1, "nothing left to unlock is free and still answered");
}

#[test]
fn where_paths_join_the_cheaper_one_is_bought_and_taxed() {
    let mut l = Lab::with(|c| {
        c.blueprints.db = Some(None);
        c.blueprints.set("server.workbenchtaxrate1", "10").unwrap();
    });
    let b = l.bench();
    l.c.give(SCRAP, 100, 0);
    assert_eq!(Lab::sent(&l.unlock(b, 7, 0, false)), Some(vec![BOLT, HATCHET]));
    assert_eq!(l.c.amount(SCRAP), 100 - (60 + 6) - (15 + 2), "ceil of 10 %, per item");
}

#[test]
fn the_tech_tree_refuses_a_wrong_level_an_unknown_node_a_bypass_and_no_bench() {
    let mut l = Lab::new();
    let far = l.spawn(BENCH, 2.0);
    l.c.give(SCRAP, 500, 0);
    assert_eq!(Lab::sent(&l.unlock(far, 2, 0, false)), None, "seen, but not in its trigger");
    let b = l.bench();
    for (node, level, bypass) in [(2, 1, false), (99, 0, false), (2, 0, true)] {
        assert_eq!(Lab::sent(&l.unlock(b, node, level, bypass)), None, "{node} {level} {bypass}");
    }
    assert_eq!(l.c.amount(SCRAP), 500);
}

#[test]
fn an_experiment_takes_no_scrap_from_a_player_and_makes_nothing_without() {
    let mut l = Lab::new();
    let b = l.bench();
    l.c.give(SCRAP, 100, 0);
    l.send(b, RPC_OPEN_LOOT, Vec::new());
    let (into, coins) = (l.container(b), l.uid(SCRAP));
    l.move_item(coins, into, 1, 100);
    assert_eq!((l.slot(b, 1), l.c.amount(SCRAP)), (None, 100), "ItemFilter refuses every slot but the upgrades'");
    l.call(b, EXPERIMENT_RPC, Vec::new());
    l.c.run(0.1);
    assert!(crate::base::flags::has(l.c.h.sim.world(), b, crate::base::flags::ON));
    l.c.run(5.2);
    assert!(!crate::base::flags::has(l.c.h.sim.world(), b, crate::base::flags::ON));
    assert_eq!(l.c.amount(SCRAP), 100);
}

#[test]
fn an_experiment_over_scrap_already_inside_drops_a_blueprint_the_player_lacks() {
    let mut l = Lab::new();
    let b = l.bench();
    let player = l.player;
    let w = l.c.h.sim.world_mut();
    crate::blueprints::player::unlock(w, player, HATCHET);
    let mut scrap = crate::item_create::create(w, SCRAP, 80).unwrap();
    scrap.position = 1;
    w.get_mut::<LootInventory>(b).unwrap().0.insert(scrap).unwrap();
    l.call(b, EXPERIMENT_RPC, Vec::new());
    l.c.run(5.2);
    assert_eq!((l.slot(b, 0), l.slot(b, 1)), (None, Some((SCRAP, 5, 0))));
    let w = l.c.h.sim.world_mut();
    let dropped: Vec<i32> = w.query::<&crate::entity::world_item::WorldItem>().iter(w).map(|d| crate::item::bp_target(&d.0)).collect();
    assert_eq!(dropped, [PICKAXE]);
}

#[test]
fn scrap_an_experiment_uses_up_stays_listed_until_the_heartbeat() {
    let mut l = Lab::new();
    let b = l.bench();
    let player = l.player;
    let w = l.c.h.sim.world_mut();
    crate::blueprints::player::unlock(w, player, HATCHET);
    let mut scrap = crate::item_create::create(w, SCRAP, 75).unwrap();
    scrap.position = 1;
    w.get_mut::<LootInventory>(b).unwrap().0.insert(scrap).unwrap();
    l.call(b, EXPERIMENT_RPC, Vec::new());
    l.c.run(0.1);
    while crate::base::flags::has(l.c.h.sim.world(), b, crate::base::flags::ON) {
        l.c.run(0.05);
    }
    let listed = |l: &Lab| l.c.h.sim.world().get::<LootInventory>(b).unwrap().0.items.len();
    assert_eq!((l.slot(b, 1), listed(&l)), (None, 1));
    l.c.run(1.2);
    assert_eq!(listed(&l), 0);
}

#[test]
fn an_experiment_with_everything_unlocked_only_says_so() {
    let mut l = Lab::new();
    let b = l.bench();
    let player = l.player;
    crate::blueprints::player::unlock_all(l.c.h.sim.world_mut(), player);
    l.c.h.advance(NET);
    let out = l.call(b, EXPERIMENT_RPC, Vec::new());
    assert!(lines(&out).iter().any(|l| l.contains("You have already unlocked everything")), "{:?}", lines(&out));
    l.c.run(0.1);
    assert!(!crate::base::flags::has(l.c.h.sim.world(), b, crate::base::flags::ON));
}

#[test]
fn a_blueprint_inside_another_item_can_be_studied() {
    let mut l = Lab::new();
    l.c.give(HATCHET, 1, 0);
    let player = l.player;
    let w = l.c.h.sim.world_mut();
    let mut bp = crate::item_create::create(w, BP_BASE, 1).unwrap();
    bp.instance_data.get_or_insert_with(Default::default).blueprint_target = PICKAXE;
    let uid = bp.uid;
    let mut inner = ItemContainer::server_initialize(0x7200_0001, 6, 0, 0, Accept::Any);
    inner.insert(bp).unwrap();
    let mut inv = w.get_mut::<PlayerInventory>(player).unwrap();
    inv.containers.0[0].items[0].contents = Some(Box::new(inner));
    assert_eq!(Lab::sent(&l.study(uid)), Some(vec![PICKAXE]));
    assert!(l.c.inventory().containers.0[0].items[0].contents.as_ref().unwrap().items.is_empty());
}
