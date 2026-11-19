//! plugins/stack_hooks.rs, net_hooks.rs, trigger_hooks.rs and OnEventTrigger: arguments and answers
//! (docs/server/PLUGINS-HOOKS.md). The plugin answers only while `rsf.stacks.on` is set.

use crate::tests::damage_fixture::player;
use crate::tests::harness::Harness;
use crate::tests::plugins::{barrel, entity, run};
use crate::plugins::trigger_hooks::TriggerKind;
use crate::plugins::{event_hooks, net_hooks, stack_hooks, trigger_hooks};

pub(in super::super) const STACKS: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfStacks", "rsf", "1.0.0")]
    class RsfStacks : RustPlugin
    {
        string seen = "";
        bool on;

        object OnEventTrigger(TriggeredEventPrefab ev) { if (!on) return null; seen += "event " + ev.name + " " + ev.targetPrefab.resourcePath + ";"; return true; }
        object CanNetworkTo(BaseNetworkable e, BasePlayer p) { if (!on || e == p) return null; seen += "net " + (e is BasePlayer) + ";"; return false; }
        Item OnItemSplit(Item item, int amount)
        {
            if (!on) return null;
            item.amount -= amount + 1;
            seen += "split " + amount + ";";
            return ItemManager.CreateByItemID(item.info.itemid, amount + 1, 77);
        }
        void OnSurveyGather(BaseEntity charge, Item item) { if (on) { item.amount = 3; seen += "survey;"; } }
        object OnMaxStackable(Item item) { if (!on) return null; seen += "max " + item.amount + ";"; return 5; }
        object OnEntityEnter(TargetTrigger t, BasePlayer p) { if (!on) return null; seen += "enter " + (t.GetComponent<BaseEntity>() != null) + ";"; return true; }

        [ConsoleCommand("rsf.stacks.on")]
        void On(ConsoleSystem.Arg arg) { on = arg.GetBool(0); arg.ReplyWith("ok"); }

        [ConsoleCommand("rsf.stacks")]
        void Seen(ConsoleSystem.Arg arg) { arg.ReplyWith(seen); seen = ""; }
    }
}
"#;

pub(in super::super) fn hooks(h: &mut Harness) {
    let p = player(h, 1);
    let id = barrel(h, 40.0);
    let target = entity(h, id).unwrap();
    assert_eq!(run(h, "rsf.stacks.on 1").as_deref(), Some("ok"));
    let w = h.sim.world_mut();
    let ev: crate::events::data::TriggeredEvent = serde_json::from_value(serde_json::json!({
        "type": "TriggeredEventPrefab", "targetPrefab": "assets/prefabs/npc/cargo plane/cargo_plane.prefab",
    }))
    .unwrap();
    assert!(event_hooks::event_trigger(w, "event_airdrop", &ev), "non-null: no event");
    assert_eq!(net_hooks::can_network_to(w, target, p), Some(false), "the bool answers");
    assert_eq!(net_hooks::can_network_to(w, p, p), None, "null: ask our port");

    let defs = w.resource::<crate::truth::ItemDefinitions>();
    let mut wood = crate::item::Item::new(901, defs.by_name("wood").unwrap(), 1, 0);
    let charge = stack_hooks::survey_charge(w, target);
    stack_hooks::survey_gather(w, charge.as_ref(), &mut wood);
    assert_eq!(wood.amount, 3, "the item changed in place");
    wood.amount = 10;
    let a = stack_hooks::item_split(w, p, &wood, 3).expect("an Item answers");
    assert_eq!((a.source_amount, a.amount, a.skin), (6, 4, 77), "source written back, the plugin's item");
    assert!(stack_hooks::item_split(w, p, &wood, 10).is_none(), "SplitItem's amount checks come first");
    let main = w.get::<crate::entity::inventory::PlayerInventory>(p).unwrap().containers.0[0].uid;
    assert_eq!(stack_hooks::max_stackable(w, main, &wood, 1000), Some(5), "the int replaces MaxStackable's");
    assert!(trigger_hooks::entity_enter(w, TriggerKind::Target, target, p), "non-null: kept out");
    let mut refused = Vec::new();
    let inside = trigger_hooks::admit(w, TriggerKind::Target, target, &[], &mut refused, vec![p]);
    assert!(inside.is_empty() && refused == vec![p]);
    let inside = trigger_hooks::admit(w, TriggerKind::Target, target, &[], &mut refused, vec![p]);
    assert!(inside.is_empty(), "refused until it leaves: not asked again");
    let wood_id = wood.itemid;
    let (uid, _) = crate::tests::metabolism_fixture::give(h, 1, wood_id, 10);
    let w = h.sim.world_mut();
    let got = crate::building::pay::take(w, p, wood_id, 3);
    let left = w.get::<crate::entity::inventory::PlayerInventory>(p).unwrap().containers.item(uid).map(|i| i.amount);
    let got: Vec<_> = got.iter().map(|i| (i.amount, i.skin)).collect();
    assert_eq!((got, left), (vec![(4, 77)], Some(6)), "Take's SplitItem asks OnItemSplit");
    // Whole: no split asked; later fixtures expect no wood on the player.
    crate::building::pay::take(w, p, wood_id, 6);
    let mut c = w.get::<crate::loot::LootInventory>(target).unwrap().0.clone();
    c.items.clear();
    for n in [3, 10] {
        let item = crate::item_create::create(w, wood_id, n).unwrap();
        assert!(crate::loot::move_to_gated(w, target, &mut c, item).is_none());
    }
    let stacks: Vec<_> = c.items.iter().map(|i| i.amount).collect();
    // The rest's retry asks the full stack again, as MoveToContainer's recursion does.
    assert_eq!(stacks, [5, 8], "the 3 stack's max is the answer; the rest takes a slot");
    // Per call: the give's GetIdealPickupContainer asks the loose 10; the settled placement's
    // repeat of the 3 stack's question fires after the distinct ones.
    assert_eq!(
        run(h, "rsf.stacks").as_deref(),
        Some("event assets/bundled/prefabs/world/event_airdrop.prefab assets/prefabs/npc/cargo plane/cargo_plane.prefab;net False;survey;split 3;max 10;enter True;enter True;max 10;split 3;max 3;max 5;max 3;")
    );
    assert_eq!(run(h, "rsf.stacks.on 0").as_deref(), Some("ok"));
}
