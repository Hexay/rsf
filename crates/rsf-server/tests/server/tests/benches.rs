//! The repair bench and the mixing tables as a client uses them: every step an RPC through its guards.

use bevy_ecs::prelude::*;
use serde_json::{Map, Value, json};

use super::blueprints::*;
use crate::base::flags::{ON, RESERVED9, RESERVED10};
use crate::blueprints::player::unlock;
use crate::deployable::ctx;
use crate::loot::LootInventory;
use crate::loot::panel::RPC_OPEN_LOOT;

pub(super) const REPAIR: u32 = 0x7200_0001;
pub(super) const MIXING: u32 = 0x7200_0002;
pub(super) const COOKING: u32 = 0x7200_0003;
pub(super) const SPEAR: i32 = 72_000_001;
pub(super) const CHARCOAL: i32 = 72_000_002;
pub(super) const SULFUR: i32 = 72_000_003;
pub(super) const POWDER: i32 = 72_000_004;
const PIE: i32 = 72_000_005;
pub(super) const ICE_SPEAR: i32 = 72_000_006;
const WOOD: i32 = -151_838_493;

pub(super) fn items() -> Vec<Value> {
    let item = |id: i32, name: &str, stack: i32, condition: Value, components: Value| {
        json!({"itemid": id, "shortname": name, "stackable": stack, "category": "Misc", "flags": "0", "itemType": "Generic", "rarity": "Common",
            "condition": condition, "components": components})
    };
    let none = || json!({"enabled": false, "max": 0.0});
    let mut ice = item(ICE_SPEAR, "test.spear.ice", 1, json!({"enabled": true, "max": 100.0, "repairable": true}), json!([]));
    ice["isRedirectOf"] = json!("item:test.spear");
    vec![
        ice,
        item(SPEAR, "test.spear", 1, json!({"enabled": true, "max": 100.0, "repairable": true, "maintainMaxCondition": false}), json!([])),
        item(CHARCOAL, "test.charcoal", 1000, none(), json!([])),
        item(SULFUR, "test.sulfur", 1000, none(), json!([])),
        item(POWDER, "test.powder", 15, none(), json!([])),
        item(PIE, "test.pie", 10, none(), json!([{"$type": "ItemModCookingWorkbench"}])),
    ]
}

pub(super) fn prefabs() -> [(u32, &'static str, &'static str, Value); 4] {
    let table = |list: &str| json!({"startHealth": 200.0, "inventorySlots": 5, "allowedContents": "-1", "OnlyAcceptValidIngredients": true, "dropFromEyeLevel": true, "Recipes": list});
    [
        (REPAIR, "assets/test/repairbench.prefab", "RepairBench", json!({"startHealth": 200.0, "inventorySlots": 1, "maxConditionLostOnRepair": 0.2})),
        (MIXING, "assets/test/mixingtable.prefab", "MixingTable", table("RecipeList:Mix")),
        (COOKING, "assets/test/cookingworkbench.prefab", "CookingWorkbench", table("RecipeList:Cook")),
        super::benches_recycler::prefab(),
    ]
}

pub(super) fn recipes() -> Map<String, Value> {
    let recipe = |product: &str, n: i32, blueprint: bool, ingredients: Value, duration: f32| {
        json!({"ProducedItem": format!("item:{product}"), "ProducedItemCount": n, "CanQueueMultiple": true, "RequiresBlueprint": blueprint,
            "Ingredients": ingredients, "MixingDuration": duration})
    };
    let of = |item: &str, n: i32| json!({"Ingredient": format!("item:{item}"), "Count": n});
    let v = json!({
        "RecipeList:Mix": {"Recipes": ["Recipe:Powder", "Recipe:Spear"], "AdditionalRecipeLists": []},
        "RecipeList:Cook": {"Recipes": ["Recipe:Pie"], "AdditionalRecipeLists": ["RecipeList:Mix"]},
        "Recipe:Powder": recipe("test.powder", 10, false, json!([of("test.charcoal", 30), of("test.sulfur", 20)]), 1.0),
        "Recipe:Spear": recipe("test.spear", 1, true, json!([of("test.sulfur", 5)]), 1.0),
        "Recipe:Pie": recipe("test.pie", 1, false, json!([of("test.charcoal", 1)]), 1.0),
    });
    v.as_object().unwrap().clone()
}

impl Lab {
    pub(super) fn open(&mut self, prefab: u32) -> Entity {
        let e = self.spawn(prefab, 1.5);
        self.send(e, RPC_OPEN_LOOT, Vec::new());
        e
    }

