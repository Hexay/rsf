//! Plugin calls BasePlayer.Die, BaseOven.StartCooking/StopCooking and Component.SendMessage, and
//! OnPlayerRespawn's returned SpawnPoint (docs/server/PLUGINS-HARMONY.md § Plugin calls).

use std::time::Duration;

use bevy_ecs::prelude::Entity;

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

        ulong bag;

        object OnPlayerRespawn(BasePlayer player, SleepingBag found)
        {
            seen += "bag " + found.net.ID.Value + ";";
            return bag == 0 ? null : Find(bag.ToString());
        }

        void OnItemDeployed(Deployer deployer, BaseEntity parent, BaseEntity child) =>
            seen += "deployed " + parent.net.ID.Value + " " + child.net.ID.Value + ";";

        object OnGrowableGather(GrowableEntity plant, BasePlayer player, bool eat)
        {
            seen += "growable " + eat + ";";
            return false;
        }

        object OnStructureRepair(BaseCombatEntity entity, BasePlayer player)
        {
            seen += "repair " + entity.net.ID.Value + ";";
            return null;
        }

        void OnEntityDismounted(BaseMountable seat, BasePlayer player) => seen += "dismounted;";

        [ConsoleCommand("rsf.bag")]
        void Bag(ConsoleSystem.Arg arg) { bag = ulong.Parse(arg.GetString(0)); arg.ReplyWith("ok"); }

        [ConsoleCommand("rsf.dismount")]
        void Dismount(ConsoleSystem.Arg arg)
        {
            ((BaseMountable)Find(arg.GetString(0))).DismountPlayer(BasePlayer.FindByID(ulong.Parse(arg.GetString(1))), arg.GetString(2) == "1");
            arg.ReplyWith("ok");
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

    let (_, id) = spawn(h, super::super::base_fixture::CAMPFIRE, 52.0);
    let on = |h: &Harness| crate::base::flags::has(h.sim.world(), entity(h, id).unwrap(), crate::base::flags::ON);
    assert_eq!(run(h, &format!("rsf.cook {id} 1")).as_deref(), Some("ok"));
    h.advance(Duration::from_millis(50));
    assert!(on(h), "StartCooking lit it on its startup wood");
    assert_eq!(run(h, &format!("rsf.cook {id} 0")).as_deref(), Some("ok"));
    h.advance(Duration::from_millis(50));
    assert!(!on(h), "StopCooking");
}

/// `prefab` spawned and initialised at x: its entity and net id.
pub(super) fn spawn(h: &mut Harness, prefab: u32, x: f32) -> (Entity, u64) {
    let w = h.sim.world_mut();
    let e = crate::entity::spawn::spawn_prefab(w, prefab, Vec3::new(x, 10.0, 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    (e, w.get::<crate::entity::Networkable>(e).unwrap().id.0)
}

/// OnItemDeployed, OnGrowableGather, OnPlayerRespawn's bag form and OnStructureRepair on their
/// real types, and DismountPlayer's `lite` from a plugin.
pub(super) fn hooks(h: &mut Harness) {
    use super::super::base_fixture::{BAG, CODE_LOCK, WOODBOX};
    use super::super::building_fixture::{CHAIR, DOOR, HEMP};
    let p = player(h, 1);
    let user = h.sim.world().get::<Player>(p).unwrap().userid;
    run(h, "rsf.seen");
    let ((deployer, _), (door, door_id), (lock, lock_id)) = (spawn(h, DEPLOYER, 60.0), spawn(h, DOOR, 61.0), spawn(h, CODE_LOCK, 62.0));
    crate::plugins::spawn_hooks::item_deployed(h.sim.world_mut(), deployer, door, lock);
    assert_eq!(run(h, "rsf.seen"), Some(format!("deployed {door_id} {lock_id};")));

    let (plant, _) = spawn(h, HEMP, 63.0);
    assert!(crate::plugins::spawn_hooks::growable_gather(h.sim.world_mut(), plant, p, true), "a non-null answer skips PickFruit");
    assert_eq!(run(h, "rsf.seen").as_deref(), Some("growable True;"));

    let ((bag, bag_id), (_, other)) = (spawn(h, BAG, 64.0), spawn(h, BAG, 65.0));
    assert_eq!(crate::plugins::spawn_hooks::bag_respawn(h.sim.world_mut(), p, bag), None, "null: the bag stays");
    run(h, &format!("rsf.bag {other}"));
    assert_eq!(crate::plugins::spawn_hooks::bag_respawn(h.sim.world_mut(), p, bag), Some(other));
    assert_eq!(run(h, "rsf.seen"), Some(format!("bag {bag_id};bag {bag_id};")));

    let (bx, bx_id) = spawn(h, WOODBOX, 66.0);
    crate::combat::hurt::set_health(h.sim.world_mut(), bx, 10.0);
    crate::combat::repair::do_repair(h.sim.world_mut(), p, bx);
    assert_eq!(run(h, "rsf.seen"), Some(format!("repair {bx_id};")));

    let (chair, chair_id) = spawn(h, CHAIR, 67.0);
    let w = h.sim.world_mut();
    let at = w.get::<crate::entity::Transform>(p).unwrap().position;
    w.entity_mut(p).insert(crate::vehicle::mount::Mounted { seat: chair, root: chair, local: rsf_physics::Vec3::ZERO });
    w.entity_mut(chair).insert(crate::vehicle::mount::Rider(p));
    assert_eq!(run(h, &format!("rsf.dismount {chair_id} {user} 1")).as_deref(), Some("ok"));
    let w = h.sim.world();
    assert!(w.get::<crate::vehicle::mount::Mounted>(p).is_none(), "off the seat");
    assert_eq!(w.get::<crate::entity::Transform>(p).unwrap().position, at, "lite: not moved");
    assert_eq!(run(h, "rsf.seen").as_deref(), Some("dismounted;"));
}

/// `generic_deploy.prefab` (Deployer).
const DEPLOYER: u32 = 2_686_008_770;

/// Last: the player dies and respawns where OnPlayerRespawn put it.
pub(super) fn die_and_respawn(h: &mut Harness) {
    let p = player(h, 1);
    let user = h.sim.world().get::<Player>(p).unwrap().userid;
    assert_eq!(run(h, &format!("rsf.die {user}")).as_deref(), Some("ok"));
    h.advance(Duration::from_millis(50));
    assert_eq!(h.sim.world().get::<Player>(p).unwrap().lifestate, life::DEAD, "Die reached the server");
    super::items::corpse_moves(h);
    run(h, "rsf.seen");
    crate::entity::respawn::respawn(h.sim.world_mut(), p);
    assert_eq!(run(h, "rsf.seen").as_deref(), Some("respawn;"));
    let at = h.sim.world().get::<crate::entity::Transform>(p).unwrap().position;
    assert_eq!((at.x, at.z), (5.0, 7.0), "the plugin's SpawnPoint");
}
