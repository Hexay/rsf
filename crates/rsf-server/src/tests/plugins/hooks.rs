//! CUI through the server's CommunityEntity, and the gather / pickup / build hooks, with a plugin
//! of ours (`HOOKS`) that records what it saw (`rsf.hooks` replies and clears it).

use rsf_net::{ConsoleCommandC2S, Packet, Payload, RpcMessage};

use super::super::gather::{CLOTH, Player, WOOD, notes};
use super::super::harness::packets;
use crate::entity::{NetIndex, Networkable};
use crate::net::NetCommand;
use crate::loot::pickup::PICKUP;
use crate::math::Vec3;
use crate::testing::synthetic::{BARREL, HEMP, PINE};

pub(super) const HOOKS: &str = r#"
using System.Collections.Generic;
using Oxide.Game.Rust.Cui;
using UnityEngine;

namespace Oxide.Plugins
{
    [Info("RsfHooks", "rsf", "1.0.0")]
    class RsfHooks : RustPlugin
    {
        bool block;
        string seen = "";

        [ChatCommand("ui")]
        void Ui(BasePlayer player, string command, string[] args)
        {
            CuiHelper.AddUi(player, "[{\"name\":\"rsf\"}]");
            CuiHelper.DestroyUi(player, "rsf");
            CuiHelper.DestroyUi(player, new List<string> { "a", "b" });
        }

        [ChatCommand("grp")]
        void Grp(BasePlayer player, string command, string[] args) =>
            player.ClientRPC(RpcTarget.NetworkGroup("SignalFromServer", player), 3, 0UL);

        object OnDispenserGather(ResourceDispenser dispenser, BaseEntity entity, Item item)
        {
            seen += $"gather {dispenser.gatherType} {item.info.shortname} {item.amount};";
            item.amount *= 3;
            return null;
        }

        void OnDispenserGathered(ResourceDispenser dispenser, BaseEntity entity, Item item) => seen += $"gathered {item.amount};";

        object OnCollectiblePickup(CollectibleEntity entity, BasePlayer player, bool eat)
        {
            seen += $"pickup {eat};";
            return block ? (object)true : null;
        }

        void OnCollectiblePickedup(CollectibleEntity entity, BasePlayer player, Item item)
        {
            seen += $"pickedup {item.info.shortname} {item.amount};";
            item.amount++;
        }

        // The test's "planner" is a barrel: BaseEntity, not Planner.
        object CanBuild(BaseEntity planner, Construction prefab, Construction.Target target)
        {
            seen += $"canbuild {prefab.prefabID} {target.player.userID} {target.entity?.net.ID.Value} {target.position.x};";
            return block ? (object)false : null;
        }

        void OnEntityBuilt(BaseEntity planner, UnityEngine.GameObject go) => seen += $"built {go.ToBaseEntity().net.ID.Value};";

        object CanPickupEntity(BasePlayer player, BaseCombatEntity e)
        {
            seen += $"canpickup {player.userID} {e.net.ID.Value};";
            return block ? (object)false : null;
        }

        [ConsoleCommand("rsf.hooks")]
        void Hooks(ConsoleSystem.Arg arg)
        {
            if (arg.HasArgs()) block = arg.GetString(0) == "block";
            arg.ReplyWith(seen);
            seen = "";
        }
    }
}
"#;

fn hooks(p: &mut Player, arg: &str) -> String {
    crate::console::run_server(p.h.sim.world_mut(), &format!("rsf.hooks {arg}")).unwrap_or_default()
}

fn community(p: &Player) -> u64 {
    let w = p.h.sim.world();
    let id = w.resource::<NetIndex>().0.iter().map(|(id, &e)| (id.0, e));
    id.filter(|&(_, e)| w.get::<Networkable>(e).is_some_and(|n| n.prefab_id == crate::plugins::COMMUNITY_PREFAB))
        .map(|(id, _)| id)
        .next()
        .expect("the plugin host spawned a CommunityEntity")
}

/// The join's output: Oxide's IOnPlayerConnected sends the CommunityEntity's snapshot.
pub(super) fn community_snapshot_on_join(p: &Player, join: &[NetCommand]) {
    let id = community(p);
    let sent = packets(join, 1).into_iter().any(|pk| matches!(&pk, Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == id)));
    assert!(sent, "community snapshot to the joining player");
}

