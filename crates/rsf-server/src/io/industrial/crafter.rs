//! IndustrialCrafter's crafting: blueprints in slots 0–3, ingredients in 4–8, output in 9–12.
//! `RunJob` (the industrial queue, from `CheckCraft` while On) starts the first craftable
//! blueprint's craft; `CompleteCraft` (an IO invoke) puts the item out. Workbench upgrades
//! (`InstalledUpgradeCount`) are not modelled: none are installed, so no speed or bonus items.

use bevy_ecs::prelude::*;
use rsf_io::crafter::{COMPLETE_CRAFT, FREQUENCY, FULL_OUTPUT};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, IndustrialCrafter as ProtoCrafter};

use super::super::with_io;
use crate::item::Item;
use crate::loot::LootInventory;
use crate::truth::blueprints::Blueprints;

/// `BaseEntity.Flags.Reserved1`.
const CRAFTING: i32 = 0x80;
const BLUEPRINTS: std::ops::RangeInclusive<i32> = 0..=3;
const INPUTS: std::ops::RangeInclusive<i32> = 4..=8;
const OUTPUTS: std::ops::RangeInclusive<i32> = 9..=12;
/// `ItemOwnershipPhrases.IndustrialCrafter`'s token.
const OWNERSHIP: &str = "ownership.industrial_crafter";

/// `currentlyCrafting` / `currentlyCraftingAmount`.
#[derive(Component, Debug, Clone, Copy)]
pub struct Crafting {
    pub itemid: i32,
    pub amount: i32,
}

fn flag(world: &mut World, id: u64, f: i32, on: bool) {
    with_io(world, |io| io.set_flag(id, f, on));
}

fn has(world: &World, id: u64, f: i32) -> bool {
    world.get_resource::<super::IoState>().and_then(|s| s.io.nodes.get(&id)).is_some_and(|n| n.has(f))
}

fn inv(world: &World, e: Entity) -> Option<&crate::item::container::ItemContainer> {
    world.get::<LootInventory>(e).map(|c| &c.0)
}

/// port: IndustrialCrafter.GetTargetBlueprint — the blueprint item's target itemid.
#[crate::probe::hit]
fn target_blueprint(world: &World, e: Entity, slot: i32) -> Option<i32> {
    let c = inv(world, e)?;
    let item = &c.items[c.slot(slot)?];
    item.instance_data.as_ref().map(|d| d.blueprint_target).filter(|&t| t != 0)
}

/// port: IndustrialCrafter.GetWorkbench — the parent, when it is a workbench (its level).
#[crate::probe::hit]
fn workbench_level(world: &World, e: Entity) -> Option<i32> {
    crate::craft::workbench::workbench_level(world, crate::children::parent_of(world, e)?)
}

/// port: IndustrialCrafter.GetInputAmount
#[crate::probe::hit]
fn input_amount(c: &crate::item::container::ItemContainer, itemid: i32) -> i32 {
    c.items.iter().filter(|i| INPUTS.contains(&i.position) && i.itemid == itemid).map(|i| i.amount).sum()
}

/// Whether an output slot is free or stacks `amount` more of `itemid`.
fn output_fits(c: &crate::item::container::ItemContainer, itemid: i32, amount: i32) -> bool {
    OUTPUTS.into_iter().any(|j| c.slot(j).is_none_or(|k| c.items[k].itemid == itemid && c.items[k].amount + amount <= c.max_stackable(&c.items[k])))
}

/// port: IndustrialCrafter.RunJob
#[crate::probe::hit]
pub fn run_job(world: &mut World, e: Entity, id: u64) {
    if FREQUENCY <= 0.0 || has(world, id, CRAFTING) || world.get::<Crafting>(e).is_some() {
        return;
    }
    for i in BLUEPRINTS {
        let Some(target) = target_blueprint(world, e, i) else { continue };
        let Some(bp) = world.resource::<Blueprints>().get(target).cloned() else { continue };
        if workbench_level(world, e).is_none_or(|l| l < bp.workbench_level()) {
            continue;
        }
        let ingredients = bp.ingredients();
        let Some(c) = inv(world, e) else { return };
        if ingredients.iter().any(|&(item, n)| (input_amount(c, item) as f32) < n as f32) {
            continue;
        }
        if !output_fits(c, target, bp.amount_to_create) {
            flag(world, id, FULL_OUTPUT, true);
            continue;
        }
        flag(world, id, FULL_OUTPUT, false);
        for &(item, n) in &ingredients {
            consume_input_ingredient(world, e, item, n as f32);
        }
        world.entity_mut(e).insert(Crafting { itemid: target, amount: bp.amount_to_create });
        let t = crate::craft::update::blueprint_time(world, &bp);
        with_io(world, |io| io.invoke_in(id, COMPLETE_CRAFT, t));
        flag(world, id, CRAFTING, true);
        let mut args = t.to_le_bytes().to_vec();
        args.extend(t.to_le_bytes());
        let name = world.resource::<crate::truth::StringPool>().get("ClientUpdateCraftTimeRemaining");
        crate::entity::rpc::rpc_to_group(world, e, name, args);
        break;
    }
}

