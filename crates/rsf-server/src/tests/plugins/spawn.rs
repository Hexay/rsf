//! Plugin calls BasePlayer.Die, BaseOven.StartCooking/StopCooking and Component.SendMessage, and
//! OnPlayerRespawn's returned SpawnPoint (docs/server/PLUGINS-HARMONY.md § Plugin calls).

use std::time::Duration;

use super::super::damage_fixture::player;
use super::super::harness::Harness;
use super::{entity, run};
use crate::entity::player::{Player, life};
use crate::math::Vec3;

pub(super) const SPAWN: &str = r#"
using UnityEngine;

namespace Oxide.Plugins
{
    [Info("RsfSpawn", "rsf", "1.0.0")]
    class RsfSpawn : RustPlugin
    {
        class Ping : MonoBehaviour
        {
            public static int got;
            void Hello(int n) => got += n;
        }

        string seen = "";

        object OnPlayerRespawn(BasePlayer player, BasePlayer.SpawnPoint sp)
        {
            seen += "respawn;";
            return new BasePlayer.SpawnPoint { pos = new Vector3(5f, sp.pos.y, 7f), rot = sp.rot };
        }

        static BaseEntity Find(string id) =>
            BaseNetworkable.serverEntities.Find(new NetworkableId(ulong.Parse(id))) as BaseEntity;

        [ConsoleCommand("rsf.die")]
        void Die(ConsoleSystem.Arg arg) { BasePlayer.FindByID(ulong.Parse(arg.GetString(0))).Die(); arg.ReplyWith("ok"); }

        [ConsoleCommand("rsf.cook")]
        void Cook(ConsoleSystem.Arg arg)
        {
            var oven = (BaseOven)Find(arg.GetString(0));
            if (arg.GetString(1) == "1") oven.StartCooking(); else oven.StopCooking();
            arg.ReplyWith("ok");
        }

        [ConsoleCommand("rsf.ping")]
        void PingAll(ConsoleSystem.Arg arg)
        {
            var e = Find(arg.GetString(0));
            e.gameObject.AddComponent<Ping>();
            e.SendMessage("Hello", 3);
            e.SendMessage("Missing", SendMessageOptions.DontRequireReceiver);
            arg.ReplyWith(Ping.got.ToString());
        }

        [ConsoleCommand("rsf.seen")]
        void Seen(ConsoleSystem.Arg arg) { arg.ReplyWith(seen); seen = ""; }
    }
}
"#;

pub(super) fn calls(h: &mut Harness) {
    let barrel = super::barrel(h, 50.0);
    assert_eq!(run(h, &format!("rsf.ping {barrel}")).as_deref(), Some("3"), "SendMessage reached the component");

    // TODO: the harness's prefabs lack the campfire; StartCooking/StopCooking untested here.
    let w = h.sim.world_mut();
    let one = Vec3::new(1.0, 1.0, 1.0);
    let Some(fire) = crate::entity::spawn::spawn_prefab(w, super::super::base_fixture::CAMPFIRE, Vec3::new(52.0, 10.0, 0.0), Vec3::ZERO, one) else {
        return;
    };
    crate::lifecycle::server_init(w, fire);
    let id = w.get::<crate::entity::Networkable>(fire).unwrap().id.0;
    let on = |h: &Harness| crate::base::flags::has(h.sim.world(), entity(h, id).unwrap(), crate::base::flags::ON);
    assert_eq!(run(h, &format!("rsf.cook {id} 1")).as_deref(), Some("ok"));
    h.advance(Duration::from_millis(50));
    assert!(on(h), "StartCooking lit it on its startup wood");
    assert_eq!(run(h, &format!("rsf.cook {id} 0")).as_deref(), Some("ok"));
    h.advance(Duration::from_millis(50));
    assert!(!on(h), "StopCooking");
}

/// Last: the player dies and respawns where OnPlayerRespawn put it.
pub(super) fn die_and_respawn(h: &mut Harness) {
    let p = player(h, 1);
    let user = h.sim.world().get::<Player>(p).unwrap().userid;
    assert_eq!(run(h, &format!("rsf.die {user}")).as_deref(), Some("ok"));
    h.advance(Duration::from_millis(50));
    assert_eq!(h.sim.world().get::<Player>(p).unwrap().lifestate, life::DEAD, "Die reached the server");
    run(h, "rsf.seen");
    crate::entity::respawn::respawn(h.sim.world_mut(), p);
    assert_eq!(run(h, "rsf.seen").as_deref(), Some("respawn;"));
    let at = h.sim.world().get::<crate::entity::Transform>(p).unwrap().position;
    assert_eq!((at.x, at.z), (5.0, 7.0), "the plugin's SpawnPoint");
}
