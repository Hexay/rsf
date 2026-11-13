//! Harmony routing with Vanish's real `BasePlayer.Teleport` prefix (a vanished player is moved
//! without the original: `MovePosition` plus its own ForcePositionTo). `HARMONY` (ours) toggles
//! `_limitedNetworking`, which Vanish's /vanish sets, and calls Teleport as a plugin would.

use std::time::Duration;

use rsf_net::Packet;
use rsf_physics::Vec3 as PVec3;
use rsf_plugins::{Site, patched};

use super::super::damage_fixture::player;
use super::super::harness::{Harness, packets};
use crate::entity::Transform;
use crate::entity::antihack::{FORCE_POSITION_TO, teleport};
use crate::entity::player::Player;
use crate::math::Vec3;

pub(super) const HARMONY: &str = r#"
using HarmonyLib;
using Oxide.Core.Plugins;

namespace Oxide.Plugins
{
    [Info("RsfHarmony", "rsf", "1.0.0")]
    class RsfHarmony : RustPlugin
    {
        static bool lootable;

        [HarmonyPatch(typeof(BasePlayer), "CanBeLooted", typeof(BasePlayer)), AutoPatch]
        static class CanBeLooted_Patch
        {
            static void Postfix(ref bool __result) { if (lootable) __result = true; }
        }

        [ConsoleCommand("rsf.lootable")]
        void Lootable(ConsoleSystem.Arg arg) { lootable = arg.GetString(0) == "1"; arg.ReplyWith("ok"); }

        [ConsoleCommand("rsf.hide")]
        void Hide(ConsoleSystem.Arg arg)
        {
            var p = BasePlayer.FindByID(ulong.Parse(arg.GetString(0)));
            var hide = arg.GetString(1) == "1";
            p._limitedNetworking = hide;
            // Vanish's own list (its Disappear needs more of the game than a test sets up).
            var list = plugins.Find("Vanish").GetType().GetField("_hiddenPlayers").GetValue(null);
            list.GetType().GetMethod(hide ? "Add" : "Remove").Invoke(list, new object[] { p });
            arg.ReplyWith("ok");
        }

        [ConsoleCommand("rsf.tp")]
        void Tp(ConsoleSystem.Arg arg)
        {
            BasePlayer.FindByID(ulong.Parse(arg.GetString(0))).Teleport(new UnityEngine.Vector3(arg.GetFloat(1), arg.GetFloat(2), arg.GetFloat(3)));
            arg.ReplyWith("ok");
        }
    }
}
"#;

fn at(h: &Harness) -> Vec3 {
    h.sim.world().get::<Transform>(player(h, 1)).unwrap().position
}

fn forced(h: &mut Harness) -> usize {
    let out = h.advance(Duration::from_millis(50));
    packets(&out, 1).iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == FORCE_POSITION_TO)).count()
}

fn run(h: &mut Harness, line: &str) {
    assert_eq!(crate::console::run_server(h.sim.world_mut(), line).as_deref(), Some("ok"), "{line}");
}

pub(super) fn vanish_teleport(h: &mut Harness) {
    assert!(patched(Site::BasePlayerTeleport), "Vanish patched BasePlayer.Teleport");
    let p = player(h, 1);
    let user = h.sim.world().get::<Player>(p).unwrap().userid;
    forced(h);

    // Visible: the prefix lets the original (our port) run, inside the call.
    let a = Vec3::new(5.0, 10.0, 5.0);
    teleport(h.sim.world_mut(), p, a);
    assert_eq!(at(h), a, "the original ran at once");
    assert_eq!(forced(h), 1);

    // Vanished: the original is skipped; the prefix's MovePosition lands with the next frame and its
    // ClientRPC goes out as vanilla's NetWrite built it.
    run(h, &format!("rsf.hide {user} 1"));
    let b = Vec3::new(8.0, 10.0, 5.0);
    teleport(h.sim.world_mut(), p, b);
    assert_eq!(at(h), a, "Vanish's prefix skipped the original");
    assert!(forced(h) >= 1, "the prefix's ForcePositionTo");
    assert_eq!(at(h), b, "the prefix's MovePosition");

    // A plugin's own Teleport call runs the patch, then our port once the call returned.
    run(h, &format!("rsf.hide {user} 0"));
    run(h, &format!("rsf.tp {user} 11 10 5"));
    assert_eq!(at(h), Vec3::new(11.0, 10.0, 5.0));
}

/// Gates (Vanish's prefixes skip a hidden player's ownership and effects) and a query (our postfix
/// overrides CanBeLooted's result).
pub(super) fn gates_and_query(h: &mut Harness) {
    for site in [Site::ItemSetItemOwnership, Site::EffectNetworkSend, Site::BasePlayerCanBeLooted] {
        assert!(patched(site), "{site:?} patched");
    }
    let p = player(h, 1);
    let user = h.sim.world().get::<Player>(p).unwrap().userid;
    for (hidden, owners, effects) in [(false, 1, 1), (true, 0, 0)] {
        run(h, &format!("rsf.hide {user} {}", u8::from(hidden)));
        let w = h.sim.world_mut();
        let mut item = crate::item_create::create(w, ROCK, 1).unwrap();
        crate::item_create::set_ownership_by(w, &mut item, p, crate::craft::update::OWNERSHIP_CRAFTED);
        assert_eq!(item.ownership.as_ref().map_or(0, Vec::len), owners, "hidden {hidden}: ownership");

        h.advance(Duration::from_millis(50));
        let w = h.sim.world_mut();
        let pool = w.resource::<crate::truth::StringPool>().get(HEADSHOT);
        let up = PVec3::from(Vec3::new(0.0, 1.0, 0.0));
        crate::combat::effects::run_on(w, HEADSHOT, p, 0, PVec3::from(Vec3::ZERO), up, user, 0);
        let out = h.advance(Duration::from_millis(50));
        let sent = packets(&out, 1).iter().filter(|k| matches!(k, Packet::Effect(e) if e.0.pooledstringid == pool)).count();
        let seen: Vec<_> = packets(&out, 1).iter().filter_map(|k| match k { Packet::Effect(e) => Some(e.0.pooledstringid), _ => None }).collect();
        assert_eq!(sent, effects, "hidden {hidden}: effect {pool}; seen {seen:?}");
    }
    run(h, &format!("rsf.hide {user} 0"));

    let w = h.sim.world_mut();
    assert!(!crate::persist::sleeper_loot::can_be_looted(w, p, p), "the original's answer");
    run(h, "rsf.lootable 1");
    assert!(crate::persist::sleeper_loot::can_be_looted(h.sim.world_mut(), p, p), "the postfix's __result");
    run(h, "rsf.lootable 0");
}

const ROCK: i32 = 963_906_841;
/// In the harness's StringPool (tests/item_actions.rs).
const HEADSHOT: &str = "assets/bundled/prefabs/fx/gestures/eat_generic.prefab";
