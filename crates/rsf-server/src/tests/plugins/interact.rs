//! plugins/interact_hooks.rs + event_hooks.rs: arguments, cancels and `bool` answers
//! (docs/server/PLUGINS-HOOKS.md).

use std::time::Duration;

use rsf_plugins::{Hook, HookItem};

use super::super::damage_fixture::player;
use super::super::harness::Harness;
use super::{generic, run};
use crate::plugins::{event_hooks as eh, interact_hooks as ih};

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
        object CanAffordUpgrade(BasePlayer player, BaseEntity block, BuildingGrade.Enum grade, ulong skin) { seen += "afford " + grade + ";"; return true; }
        object CanDropActiveItem(BasePlayer player) { seen += "drop?;"; return false; }
        void OnItemCraftCancelled(ItemCraftTask task, ItemCrafter crafter) { seen += "cancel " + task.taskUID + ";"; }
        object OnMeleeAttack(BasePlayer player, HitInfo info) { info.damageTypes.ScaleAll(2f); seen += "melee;"; return null; }
        void OnAirdrop(BaseEntity plane, UnityEngine.Vector3 at) { seen += "airdrop " + at.x + ";"; }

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
    assert!(ih::can_change_code(w, p, p, "1234", true));
    ih::item_research(w, p, p, HookItem { item_id: -1252059217, amount: 1, skin: 0 }, 7);
    assert_eq!(ih::grade_check(w, Hook::CanAffordUpgrade, p, p, 2, 0), Some(true));
    assert_eq!(ih::can_drop_active_item(w, p), Some(false));
    let t = crate::plugins::player_hooks::Task { itemid: -1252059217, uid: 9, amount: 1, skin: 0 };
    crate::plugins::player_hooks::item_craft_cancelled(w, p, &t);
    let mut info = generic(10.0);
    assert!(!eh::melee_attack(w, p, &mut info));
    assert_eq!(info.damage_types.total(), 20.0, "damage changed in place");
    eh::airdrop(w, p, [5.0, 0.0, 0.0]);
    h.advance(Duration::from_millis(50));
    assert_eq!(
        run(h, "rsf.interact").as_deref(),
        Some("closed;sign?;sign 3;buy 2x5;bed 42;code 1234 True;research hatchet;afford Stone;drop?;cancel 9;melee;airdrop 5;")
    );
}
