//! plugins/interact_hooks.rs + event_hooks.rs: arguments, cancels and `bool` answers
//! (docs/server/PLUGINS-HOOKS.md).

use std::time::Duration;

use rsf_plugins::{Hook, HookItem};

use super::super::damage_fixture::player;
use super::super::harness::Harness;
use super::{generic, run};
use crate::plugins::{event_hooks as eh, interact_hooks as ih};

#[path = "stacks.rs"]
mod stacks;
pub(super) use stacks::STACKS;
#[path = "saves.rs"]
mod saves;
pub(super) use saves::SAVES;

pub(super) const INTERACT: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfInteract", "rsf", "1.0.0")]
    class RsfInteract : RustPlugin
    {
        string seen = "";

        void OnDoorClosed(BaseEntity door, BasePlayer player) { seen += "closed;"; }
        object CanUpdateSign(BasePlayer player, BaseEntity sign) { seen += "sign?;"; return false; }
        void OnSignUpdated(BaseEntity sign, BasePlayer player, int frame) { seen += "sign " + frame + ";"; }
        object OnBuyVendingItem(BaseEntity vm, BasePlayer player, int order, int count) { seen += "buy " + order + "x" + count + ";"; return true; }
        object CanAssignBed(BasePlayer player, BaseEntity bag, ulong target) { seen += "bed " + target + ";"; return null; }
        object CanChangeCode(BasePlayer player, BaseEntity l, string code, bool guest) { seen += "code " + code + " " + guest + ";"; return false; }
        void OnItemResearch(BaseEntity table, Item item, BasePlayer player) { seen += "research " + item.info.shortname + ";"; }
        object CanResearchItem(BasePlayer player, Item item) { seen += "canresearch " + (item == null) + ";"; return false; }
        object CanAffordUpgrade(BasePlayer player, BaseEntity block, BuildingGrade.Enum grade, ulong skin) { seen += "afford " + grade + ";"; return true; }
        object CanDropActiveItem(BasePlayer player) { seen += "drop?;"; return false; }
        void OnItemCraftCancelled(ItemCraftTask task, ItemCrafter crafter) { seen += "cancel " + task.taskUID + ";"; }
        object CanCraft(PlayerBlueprints bps, ItemDefinition def, int skin) { seen += "bp " + def.shortname + " " + skin + " " + (bps != null) + ";"; return true; }
        object OnMeleeAttack(BasePlayer player, HitInfo info) { info.damageTypes.ScaleAll(2f); seen += "melee;"; return null; }
        void OnAirdrop(BaseEntity plane, UnityEngine.Vector3 at) { seen += "airdrop " + at.x + ";"; }
        object CanBeTargeted(BaseCombatEntity target, UnityEngine.MonoBehaviour turret) { seen += "target?;"; return false; }
        object CanUseVending(BasePlayer player, BaseEntity vm) { seen += "vend?;"; return true; }
        object OnServerMessage(string m, string name, string color, ulong id) { if (m != "hi") return null; seen += "msg " + m + " " + name + " " + color + ";"; return true; }
        object OnClientCommand(Network.Connection conn, string command) { seen += "cmd " + command + " " + conn.userid + ";"; return command == "quit" ? (object)true : null; }
        void OnCargoShipHarborArrived(BaseEntity ship) { seen += "docked;"; }
        object CanCombineDroppedItem(BaseEntity a, BaseEntity b) { seen += "combine?;"; return false; }
        object OnVendingTransaction(BaseEntity vm, BasePlayer buyer, int order, int n, ItemContainer c) { seen += "trade " + order + "x" + n + (c == null) + ";"; return false; }
        object CanPurchaseItem(BasePlayer b, Item item, System.Action<BasePlayer, Item> cb, BaseEntity vm, ItemContainer c) { seen += "purchase " + item.info.shortname + "x" + item.amount + " " + item.uid.Value + (cb == null) + (c == null) + ";"; return 1; }
        object OnInputUpdate(BaseEntity e, int amount, int slot) { seen += "input " + amount + " " + slot + ";"; return true; }
        object OnExcavatorSuppliesRequest(BaseEntity c, BasePlayer p) { seen += "supply?;"; return false; }
        void OnExcavatorSuppliesRequested(BaseEntity c, BasePlayer p, BaseEntity plane) { seen += "supplied " + (plane != null) + ";"; }
        object OnTurretToggle(BaseEntity t) { seen += "toggle;"; return false; }
        object OnExplosiveDud(BaseEntity e) { seen += "dud;"; return true; }
        object OnMlrsFire(BaseEntity m, BasePlayer p) { seen += "mlrs;"; return true; }
        object OnQuarryGather(BaseEntity q, Item item) { item.amount *= 2; seen += "quarry;"; return null; }
        object OnPayForPlacement(BasePlayer p, BaseEntity planner, Construction c) { seen += "pay " + c.prefabID + ";"; return true; }
        void OnTurretStartup(BaseEntity t) { seen += "up;"; }
        object CanLock(BasePlayer p, BaseEntity l) { seen += "lock?;"; return false; }
        void OnCodeChanged(BasePlayer p, BaseEntity l, string code, bool guest) { seen += "code! " + code + ";"; }
        object CanRenameBed(BasePlayer p, BaseEntity bag, string name) { seen += "rename " + name + ";"; return true; }
        object OnVendingShopRename(BaseEntity vm, string name, BasePlayer p) { seen += "shop " + name + ";"; return true; }

        [ConsoleCommand("rsf.interact")]
        void Seen(ConsoleSystem.Arg arg) { arg.ReplyWith(seen); seen = ""; }
    }
}
"#;

