//! plugins/device_hooks.rs, CanWearItem and OnLoseCondition: arguments, cancels, the ref amount
//! (docs/server/PLUGINS-HOOKS.md).

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_plugins::Hook;

use super::super::damage_fixture::player;
use super::super::harness::Harness;
use super::run;
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::{MAIN, WEAR};
use crate::plugins::device_hooks as dh;

/// building_fixture's `door.hinged.wood` (condition 100).
const DOOR: i32 = 1_729_120_840;

pub(super) const DEVICES: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfDevices", "rsf", "1.0.0")]
    class RsfDevices : RustPlugin
    {
        string seen = "";

        object CanWearItem(PlayerInventory inv, Item item, int slot)
        {
            seen += "wear " + item.info.itemid + " " + slot + " " + (inv.baseEntity != null) + ";";
            return slot != 1;
        }
        void OnLoseCondition(Item item, ref float amount) { seen += "lose " + item.info.itemid + " " + amount + " " + (item.GetOwnerPlayer() != null) + ";"; amount /= 2f; }
        object OnTurretClearList(BaseEntity t, BasePlayer p) { seen += "clear;"; return true; }
        object OnCardSwipe(BaseEntity reader, BaseEntity card, BasePlayer p) { seen += "swipe " + (p != null) + ";"; return true; }
        object OnElevatorMove(BaseEntity e, int floor) { seen += "floor " + floor + ";"; return true; }
        object OnElevatorButtonPress(BaseEntity lift, BasePlayer p, int target, bool relative) { seen += "button " + target + " " + relative + ";"; return null; }
        object OnPlayerLand(BasePlayer p, float f) { seen += "land " + f + ";"; return true; }
        void OnPlayerCorpseSpawned(BasePlayer p, BaseEntity corpse) { seen += "corpse;"; }

        [ConsoleCommand("rsf.devices")]
        void Seen(ConsoleSystem.Arg arg) { arg.ReplyWith(seen); seen = ""; }
    }
}
"#;

pub(super) fn hooks(h: &mut Harness) {
    let p = player(h, 1);
    run(h, "rsf.devices");
    let w = h.sim.world_mut();
    assert!(dh::pair(w, Hook::OnTurretClearList, p, p), "non-null cancels");
    assert!(dh::card_swipe(w, p, p, p));
    assert!(dh::elevator_move(w, p, 2));
    assert!(!dh::elevator_button(w, p, p, 1, true), "null goes on");
    assert!(dh::player_land(w, p, 0.5));
    dh::pair(w, Hook::OnPlayerCorpseSpawned, p, p);
    assert_eq!(run(h, "rsf.devices").as_deref(), Some("clear;swipe True;floor 2;button 1 True;land 0.5;corpse;"));
    wear_and_lose(h, p);
}

/// MoveItem of a door (not wearable) into the wear container: CanWearItem's `false` refuses slot
/// 1, its `true` replaces vanilla's check at slot 0; then OnLoseCondition halves a loss on it.
fn wear_and_lose(h: &mut Harness, p: Entity) {
    let w = h.sim.world_mut();
    let door = crate::item_create::create(w, DOOR, 1).unwrap();
    let uid = door.uid;
    assert!(door.condition.is_some(), "the fixture's door has a condition");
    assert!(w.get_mut::<PlayerInventory>(p).unwrap().containers.0[MAIN].insert(door).is_ok());
    h.advance(Duration::from_millis(50));
    let wear = |h: &Harness| h.sim.world().get::<PlayerInventory>(p).unwrap().containers.0[WEAR].clone();
    for (slot, worn) in [(1u8, false), (0, true)] {
        let mut args = uid.to_le_bytes().to_vec();
        args.extend(wear(h).uid.to_le_bytes());
        args.push(slot);
        args.extend(1u32.to_le_bytes());
        args.extend(0i32.to_le_bytes());
        crate::entity::rpc_inventory::move_item(h.sim.world_mut(), p, &args).unwrap();
        assert_eq!(wear(h).find(uid).is_some(), worn, "slot {slot}");
        assert_eq!(run(h, "rsf.devices"), Some(format!("wear {DOOR} {slot} True;")), "asked once, before the move");
    }
    h.advance(Duration::from_millis(50));
    let left = crate::plugins::item_hooks::lose_condition(h.sim.world_mut(), p, uid, 10.0);
    assert_eq!(left, 5.0, "the plugin's ref amount");
    assert_eq!(run(h, "rsf.devices"), Some(format!("lose {DOOR} 10 True;")));
}
