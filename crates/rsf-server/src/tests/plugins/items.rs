//! OnPlayerViolation, OnItemUse, OnItemAddedToContainer/OnItemRemovedFromContainer and
//! OnFuelConsume at their sites (docs/server/PLUGINS-HOOKS.md).

use std::time::Duration;

use super::super::damage_fixture::player;
use super::super::harness::Harness;
use super::run;
use crate::entity::inventory::PlayerInventory;

pub(super) const ITEMS: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfItems", "rsf", "1.0.0")]
    class RsfItems : RustPlugin
    {
        string seen = "";

        object OnPlayerViolation(BasePlayer player, AntiHackType type, float amount)
        {
            seen += "violation " + type + " " + amount + ";";
            return false;
        }

        object OnItemUse(Item item, int amount)
        {
            seen += "use " + item.info.shortname + " " + amount + ";";
            return amount == 5 ? 2 : (object)null;
        }

        void OnItemAddedToContainer(ItemContainer container, Item item)
        {
            if (container.playerOwner != null) seen += "added " + item.info.shortname + " " + item.amount + ";";
            else if (container.entityOwner is LootableCorpse) seen += "corpse " + item.info.shortname + " " + item.amount + ";";
        }

        void OnItemRemovedFromContainer(ItemContainer container, Item item)
        {
            if (container.playerOwner != null) seen += "removed " + item.info.shortname + ";";
        }

        object OnFuelConsume(BaseOven oven, Item fuel, ItemModBurnable burnable)
        {
            seen += "fuel " + fuel.info.shortname + " " + (burnable != null) + ";";
            return false;
        }

        Item OnFindBurnable(BaseOven oven) => oven.inventory.itemList.Count > 0 ? oven.inventory.itemList[0] : null;

        object CanAcceptItem(ItemContainer container, Item item, int targetPos)
        {
            seen += "accept " + item.info.shortname + " " + targetPos + " " + (container.playerOwner != null) + ";";
            return targetPos == 4 ? ItemContainer.CanAcceptResult.CannotAccept : (object)null;
        }

        [ConsoleCommand("rsf.items")]
        void Seen(ConsoleSystem.Arg arg) { arg.ReplyWith(seen); seen = ""; }
    }
}
"#;

const STONES: i32 = -2_099_697_608;

/// livestock.rs's cow + the player corpse prefab (damage_fixture.rs's, unprotected).
pub(super) fn patch_truth(files: &mut [String]) {
    super::super::livestock::patch_truth(files);
    let mut e: Vec<serde_json::Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(serde_json::json!({"prefabID": super::super::damage_fixture::CORPSE, "path": "assets/prefabs/player/player_corpse.prefab",
        "type": "PlayerCorpse", "typeChain": ["PlayerCorpse", "LootableCorpse", "BaseCorpse", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0}}));
    files[1] = serde_json::Value::Array(e).to_string();
}

pub(super) fn hooks(h: &mut Harness) {
    let p = player(h, 1);
    run(h, "rsf.items");
    assert!(crate::plugins::action_hooks::player_violation(h.sim.world_mut(), p, 3, 2.5), "non-null skips AddViolation");
    assert_eq!(run(h, "rsf.items").as_deref(), Some("violation FlyHack 2.5;"));

    let w = h.sim.world_mut();
    let stones = crate::item_create::create(w, STONES, 10).unwrap();
    let uid = stones.uid;
    assert!(w.get_mut::<PlayerInventory>(p).unwrap().containers.0[crate::item::moves::MAIN].insert(stones).is_ok());
    h.advance(Duration::from_millis(50));
    assert_eq!(run(h, "rsf.items").as_deref(), Some("added stones 10;"), "fired after the step");

    let amount = |h: &Harness| {
        let inv = h.sim.world().get::<PlayerInventory>(p).unwrap();
        inv.containers.find(uid).map(|(c, i)| inv.containers.0[c].items[i].amount)
    };
    crate::building::pay::use_items(h.sim.world_mut(), p, uid, 5);
    assert_eq!(amount(h), Some(8), "OnItemUse's int replaced the amount");
    crate::building::pay::use_items(h.sim.world_mut(), p, uid, 8);
    assert_eq!(amount(h), None, "used up");
    h.advance(Duration::from_millis(50));
    assert_eq!(run(h, "rsf.items").as_deref(), Some("use stones 5;use stones 8;removed stones;"));

    let w = h.sim.world_mut();
    let fire = crate::entity::spawn::spawn_prefab(w, super::super::base_fixture::CAMPFIRE, crate::math::Vec3::new(70.0, 10.0, 0.0), crate::math::Vec3::ZERO, crate::math::Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, fire);
    let fuel = w.get::<crate::loot::LootInventory>(fire).and_then(|l| l.0.items.first().cloned()).unwrap();
    let item = rsf_plugins::HookItem { item_id: fuel.itemid, amount: fuel.amount, skin: fuel.skin };
    assert!(crate::plugins::action_hooks::fuel_consume(w, fire, fuel.uid, item), "non-null skips ConsumeFuel");
    assert_eq!(run(h, "rsf.items").as_deref(), Some("fuel wood True;"));
    let w = h.sim.world_mut();
    assert_eq!(crate::plugins::action_hooks::find_burnable(w, fire), Some(fuel.uid), "OnFindBurnable's Item is the mirrored wood");
    container_use(h, fire, fuel.uid);
    can_accept(h, p);
}

