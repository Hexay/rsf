//! The RPC guard hooks at a port's inline guard (`rpc_surface::guards::test`), the engine hooks
//! (`interact_hooks::engine`) and CanCombineDroppedItem on two real drops.

use rsf_vehicle::engine::EngineHook;

use super::super::damage_fixture::player;
use super::super::harness::Harness;
use super::run;
use crate::rpc_surface::{Guard, guards};

pub(super) const GUARDS: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfGuards", "rsf", "1.0.0")]
    class RsfGuards : RustPlugin
    {
        string seen = "";
        bool deny;

        object OnEntityVisibilityCheck(BaseEntity e, BasePlayer p, uint id, string name, float max) { seen += "vis " + name + " " + id + " " + max + ";"; return deny ? (object)false : null; }
        object OnEntityDistanceCheck(BaseEntity e, BasePlayer p, uint id, string name, float max, bool parent) { seen += "dist " + name + " " + max + " " + parent + ";"; return null; }
        object OnEngineStart(BaseEntity v, BasePlayer p) { seen += "start " + (p != null) + ";"; return deny ? (object)true : null; }
        void OnEngineStarted(BaseEntity v, BasePlayer p) { seen += "started;"; }
        void OnEngineStartFinished(BaseEntity v) { seen += "finished;"; }
        object OnEngineStop(BaseEntity v) { seen += "stop;"; return null; }
        void OnEngineStopped(BaseEntity v) { seen += "stopped;"; }
        object CanCombineDroppedItem(BaseEntity a, BaseEntity b) { seen += "combine " + Shown(a) + "+" + Shown(b) + ";"; return null; }

        void OnItemAction(Item item, string action, BasePlayer p) { if (action == "rsf.bp") seen += "bp " + ItemManager.FindItemDefinition(item.blueprintTarget)?.shortname + ";"; }

        static string Shown(BaseEntity e) { var i = (e as WorldItem)?.item; return i == null ? "none" : i.info.shortname + " " + i.amount; }

        [ConsoleCommand("rsf.guards")]
        void Seen(ConsoleSystem.Arg arg) { arg.ReplyWith(seen); seen = ""; deny = true; }
    }
}
"#;

pub(super) fn hooks(h: &mut Harness) {
    let (p, q) = (player(h, 1), player(h, 1));
    run(h, "rsf.guards");
    let w = h.sim.world_mut();
    crate::combat::assist::rpc_assist(w, p, q);
    let lock = Guard::MaxDistance { max: 3.0, check_parent: true };
    guards::test_named(w, p, q, "RPC_TakeLock", lock);
    for hook in [EngineHook::Start, EngineHook::Started, EngineHook::StartFinished, EngineHook::Stop, EngineHook::Stopped] {
        crate::plugins::interact_hooks::engine(w, q, hook, Some(p));
    }
    let assist = crate::combat::assist::RPC_ASSIST;
    assert_eq!(
        run(h, "rsf.guards").as_deref(),
        Some(format!("vis RPC_Assist {assist} 3;dist RPC_TakeLock 3 True;start True;started;finished;stop;stopped;").as_str())
    );
    let w = h.sim.world_mut();
    assert!(!guards::test(w, p, q, assist, Guard::IsVisible(100.0)), "a plugin's false fails the guard");
    assert!(crate::plugins::interact_hooks::engine(w, q, EngineHook::Start, None), "non-null cancels the start");
    assert_eq!(run(h, "rsf.guards").as_deref(), Some(format!("vis RPC_Assist {assist} 100;start False;").as_str()));
}

/// Two dropped stacks meeting: CanCombineDroppedItem's proxies carry the server's items
/// (StackModifier reads `item`); RsfInteract's `false` keeps them apart.
pub(super) fn combine_drops(h: &mut Harness) {
    use crate::entity::inventory::create_item;
    use crate::entity::world_item::{WorldItem, drop};
    let w = h.sim.world_mut();
    let at = crate::math::Vec3::new(3.0, 30.0, 4.0);
    let stacks = [5, 3].map(|n| {
        let mut wood = create_item(w, "wood").unwrap();
        wood.amount = n;
        drop(w, wood, at).unwrap()
    });
    assert!(!crate::item_physics::merge::on_dropped_on(w, stacks[0], stacks[1]), "a non-null answer: no merge");
    assert!(stacks.iter().all(|&e| w.get::<WorldItem>(e).is_some()), "both stacks stay");
    assert_eq!(run(h, "rsf.guards").as_deref(), Some("combine wood 5+wood 3;"));
}

/// A blueprint in the player's mirror carries its target (BlueprintShare's `blueprintTargetDef`).
pub(super) fn blueprint_target(h: &mut Harness) {
    let p = player(h, 1);
    let w = h.sim.world_mut();
    // The harness's item set has no `blueprintbase`: any item carries instanceData.
    let mut bp = crate::entity::inventory::create_item(w, "wood").unwrap();
    let hatchet = rsf_proto::generated::protobuf::ItemInstanceData { blueprint_target: -1252059217, ..Default::default() };
    bp.instance_data = Some(Box::new(hatchet));
    let uid = bp.uid;
    crate::gather::give::give_item(w, p, bp, crate::gather::give::GiveReason::Generic);
    h.advance(std::time::Duration::from_millis(50));
    crate::plugins::player_hooks::item_action(h.sim.world_mut(), p, uid, "rsf.bp");
    // The step also ran the two drops' contact merge (item_physics::merge::on_contacts), both ways.
    assert_eq!(run(h, "rsf.guards").as_deref(), Some("combine wood 3+wood 5;combine wood 5+wood 3;bp hatchet;"));
}
