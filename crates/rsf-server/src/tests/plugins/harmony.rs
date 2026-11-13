//! Harmony routing with Vanish's real `BasePlayer.Teleport` prefix (a vanished player is moved
//! without the original: `MovePosition` plus its own ForcePositionTo). `HARMONY` (ours) toggles
//! `_limitedNetworking`, which Vanish's /vanish sets, and calls Teleport as a plugin would.

use std::time::Duration;

use rsf_net::Packet;
use rsf_plugins::{Site, patched};

use super::super::damage_fixture::player;
use super::super::harness::{Harness, packets};
use crate::entity::Transform;
use crate::entity::antihack::{FORCE_POSITION_TO, teleport};
use crate::entity::player::Player;
use crate::math::Vec3;

pub(super) const HARMONY: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfHarmony", "rsf", "1.0.0")]
    class RsfHarmony : RustPlugin
    {
        [ConsoleCommand("rsf.hide")]
        void Hide(ConsoleSystem.Arg arg)
        {
            BasePlayer.FindByID(ulong.Parse(arg.GetString(0)))._limitedNetworking = arg.GetString(1) == "1";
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