/// LootableCorpse.SetUpContainerFromSource at a death: each item leaves the player's container, then
/// lands in the corpse's (spawn.rs `die_and_respawn`).
pub(super) fn corpse_moves(h: &mut Harness) {
    let seen = run(h, "rsf.items").unwrap_or_default();
    assert!(seen.contains("removed rock;corpse rock 1;removed torch;corpse torch 1;"), "{seen}");
}

/// OnItemUse on a storage's item (a vehicle storage's UseItem, here on a campfire's wood): the
/// mirrored container item, and an `int` replaces the amount.
fn container_use(h: &mut Harness, fire: bevy_ecs::entity::Entity, uid: u64) {
    let wood = |h: &Harness| h.sim.world().get::<crate::loot::LootInventory>(fire).and_then(|l| l.0.find(uid).map(|i| l.0.items[i].amount));
    let before = wood(h).unwrap();
    crate::vehicle::engine::torpedo::use_storage_item(h.sim.world_mut(), fire, uid);
    assert_eq!(wood(h), Some(before - 1));
    assert_eq!(crate::plugins::item_hooks::item_use_in(h.sim.world_mut(), fire, uid, 5), 2, "the hook's int");
    assert_eq!(run(h, "rsf.items").as_deref(), Some("use wood 1;use wood 5;"));
}

/// MoveItem into the belt: CanAcceptItem refuses slot 4, accepts slot 3.
fn can_accept(h: &mut Harness, p: bevy_ecs::entity::Entity) {
    use crate::item::moves::{BELT, MAIN};
    let w = h.sim.world_mut();
    let stones = crate::item_create::create(w, STONES, 10).unwrap();
    let uid = stones.uid;
    assert!(w.get_mut::<PlayerInventory>(p).unwrap().containers.0[MAIN].insert(stones).is_ok());
    h.advance(Duration::from_millis(50));
    run(h, "rsf.items");
    let belt = |h: &Harness| h.sim.world().get::<PlayerInventory>(p).unwrap().containers.0[BELT].clone();
    for (slot, moved) in [(4u8, false), (3, true)] {
        let mut args = uid.to_le_bytes().to_vec();
        args.extend(belt(h).uid.to_le_bytes());
        args.push(slot);
        args.extend(10u32.to_le_bytes());
        args.extend(0i32.to_le_bytes());
        crate::entity::rpc_inventory::move_item(h.sim.world_mut(), p, &args).unwrap();
        assert_eq!(belt(h).find(uid).is_some(), moved, "slot {slot}");
        let seen = run(h, "rsf.items").unwrap_or_default();
        assert_eq!(seen, format!("accept stones {slot} True;"), "asked once, before the move");
    }
    let w = h.sim.world_mut();
    let more = crate::item_create::create(w, STONES, 5).unwrap();
    crate::gather::give::give_item(w, p, more, crate::gather::give::GiveReason::Generic);
    let seen = run(h, "rsf.items").unwrap_or_default();
    assert_eq!(seen, "accept stones 3 True;", "BasePlayer.GiveItem asks at the stack it merges into");
}