pub(super) fn hooks(h: &mut Harness) {
    let p = player(h, 1);
    run(h, "rsf.interact");
    let w = h.sim.world_mut();
    ih::pair(w, Hook::OnDoorClosed, p, p);
    assert_eq!(ih::answer(w, Hook::CanUpdateSign, p, p), Some(false), "the bool is the answer");
    ih::sign_updated(w, p, p, Some(3));
    assert!(ih::buy_vending_item(w, p, p, 2, 5), "non-null cancels");
    assert!(!ih::can_assign_bed(w, p, p, 42), "null goes on");
    assert!(ih::change_code(w, Hook::CanChangeCode, p, p, "1234", true));
    ih::item_research(w, p, p, HookItem { item_id: -1252059217, amount: 1, skin: 0 }, 7);
    assert!(ih::can_research(w, p, p), "non-null: no research (no slot 0 item: null)");
    assert_eq!(ih::grade_check(w, Hook::CanAffordUpgrade, p, p, 2, 0), Some(true));
    assert_eq!(ih::answer_one(w, Hook::CanDropActiveItem, p), Some(false));
    let t = crate::plugins::player_hooks::Task { itemid: -1252059217, uid: 9, amount: 1, skin: 0 };
    crate::plugins::player_hooks::item_craft_cancelled(w, p, &t);
    assert_eq!(crate::plugins::player_hooks::blueprints_can_craft(w, p, -1252059217, 5), Some(true), "the bool is the answer");
    let mut info = generic(10.0);
    assert!(!eh::melee_attack(w, p, &mut info));
    assert_eq!(info.damage_types.total(), 20.0, "damage changed in place");
    eh::airdrop(w, p, [5.0, 0.0, 0.0]);
    assert_eq!(ih::answer(w, Hook::CanBeTargeted, p, p), Some(false));
    assert_eq!(ih::answer(w, Hook::CanUseVending, p, p), Some(true));
    assert!(crate::plugins::server_hooks::server_message(w, "hi", "SERVER", "#eee", 0), "non-null: not sent");
    assert!(crate::plugins::server_hooks::client_command(w, p, "quit"));
    assert!(!crate::plugins::server_hooks::client_command(w, p, "status"));
    eh::one(w, Hook::OnCargoShipHarborArrived, p);
    assert!(ih::pair(w, Hook::CanCombineDroppedItem, p, p), "non-null: no merge");
    assert_eq!(ih::vending_transaction(w, p, p, 1, 3), Some(false), "the bool is returned");
    let sold = crate::item::Item::new(77, w.resource::<crate::truth::ItemDefinitions>().by_name("wood").expect("wood"), 4, 0);
    assert_eq!(ih::can_purchase_item(w, p, p, &sold), Some(false), "non-bool non-null: false");
    // non-null returns before the node is read: no IO node needed
    let id = crate::deployable::ctx::net_id(w, p);
    crate::io::with_io(w, |io| rsf_io::base::update_from_input(io, id, 7, 2));
    assert!(eh::supplies(w, Hook::OnExcavatorSuppliesRequest, p, p, None), "non-null: no plane");
    eh::supplies(w, Hook::OnExcavatorSuppliesRequested, p, p, Some(p));
    assert!(crate::plugins::device_hooks::turret_toggle(w, p));
    assert!(eh::one(w, Hook::OnExplosiveDud, p));
    assert!(ih::pair(w, Hook::OnMlrsFire, p, p));
    let mut ore = HookItem { item_id: -1252059217, amount: 5, skin: 0 };
    assert!(!crate::plugins::hooks::quarry_gather(w, p, &mut ore));
    assert_eq!(ore.amount, 10, "the item changed in place");
    assert!(crate::plugins::hooks::pay_for_placement(w, p, p, 7));
    eh::one(w, Hook::OnTurretStartup, p);
    assert!(ih::pair(w, Hook::CanLock, p, p));
    ih::change_code(w, Hook::OnCodeChanged, p, p, "4321", false);
    assert!(ih::text(w, Hook::CanRenameBed, p, p, "home"));
    assert!(ih::text(w, Hook::OnVendingShopRename, p, p, "shop"));
    h.advance(Duration::from_millis(50));
    let uid = h.sim.world().get::<crate::entity::player::Player>(p).map_or(0, |pl| pl.userid);
    let tail = format!("target?;vend?;msg hi SERVER #eee;cmd quit {uid};cmd status {uid};docked;combine?;trade 1x3True;purchase woodx4 77TrueTrue;input 7 2;supply?;supplied True;toggle;dud;mlrs;quarry;pay 7;up;lock?;code! 4321;rename home;shop shop;");
    assert_eq!(
        run(h, "rsf.interact").as_deref(),
        Some(format!("closed;sign?;sign 3;buy 2x5;bed 42;code 1234 True;research hatchet;canresearch True;afford Stone;drop?;cancel 9;bp hatchet 5 True;melee;airdrop 5;{tail}").as_str())
    );
    stacks::hooks(h);
    saves::hooks(h);
}
