//! The workbench's tech tree (`TechTreeData`): asking for a node unlocks all that is missing on the way to it.

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::player::{has_unlocked, unlock_list};
use crate::building::pay::{get_amount, take};
use crate::config::ServerConfig;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::deployable::farm::workbench_bonus;
use crate::entity::rpc_server::RpcError;
use crate::math::mathf::{ceil_to_int, round_to_int};
use crate::truth::fields::ref_name;
use crate::truth::{ItemDefinitions, Prefabs};

#[derive(Debug, Deserialize)]
struct Node {
    id: i32,
    #[serde(rename = "itemDef")]
    item: Option<String>,
    #[serde(rename = "groupName", default)]
    group: String,
    inputs: Vec<i32>,
}

#[derive(Debug, Deserialize)]
struct Tree {
    #[serde(rename = "techTreeLevel")]
    level: i32,
    #[serde(rename = "AllowedEras", default)]
    eras: Vec<String>,
    #[serde(rename = "RequireGameMode", default)]
    game_mode: bool,
    nodes: Vec<Node>,
}

impl Tree {
    /// `IsAllowedInEra` and `IsAllowedInGameMode` in era `None` without a game mode.
    fn allowed(&self) -> bool {
        !self.game_mode && (self.eras.is_empty() || self.eras.iter().any(|e| e == "None"))
    }

    fn node(&self, id: i32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// port: TechTreeData.GetEntryNode
    #[crate::probe::hit]
    fn entry(&self) -> Option<i32> {
        self.nodes.iter().find(|n| n.group == "Entry").map(|n| n.id)
    }
}

fn item_id(world: &World, node: &Node) -> Option<i32> {
    let name = node.item.as_deref()?;
    world.resource::<ItemDefinitions>().by_name(ref_name(name)).map(|d| d.itemid)
}

/// port: Workbench.GetTechTreeForLevel — the first of the bench's trees for `level`.
#[crate::probe::hit]
fn tech_tree_for_level(world: &World, bench: Entity, level: i32) -> Option<Tree> {
    let scriptables = &world.resource::<Prefabs>().scriptables;
    ctx::prefab(world, bench)?.fields.tech_trees.iter().find_map(|name| {
        let data = scriptables.get(name)?.clone();
        let tree: Tree = serde_json::from_value(data.into()).inspect_err(|e| tracing::error!("scriptables.json: {name}: {e}")).ok()?;
        (tree.level == level && tree.allowed()).then_some(tree)
    })
}

/// port: Workbench.ScrapForResearch(ItemDefinition,int,int&,Workbench) — `(cost, tax)`.
/// TODO(exact): a game mode's costs.
#[crate::probe::hit(vector = super::vector::scrap_for_research)]
pub fn scrap_for_research(world: &World, itemid: i32, level: i32, bench: Option<Entity>) -> (i32, i32) {
    let cost = world.resource::<ItemDefinitions>().get(itemid).map_or(0, |d| d.research_cost);
    let rate = world.resource::<ServerConfig>().blueprints.tax_rate(level);
    let tax = if rate > 0.0 { ceil_to_int(cost as f32 * (rate / 100.0)) } else { 0 };
    let Some(bench) = bench else { return (cost, tax) };
    let multiplier = crate::deployable::farm::workbench_upgrades::tech_tree_cost_multiplier(world, bench);
    (round_to_int(cost as f32 * multiplier), round_to_int(tax as f32 * multiplier))
}

/// port: TechTreeData.GetNodesRequiredToUnlock — the items from `node` back to the entry; where paths
/// join, the one with the least left to pay (the first of equals).
#[crate::probe::port(ent = None)]
fn nodes_required(world: &mut World, player: Entity, tree: &Tree, node: &Node, found: &mut Vec<i32>) {
    found.extend(item_id(world, node));
    if tree.entry() == Some(node.id) {
        return;
    }
    if let [input] = node.inputs[..] {
        if let Some(n) = tree.node(input) {
            nodes_required(world, player, tree, n, found);
        }
        return;
    }
    let mut best: Option<(i32, Vec<i32>)> = None;
    for input in node.inputs.iter().filter_map(|&i| tree.node(i)) {
        let mut path = Vec::new();
        nodes_required(world, player, tree, input, &mut path);
        let mut cost = 0;
        for &item in &path {
            if !has_unlocked(world, player, item) {
                cost += scrap_for_research(world, item, 0, None).0;
            }
        }
        if best.as_ref().is_none_or(|(least, _)| cost < *least) {
            best = Some((cost, path));
        }
    }
    found.extend(best.into_iter().flat_map(|(_, path)| path));
}

const UNLOCK: &str = "Workbench.RPC_TechTreeUnlock";

/// port: Workbench.RPC_TechTreeUnlock — its group branch never runs: a group has no item, and nodes
/// without one are gone from the list before it.
#[crate::probe::hit]
pub fn unlock(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let done = try_unlock(world, rpc);
    crate::rand::end_call(world, UNLOCK);
    done
}

/// The prototype upgrade's way past the tree: one node for a raised price, gone when the roll fails.
fn unlock_bypassing(world: &mut World, rpc: &Rpc, item: Option<i32>, level: i32, scrap: i32) {
    let player = rpc.player;
    let Some(item) = item.filter(|&i| !has_unlocked(world, player, i)) else {
        rpc.reject("no item or already unlocked");
        return;
    };
    let (cost, tax) = scrap_for_research(world, item, level, Some(rpc.target));
    let price = round_to_int((cost + tax) as f32 * workbench_bonus::bypass_cost_multiplier(world, rpc.target));
    if get_amount(world, player, scrap) < price {
        rpc.reject("too little scrap");
        return;
    }
    take(world, player, scrap, price);
    let chance = workbench_bonus::tech_tree_fail_chance(world, rpc.target);
    if crate::rand::value(world, UNLOCK) < chance {
        ctx::rpc_player(world, rpc.target, player, "RPC_PrototypeFailed", ctx::Args::new());
        return;
    }
    super::player::unlock(world, player, item);
}

fn try_unlock(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let id = r.i32().or_kick(rpc)?;
    let level = r.i32().or_kick(rpc)?;
    let bypass = r.bool().or_kick(rpc)?;
    let player = rpc.player;
    let Some(tree) = tech_tree_for_level(world, rpc.target, level) else {
        rpc.reject("no tech tree of that level");
        return Ok(());
    };
    if crate::craft::workbench::craft_level_in(world, player, UNLOCK) <= tree.level as f32
        || crate::entity::player_flags::is_in_tutorial(world, player)
        || (bypass && !workbench_bonus::has_tech_tree_bypass(world, rpc.target))
    {
        rpc.reject("craft level, tutorial or bypass");
        return Ok(());
    }
    let Some(node) = tree.node(id) else {
        rpc.reject("node for unlock not found");
        return Ok(());
    };
    let Some(scrap) = world.resource::<ItemDefinitions>().by_name("scrap").map(|d| d.itemid) else { return Ok(()) };
    if bypass {
        unlock_bypassing(world, rpc, item_id(world, node), tree.level, scrap);
        return Ok(());
    }
    let amount = get_amount(world, player, scrap);
    let mut items = Vec::new();
    nodes_required(world, player, &tree, node, &mut items);
    items.retain(|&i| !has_unlocked(world, player, i));
    let cost = items.iter().map(|&i| scrap_for_research(world, i, tree.level, Some(rpc.target))).map(|(cost, tax)| cost + tax).sum();
    if amount < cost {
        rpc.reject("too little scrap");
        return Ok(());
    }
    take(world, player, scrap, cost);
    unlock_list(world, player, items);
    Ok(())
}