    pub(super) fn lay(&mut self, table: Entity, itemid: i32, slot: i8, amount: i32) {
        self.c.give(itemid, amount, 0);
        let (uid, into) = (self.uid(itemid), self.container(table));
        self.move_item(uid, into, slot, amount.cast_unsigned());
    }

    pub(super) fn has(&self, itemid: i32) -> i32 {
        self.c.inventory().containers.0.iter().flat_map(|c| &c.items).filter(|i| i.itemid == itemid).map(|i| i.amount).sum()
    }

    pub(super) fn on(&self, e: Entity, flag: i32) -> bool {
        ctx::has(self.c.h.sim.world(), e, flag)
    }

    pub(super) fn switch(&mut self, table: Entity, on: bool) {
        self.call(table, "MixingTable.SVSwitch", vec![u8::from(on)]);
    }

    pub(super) fn fill(&mut self, table: Entity, recipe: i32, amount: i32) {
        self.call(table, "MixingTable.SV_FillInventoryForRecipe", [recipe.to_le_bytes(), amount.to_le_bytes()].concat());
    }

    /// A repair bench holding a spear at `condition`.
    fn worn_spear(&mut self, condition: f32) -> Entity {
        let e = self.open(REPAIR);
        self.lay(e, SPEAR, 0, 1);
        let mut inv = self.c.h.sim.world_mut().get_mut::<LootInventory>(e).unwrap();
        inv.0.items[0].condition = Some((condition, 100.0));
        e
    }

    fn condition(&self, e: Entity) -> Option<(f32, f32)> {
        self.c.h.sim.world().get::<LootInventory>(e).unwrap().0.items[0].condition
    }

    fn repair(&mut self, e: Entity) -> Option<(f32, f32)> {
        self.call(e, "RepairBench.RepairItem", Vec::new());
        self.condition(e)
    }
}

#[test]
fn a_repair_needs_the_blueprint_and_the_materials_and_costs_maximum_condition() {
    let mut l = Lab::new();
    let e = l.worn_spear(0.0);
    let wood = l.has(WOOD);
    assert_eq!(l.repair(e), Some((0.0, 100.0)), "blueprint not known");
    unlock(l.c.h.sim.world_mut(), l.player, SPEAR);
    if wood == 0 {
        assert_eq!(l.repair(e), Some((0.0, 100.0)), "no wood");
        l.c.give(WOOD, 5, 0);
    }
    let before = l.has(WOOD);
    assert_eq!(l.repair(e), Some((80.0, 80.0)), "a broken item: the whole 0.2");
    assert_eq!(before - l.has(WOOD), 2, "10 wood at a fifth");
    assert_eq!(l.repair(e), Some((80.0, 80.0)));
    assert_eq!(before - l.has(WOOD), 2, "nothing left to repair");
}

#[test]
fn a_skin_comes_off_and_one_not_owned_does_not_go_on() {
    let mut l = Lab::new();
    let e = l.worn_spear(100.0);
    l.c.h.sim.world_mut().get_mut::<LootInventory>(e).unwrap().0.items[0].skin = 9;
    let skin = |l: &Lab| l.c.h.sim.world().get::<LootInventory>(e).unwrap().0.items[0].skin;
    l.call(e, "RepairBench.ChangeSkin", 10_001i32.to_le_bytes().to_vec());
    assert_eq!(skin(&l), 9);
    l.call(e, "RepairBench.ChangeSkin", 0i32.to_le_bytes().to_vec());
    assert_eq!(skin(&l), 0);
}

#[test]
fn a_redirect_item_turns_into_its_base_item_with_its_condition() {
    let mut l = Lab::new();
    let e = l.open(REPAIR);
    l.lay(e, ICE_SPEAR, 0, 1);
    let old = l.uid_in(e, 0);
    l.c.h.sim.world_mut().get_mut::<LootInventory>(e).unwrap().0.items[0].condition = Some((40.0, 90.0));
    l.call(e, "RepairBench.ChangeSkin", 0i32.to_le_bytes().to_vec());
    assert_eq!((l.slot(e, 0), l.condition(e)), (Some((SPEAR, 1, 0)), Some((40.0, 90.0))));
    assert_ne!(l.uid_in(e, 0), old, "a new item");
}

