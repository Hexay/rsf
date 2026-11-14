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

        [ConsoleCommand("rsf.items")]
        void Seen(ConsoleSystem.Arg arg) { arg.ReplyWith(seen); seen = ""; }
    }
}
"#;

const STONES: i32 = -2_099_697_608;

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
}