/// port: IndustrialCrafter.ConsumeInputIngredient — vanilla stops only at a slot it took
/// nothing from.
#[crate::probe::hit]
pub fn consume_input_ingredient(world: &mut World, e: Entity, itemid: i32, mut left: f32) -> bool {
    let mut used_up = Vec::new();
    let done = (|| {
        let mut c = world.get_mut::<LootInventory>(e)?;
        let c = &mut c.0;
        for i in INPUTS {
            let Some(k) = c.slot(i).filter(|&k| c.items[k].itemid == itemid) else { continue };
            let took = left.min(c.items[k].amount as f32);
            let n = crate::math::cast::f32_i32(took);
            if crate::item::take::use_item(&mut c.items[k], n) {
                used_up.push(c.items[k].uid);
            } else {
                c.dirty |= n > 0;
            }
            left -= took;
            if took <= 0.0 {
                return Some(true);
            }
        }
        Some(false)
    })();
    for uid in used_up {
        crate::item::removes::queue_loot(world, e, uid);
    }
    done.unwrap_or(false)
}

/// port: IndustrialCrafter.TryInsertToOutput — onto a stack of it, else the first free output
/// slot; `Err` gives the item back.
#[crate::probe::hit]
fn try_insert_to_output(c: &mut crate::item::container::ItemContainer, mut item: Item) -> Result<(), Item> {
    for i in OUTPUTS {
        if let Some(k) = c.slot(i).filter(|&k| c.items[k].itemid == item.itemid && c.items[k].amount + item.amount <= c.max_stackable(&c.items[k])) {
            c.items[k].amount += item.amount;
            c.dirty = true;
            return Ok(());
        }
    }
    let Some(j) = OUTPUTS.into_iter().find(|&j| c.slot(j).is_none()) else { return Err(item) };
    item.position = j;
    c.insert(item)?;
    c.dirty = true;
    Ok(())
}

/// The crafter's `ItemOwnership.username` (`BaseCombatEntity.OnDeployed`). TODO: the deployer's
/// name when the item had no ownership (ours keeps only shares with a reason).
fn owner_name(world: &World, e: Entity) -> String {
    world
        .get::<crate::entity::saved::Restored>(e)
        .and_then(|r| r.0.ownership.as_ref()?.username.clone())
        .unwrap_or_default()
}

/// port: IndustrialCrafter.CompleteCraft
#[crate::probe::hit]
pub fn complete_craft(world: &mut World, e: Entity, id: u64) {
    let Some(Crafting { itemid, amount }) = world.entity_mut(e).take::<Crafting>() else { return };
    if let Some(mut item) = crate::item_create::create(world, itemid, amount) {
        item.set_ownership(&owner_name(world, e), OWNERSHIP);
        let left = match world.get_mut::<LootInventory>(e) {
            Some(mut c) => try_insert_to_output(&mut c.0, item).err(),
            None => Some(item),
        };
        if let Some(item) = left {
            let (pos, rot) = crate::entity::bounds::world_frame(world, e);
            let f = crate::math::unity::rotate(rot, crate::math::unity::FORWARD);
            let at = rsf_physics::v3(pos.x + f.x * 0.5, pos.y + f.y * 0.5, pos.z + f.z * 0.5);
            crate::entity::world_item::drop(world, item, at.into());
        }
    }
    flag(world, id, CRAFTING, false);
}

/// Load(fromDisk): a saved craft completes at once; a saved On restarts `CheckCraft`
/// (OnFlagsChanged). A window's live save does the same: the craft's and the repeat's phase
/// are not saved.
pub fn server_init(world: &mut World, e: Entity, id: u64) {
    if let Some(mut c) = world.get_mut::<LootInventory>(e) {
        c.0.accept = crate::item::container::Accept::Crafter;
    }
    let saved = world.get::<crate::persist::load::SavedRecord>(e).map(|r| (r.0.industrial_crafter.as_deref().cloned(), r.0.base_entity.as_ref().map_or(0, |b| b.flags)));
    let Some((craft, flags)) = saved else { return };
    if flags & rsf_io::graph::ON != 0 {
        with_io(world, |io| rsf_io::crafter::on_flags_changed(io, id, 0));
    }
    if let Some(c) = craft {
        world.entity_mut(e).insert(Crafting { itemid: c.currently_crafting, amount: c.currently_crafting_amount });
        complete_craft(world, e, id);
    }
}

/// port: IndustrialCrafter.Save — forDisk: `industrialCrafter` while a craft runs (the inventory
/// is the generic disk `storageBox`).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, for_disk: bool, msg: &mut ProtoEntity) {
    if let Some(c) = world.get::<Crafting>(e).filter(|_| for_disk) {
        msg.industrial_crafter = Some(Box::new(ProtoCrafter { currently_crafting: c.itemid, currently_crafting_amount: c.amount }));
    }
}