#[test]
fn a_mix_returns_the_excess_and_leaves_the_product_in_stacks() {
    let mut l = Lab::new();
    let t = l.open(MIXING);
    l.lay(t, CHARCOAL, 0, 65);
    l.lay(t, SULFUR, 1, 40);
    l.switch(t, true);
    assert!(l.on(t, ON));
    assert_eq!((l.slot(t, 0), l.has(CHARCOAL)), (Some((CHARCOAL, 60, 0)), 5));
    l.c.run(1.5);
    assert!(l.on(t, ON), "two batches take two seconds");
    l.c.run(1.0);
    assert!(!l.on(t, ON));
    assert_eq!((l.slot(t, 0), l.slot(t, 1), l.slot(t, 2)), (Some((POWDER, 15, 0)), Some((POWDER, 5, 0)), None));
}

#[test]
fn a_mix_stops_when_switched_off_or_when_the_table_changes() {
    let mut l = Lab::new();
    let t = l.open(MIXING);
    l.lay(t, CHARCOAL, 0, 60);
    l.lay(t, SULFUR, 1, 40);
    l.switch(t, true);
    l.c.run(1.2);
    l.switch(t, false);
    assert!(!l.on(t, ON));
    l.c.run(2.0);
    assert_eq!((l.slot(t, 0), l.slot(t, 1)), (Some((CHARCOAL, 60, 0)), Some((SULFUR, 40, 0))), "nothing used");
    l.switch(t, true);
    let (sulfur, main) = (l.uid_in(t, 1), l.c.inventory().containers.0[0].uid);
    l.move_item(sulfur, main, -1, 10);
    assert!(!l.on(t, ON), "an ingredient taken out");
}

#[test]
fn a_recipe_with_a_blueprint_needs_it_and_a_gap_or_a_stranger_matches_nothing() {
    let mut l = Lab::new();
    let t = l.open(MIXING);
    l.lay(t, SULFUR, 0, 5);
    l.switch(t, true);
    assert!(!l.on(t, ON), "blueprint not known");
    unlock(l.c.h.sim.world_mut(), l.player, SPEAR);
    l.lay(t, POWDER, 1, 1);
    assert_eq!(l.slot(t, 1), None, "not an ingredient");
    // sulfur would join the stack in slot 0
    l.lay(t, CHARCOAL, 2, 5);
    assert_eq!(l.slot(t, 2), Some((CHARCOAL, 5, 0)));
    l.switch(t, true);
    assert!(!l.on(t, ON), "a gap");
    let (far, main) = (l.uid_in(t, 2), l.c.inventory().containers.0[0].uid);
    l.move_item(far, main, -1, 5);
    l.switch(t, true);
    assert!(l.on(t, ON));
}

#[test]
fn a_recipe_is_laid_out_from_the_inventory_and_topped_up() {
    let mut l = Lab::new();
    let t = l.open(MIXING);
    l.c.give(CHARCOAL, 100, 0);
    l.c.give(SULFUR, 100, 0);
    l.fill(t, 0, 4);
    assert_eq!(l.slot(t, 0), None, "120 charcoal are not there");
    l.fill(t, 0, 2);
    assert_eq!((l.slot(t, 0), l.slot(t, 1)), (Some((CHARCOAL, 60, 0)), Some((SULFUR, 40, 0))));
    l.fill(t, 0, 1);
    assert_eq!((l.slot(t, 0), l.slot(t, 1)), (Some((CHARCOAL, 90, 0)), Some((SULFUR, 60, 0))), "onto the same recipe");
    l.fill(t, 1, 1);
    assert_eq!((l.slot(t, 0), l.slot(t, 1), l.has(CHARCOAL)), (Some((SULFUR, 5, 0)), None, 100), "another recipe clears the table");
}

#[test]
fn a_dish_and_a_mixture_light_their_own_flag_at_the_cooking_bench() {
    let mut l = Lab::new();
    let t = l.open(COOKING);
    l.lay(t, CHARCOAL, 0, 1);
    l.switch(t, true);
    assert_eq!((l.on(t, RESERVED9), l.on(t, RESERVED10)), (true, false));
    l.c.run(1.5);
    assert_eq!((l.on(t, RESERVED9), l.slot(t, 0)), (false, Some((PIE, 1, 0))));
    let (pie, main) = (l.uid_in(t, 0), l.c.inventory().containers.0[0].uid);
    l.move_item(pie, main, -1, 1);
    l.lay(t, CHARCOAL, 0, 30);
    l.lay(t, SULFUR, 1, 20);
    l.switch(t, true);
    assert_eq!((l.on(t, RESERVED9), l.on(t, RESERVED10)), (false, true));
}