/// `/ui`: AddUI and DestroyUI (`NetWrite.String`), DestroyUIs (`CommunityEntity_DestroyUIs`), all as
/// vanilla's ClientRPC writes them, from the community entity.
pub(super) fn cui(p: &mut Player) {
    let id = community(p);
    let out = p.h.send(1, ConsoleCommandC2S("chat.say \"/ui\"".into()).encode().unwrap());
    let rpcs: Vec<RpcMessage> = packets(&out, 1)
        .into_iter()
        .filter_map(|pk| match pk {
            Packet::RpcMessage(r) if r.entity == id => Some(*r),
            _ => None,
        })
        .collect();
    let string = |s: &str| [(s.len() as u32).to_le_bytes().as_slice(), s.as_bytes()].concat();
    let want = [
        (804_751_572, string(r#"[{"name":"rsf"}]"#)),
        (3_571_246_553, string("rsf")),
        (2_458_396_303, vec![0x0a, 1, b'a', 0x0a, 1, b'b']),
    ];
    let got: Vec<_> = rpcs.into_iter().map(|r| (r.name_id, r.args)).collect();
    assert_eq!(got, want);
}

/// `/grp`: a ClientRPC to the player's network group reaches its subscribers (the player itself).
pub(super) fn group_rpc(p: &mut Player) {
    let me = super::super::damage_fixture::player(&p.h, 1);
    let id = p.h.sim.world().get::<Networkable>(me).unwrap().id.0;
    // `StringPool.Get("SignalFromServer")` (truth stringpool.json; the harness pool lacks it).
    let name = 1_474_532_722;
    let out = p.h.send(1, ConsoleCommandC2S("chat.say \"/grp\"".into()).encode().unwrap());
    let pks = packets(&out, 1);
    let sent = pks.iter().any(|pk| matches!(pk, Packet::RpcMessage(r) if r.entity == id && r.name_id == name));
    assert!(sent, "group ClientRPC to the subscriber: {:?} want {id} {name}", super::super::harness::names(&pks));
}

/// OnDispenserGather triples a pine's wood (OnDispenserGathered sees it); OnCollectiblePickup blocks
/// a hemp pickup, then lets it, and OnCollectiblePickedup adds one cloth.
pub(super) fn gather_and_pickup(p: &mut Player) {
    let tree = p.spawn(PINE, Vec3::new(1.0, 0.0, 0.0));
    let out = p.swing(tree, rsf_physics::v3(-0.3, 2.5, 0.0));
    let seen = hooks(p, "");
    let names = super::super::harness::names(&packets(&out, 1));
    assert_eq!((notes(&out), seen.as_str()), (vec![(WOOD, 15)], "gather Tree wood 5;gathered 15;"), "{names:?}");

    let hemp = p.spawn(HEMP, Vec3::new(1.0, 0.0, 1.0));
    let pick = RpcMessage { entity: hemp, name_id: PICKUP, args: Vec::new() }.encode().unwrap();
    hooks(p, "block");
    assert!(notes(&p.h.send(1, pick.clone())).is_empty(), "OnCollectiblePickup cancelled it");
    assert_eq!(hooks(p, "open"), "pickup False;");
    assert_eq!(notes(&p.h.send(1, pick))[0], (CLOTH, 11), "OnCollectiblePickedup added one");
    assert_eq!(hooks(p, ""), "pickup False;pickedup cloth 10;pickedup seed.hemp 1;");
}

/// CanBuild's arguments and its cancel, OnEntityBuilt's GameObject, CanPickupEntity's bool (the
/// hook functions, called as their sites call them).
pub(super) fn build(p: &mut Player) {
    let (planner, target) = (p.spawn(BARREL, Vec3::new(3.0, 0.0, 0.0)), p.spawn(BARREL, Vec3::new(4.0, 0.0, 0.0)));
    let w = p.h.sim.world_mut();
    let e = |w: &bevy_ecs::world::World, id| w.resource::<NetIndex>().0[&crate::entity::NetId(id)];
    let (pe, te) = (e(w, planner), e(w, target));
    let player = super::super::damage_fixture::player(&p.h, 1);
    let w = p.h.sim.world_mut();
    assert!(!crate::plugins::hooks::can_build(w, pe, player, 1234, Some(te), [1.5, 0.0, 0.0]));
    crate::plugins::hooks::entity_built(w, pe, player, te);
    assert_eq!(hooks(p, "block"), format!("canbuild 1234 7 {target} 1.5;built {target};"));
    let w = p.h.sim.world_mut();
    assert!(crate::plugins::hooks::can_build(w, pe, player, 1234, None, [0.0; 3]), "CanBuild cancelled");
    hooks(p, "open");
    let w = p.h.sim.world_mut();
    assert_eq!(crate::plugins::action_hooks::can_pickup_entity(w, player, te), None, "CanPickupEntity: no answer");
    hooks(p, "block");
    let w = p.h.sim.world_mut();
    assert_eq!(crate::plugins::action_hooks::can_pickup_entity(w, player, te), Some(false));
    assert_eq!(hooks(p, "open"), format!("canpickup 7 {target};"));
    // Here, not with the first swing: its waits would run past the timer test's tick.
    super::harmony::dispenser_gates(p);
    hooks(p, "");
}
