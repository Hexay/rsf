//! A recording's gene and dispenser draws followed by plants, through DoPlace and the harvest RPCs: the
//! `Random.state`s and what vanilla then gave are accept-trade-v1's (build 26139947).

use std::collections::HashMap;
use std::sync::Arc;

use rsf_farm::props::Dispenser;
use rsf_net::Packet;
use rsf_physics::v3 as pv3;

use super::base_harness::rpc;
use super::building::{aim, h, id_of};
use super::building_deploy::{farm_builder, slope_normal};
use super::building_fixture::HEMP;
use super::building_harness::*;
use crate::farming::{Farming, with_farm};
use crate::rand::Draws;
use crate::truth::ItemDefinitions;

const GENES: &str = "GrowableGenes.GenerateRandom";
const DISPENSER: &str = "RandomItemDispenser.DistributeItems";
/// Six draws each: hemp 23985 (two Yield genes, 3 clones) and hemp 23988 (one, 2 clones).
const TWO_YIELD: [u32; 8] = [2463023736, 915530754, 2861323344, 3965770678, 2042081555, 2480957688, 1404301533, 1748300707];
const ONE_YIELD: [u32; 8] = [2886140033, 1026072004, 3014012759, 1393923059, 1013165462, 3273010146, 282555338, 1094170936];
/// Corn 23975 lost both chances, corn 23984 won the first.
const LOST: [u32; 8] = [1100286141, 3534418757, 1044713971, 1748957192, 1044713971, 1748957192, 2164770130, 78790380];
const WON: [u32; 8] = [2513907165, 2644674669, 2502426002, 1835915936, 2644674669, 2502426002, 1835915936, 1106815765];
const CLONE: i32 = -886_280_491;
const WORM: i32 = 1_770_475_779;
const ITEMS: &str = r#"[{"itemid":-886280491,"shortname":"clone.hemp","stackable":50,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[]},
 {"itemid":1770475779,"shortname":"worm","stackable":20,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[]}]"#;
/// `PlantProperties.State.Ripe`
const RIPE: i32 = 6;

fn rpc_id(key: &str) -> u32 {
    *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0
}

/// Two hemps planted while the recording's calls are `draws`, then Ripe: their net ids.
fn ripe(b: &mut Builder, draws: &[(&str, [[u32; 8]; 2])]) -> [u64; 2] {
    let calls = draws.iter().map(|(site, calls)| ((*site).to_owned(), calls.to_vec())).collect();
    let w = b.h.sim.world_mut();
    let extra = ItemDefinitions::from_json(ITEMS, w.resource(), &HashMap::new()).unwrap();
    let defs: Vec<_> = w.resource::<ItemDefinitions>().iter().chain(extra.iter()).cloned().collect();
    w.insert_resource(ItemDefinitions::new(defs));
    w.insert_resource(Draws::new(calls));
    let (uid, held) = b.give("seed.hemp", 2, crate::item::moves::BELT);
    let player = b.player();
    crate::entity::inventory::update_active_item(b.h.sim.world_mut(), player, uid);
    [-0.75, 0.75].map(|z| {
        let m = aim(b, HEMP, pv3(1.5, h(1.5), z), slope_normal(), 0.0);
        let ps = b.place(held, &m);
        let id = id_of(&snapshot(&ps, HEMP).unwrap_or_else(|| panic!("no hemp: {:?}", commands(&ps))));
        with_farm(b.h.sim.world_mut(), |fm, env| rsf_farm::growth::change_state(fm, env, id, RIPE, true, false));
        id
    })
}

/// The `note.inv` amounts of `item` in `ps`.
fn noted(ps: &[Packet], item: i32) -> Vec<String> {
    let id = format!("\"{item}\"");
    let notes = commands(ps).into_iter().filter(|c| c.starts_with("note.inv") && c.contains(&id));
    notes.map(|c| c.split('"').nth(3).unwrap_or_default().to_owned()).collect()
}

#[test]
fn planted_seeds_take_the_recorded_genes_and_give_vanillas_clones() {
    let Some(mut b) = farm_builder() else { return };
    let ids = ripe(&mut b, &[(GENES, [TWO_YIELD, ONE_YIELD])]);
    let fm = &b.h.sim.world().resource::<Farming>().0;
    assert_eq!(ids.map(|i| fm.growables[&i].genes.count(rsf_farm::genes::YIELD)), [2, 1]);
    let take = rpc_id("GrowableEntity.RPC_TakeClone");
    let got = ids.map(|i| noted(&rpc(&mut b, i, take, Vec::new()), CLONE));
    assert_eq!(got, [["3"], ["2"]]);
}

#[test]
fn picked_fruit_takes_the_recorded_dispenser_rolls() {
    let Some(mut b) = farm_builder() else { return };
    let mut farm = b.h.sim.world_mut().resource_mut::<Farming>();
    let chances = vec![("worm".to_owned(), 1, 0.2), ("worm".to_owned(), 1, 0.1)];
    Arc::get_mut(&mut farm.0.plants).unwrap().dispensers.insert(HEMP, Dispenser { chances, only_award_one: true });
    let ids = ripe(&mut b, &[(GENES, [TWO_YIELD, ONE_YIELD]), (DISPENSER, [LOST, WON])]);
    let pick = rpc_id("GrowableEntity.RPC_PickFruit");
    assert_eq!(ids.map(|i| noted(&rpc(&mut b, i, pick, Vec::new()), WORM).len()), [0, 1]);
}
