//! OnEntitySaved, OnClientAuth, CanAffordToPlace, OnPlayerColliderEnable, OnEntityEnter/Leave on a
//! workbench and on entity-less triggers, OnNpcTarget, LootFill's OnLootSpawn and a loose item's
//! OnMaxStackable: arguments and answers. The plugin answers
//! only while `rsf.saves.on` is set (OnEntitySaved and the collider run on every snapshot/spawn).

use rsf_proto::generated::protobuf::{BaseNetworkable, Entity as ProtoEntity};

use crate::plugins::trigger_hooks::{self, TriggerKind};
use crate::plugins::{combat_hooks, hooks, net_hooks, player_hooks, stack_hooks};
use crate::tests::damage_fixture::player;
use crate::tests::harness::Harness;
use crate::tests::plugins::run;

pub(in super::super) const SAVES: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfSaves", "rsf", "1.0.0")]
    class RsfSaves : RustPlugin
    {
        string seen = "";
        bool on;

        void OnEntitySaved(BasePlayer p, BaseNetworkable.SaveInfo info) { if (on) { seen += "saved " + (info.forConnection != null) + ";"; info.msg.baseNetworkable.prefabID = 99; } }
        void OnClientAuth(Network.Connection c) { if (on) { seen += "auth " + c.username + ";"; c.username = "renamed"; } }
        object CanAffordToPlace(BasePlayer p, BaseEntity planner, Construction c) { if (!on) return null; seen += "afford;"; return true; }
        object OnPlayerColliderEnable(BasePlayer p, UnityEngine.CapsuleCollider c) { if (!on) return null; seen += "collider;"; return true; }
        void OnEntityEnter(TriggerWorkbench t, BasePlayer p) { if (on) seen += "bench in;"; }
        void OnEntityLeave(TriggerWorkbench t, BasePlayer p) { if (on) seen += "bench out;"; }
        void OnEntityEnter(TriggerRadiation t, BasePlayer p) { if (on) seen += "rad in " + t.transform.position.y + ";"; }
        void OnEntityLeave(TriggerSafeZone t, BasePlayer p) { if (on) seen += "safe out;"; }
        object OnMaxStackable(Item item) { if (!on) return null; seen += "max " + (item.parent == null) + ";"; return 7; }
        object OnNpcTarget(BaseEntity npc, BaseEntity target) { if (!on) return null; seen += "npc;"; return true; }
        object OnLootSpawn(LootFill fill) { if (!on) return null; seen += "fill;"; return true; }

        [ConsoleCommand("rsf.saves.on")]
        void On(ConsoleSystem.Arg arg) { on = arg.GetBool(0); arg.ReplyWith("ok"); }

        [ConsoleCommand("rsf.saves")]
        void Seen(ConsoleSystem.Arg arg) { arg.ReplyWith(seen); seen = ""; }
    }
}
"#;

pub(in super::super) fn hooks(h: &mut Harness) {
    let p = player(h, 1);
    assert_eq!(run(h, "rsf.saves.on 1").as_deref(), Some("ok"));
    let w = h.sim.world_mut();
    let mut msg = ProtoEntity { base_networkable: Some(Box::new(BaseNetworkable { prefab_id: 1, ..Default::default() })), ..Default::default() };
    assert!(net_hooks::entity_saved(w, p, p, &mut msg), "edited");
    assert_eq!(msg.base_networkable.as_ref().map(|b| b.prefab_id), Some(99), "the plugin's edit replaces the proto");
    let conn = w.get::<crate::entity::player::Player>(p).and_then(|pl| pl.owner).expect("connected");
    crate::conn::connection_mut(w, conn).expect("conn").user.username = "bob".into();
    crate::plugins::client_auth(w, conn);
    assert_eq!(crate::conn::connection(w, conn).map(|c| c.user.username.as_str()), Some("renamed"));
    assert_eq!(hooks::can_afford_to_place(w, p, p, 7), Some(true), "the bool answers");
    assert!(player_hooks::player_collider_enable(w, p), "non-null: the collider stays off");
    trigger_hooks::moved(w, TriggerKind::Workbench, p, &[], &[p]);
    trigger_hooks::moved(w, TriggerKind::Workbench, p, &[p], &[]);
    assert!(combat_hooks::npc_target(w, p, p), "non-null: not a target");
    assert!(player_hooks::loot_fill(w, p, p), "non-null: no fill");
    trigger_hooks::world_enter(w, TriggerKind::Radiation, 3, [1.0, 2.0, 3.0], p);
    trigger_hooks::world_leave(w, TriggerKind::SafeZone, 0, [0.0; 3], p);
    let loose = crate::item::Item::new(77, w.resource::<crate::truth::ItemDefinitions>().by_name("wood").expect("wood"), 5, 0);
    assert_eq!(stack_hooks::max_stackable_loose(w, p, &loose), Some(7), "a loose item's int");
    assert_eq!(run(h, "rsf.saves.on 0").as_deref(), Some("ok"));
    assert_eq!(run(h, "rsf.saves").as_deref(), Some("saved True;auth bob;afford;collider;bench in;bench out;npc;fill;rad in 2;safe out;max True;"));
}
