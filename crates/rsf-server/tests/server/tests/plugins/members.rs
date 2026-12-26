//! Stand-in members plugins call on the server's entities: a plugin class overriding `Spawn`, and
//! the queued plugin calls (SetParent, Hurt, EndLooting, GetItem) and player hooks of
//! docs/server/PLUGINS-HARMONY.md § Plugin calls.

use super::super::harness::Harness;
use super::{entity, run};
use crate::children::SpawnedBy;
use crate::weapons::world_object::Parented;

pub(super) const MEMBERS: &str = r#"
using System.Linq;
using UnityEngine;

namespace Oxide.Plugins
{
    [Info("RsfMembers", "rsf", "1.0.0")]
    class RsfMembers : RustPlugin
    {
        class Marker : BaseEntity
        {
            public bool spawned;
            public override void Spawn() { spawned = true; base.Spawn(); }
        }

        int inputs, buttons;

        void OnPlayerInput(BasePlayer player, InputState input) { inputs++; buttons |= input.current.buttons; }

        BaseEntity Find(ConsoleSystem.Arg arg, int i) =>
            BaseNetworkable.serverEntities.Find(new NetworkableId(ulong.Parse(arg.GetString(i)))) as BaseEntity;

        [ConsoleCommand("rsf.override")]
        void Override(ConsoleSystem.Arg arg)
        {
            var m = new GameObject().AddComponent<Marker>();
            BaseNetworkable n = m;
            n.Spawn();
            arg.ReplyWith(m.spawned.ToString());
        }

        [ConsoleCommand("rsf.parent")]
        void Parent(ConsoleSystem.Arg arg)
        {
            var child = Find(arg, 0);
            child.SetParent(arg.GetString(1) == "0" ? null : Find(arg, 1), true);
            arg.ReplyWith($"{child.transform.localPosition.x} {child.transform.position.x}");
        }

        [ConsoleCommand("rsf.parentbone")]
        void ParentBone(ConsoleSystem.Arg arg)
        {
            Find(arg, 0).SetParent(Find(arg, 1), arg.GetString(2), true);
            arg.ReplyWith("ok");
        }

        [ConsoleCommand("rsf.parentnew")]
        void ParentNew(ConsoleSystem.Arg arg)
        {
            var e = GameManager.server.CreateEntity("assets/bundled/prefabs/autospawn/resource/loot/loot-barrel-1.prefab", new Vector3(arg.GetFloat(1), 10f, 0f));
            e.SetParent(Find(arg, 0), true);
            e.Spawn();
            arg.ReplyWith(e.net.ID.Value.ToString());
        }

        [ConsoleCommand("rsf.hurt")]
        void HurtOne(ConsoleSystem.Arg arg)
        {
            (Find(arg, 0) as BaseCombatEntity).Hurt(arg.GetFloat(1));
            arg.ReplyWith("ok");
        }

        [ConsoleCommand("rsf.helditem")]
        void HeldItem(ConsoleSystem.Arg arg)
        {
            var p = BasePlayer.FindByID(ulong.Parse(arg.GetString(0)));
            var item = p.inventory.containerBelt.itemList.FirstOrDefault(i => i.heldEntity.uid.Value != 0);
            var held = item == null ? null : BaseNetworkable.serverEntities.Find(item.heldEntity.uid) as HeldEntity;
            p.EndLooting();
            p.EnsureDismounted();
            arg.ReplyWith($"{held != null && held.GetItem() == item} {inputs > 0} {buttons != 0}");
        }
    }
}
"#;

/// Vanilla's `Spawn` is virtual: a plugin's override compiles and is what a base call reaches.
pub(super) fn spawn_override(h: &mut Harness) {
    assert_eq!(run(h, "rsf.override").as_deref(), Some("True"));
}

/// SetParent (spawned and before Spawn) parents on the server, keeping the world pose; null
/// unparents. Hurt reaches the server's damage.
pub(super) fn calls(h: &mut Harness, player: bevy_ecs::entity::Entity) {
    let parent = super::barrel(h, 40.0);
    let child = super::barrel(h, 43.0);
    let (pe, ce) = (entity(h, parent).unwrap(), entity(h, child).unwrap());
    assert_eq!(run(h, &format!("rsf.parent {child} {parent}")).as_deref(), Some("3 43"), "local and world x");
    let w = h.sim.world();
    assert_eq!(w.get::<Parented>(ce).map(|p| p.parent), Some(pe));
    assert_eq!(w.get::<SpawnedBy>(ce), Some(&SpawnedBy(pe)), "dies with the parent");
    assert_eq!(w.get::<crate::entity::Transform>(ce).unwrap().position.x, 43.0);

    assert_eq!(run(h, &format!("rsf.parent {child} 0")).as_deref(), Some("43 43"));
    assert!(h.sim.world().get::<Parented>(ce).is_none());

    bone(h, parent, child);

    let made: u64 = run(h, &format!("rsf.parentnew {parent} 45")).unwrap().parse().unwrap();
    let me = entity(h, made).expect("spawned");
    assert_eq!(h.sim.world().get::<Parented>(me).map(|p| p.parent), Some(pe), "parented before Spawn");

    // The test's OnEntityTakeDamage cancels a barrel's damage and halves a player's.
    let hp = |h: &Harness| h.sim.world().get::<crate::entity::player::Player>(player).unwrap().health;
    let before = hp(h);
    let id = h.sim.world().get::<crate::entity::Networkable>(player).unwrap().id.0;
    assert_eq!(run(h, &format!("rsf.hurt {id} 6")).as_deref(), Some("ok"));
    assert!(hp(h) < before, "Hurt(6) reached the server: {before} → {}", hp(h));
}

/// SetParent onto a bone: the local pose is the bone's, the bone id the ReparentToTargetBone
/// target's; an unknown bone is the model's transform. Bones are the test's own (truth bones.json
/// is read only when absent).
fn bone(h: &mut Harness, parent: u64, child: u64) {
    use crate::truth::bones::{Bones, ModelBones, Pose};
    let (pe, ce) = (entity(h, parent).unwrap(), entity(h, child).unwrap());
    let w = h.sim.world_mut();
    // StringPool.Get of "head", "eyes", "spine1" (truth stringpool.json; the harness's pool lacks them).
    let (head, eyes, spine) = (698_017_942, 1_709_641_891, 3_771_021_956);
    let at = |y: f32| Pose { pos: rsf_physics::v3(0.0, y, 0.0), rot: rsf_physics::Quat::IDENTITY };
    let prefab = w.get::<crate::entity::Networkable>(pe).unwrap().prefab_id;
    let by_id = [(head, (eyes, at(2.0)))].into_iter().collect();
    w.insert_resource(Bones([(prefab, ModelBones { model: at(0.5), by_id, prevent_boxes: Default::default() })].into_iter().collect()));

    assert_eq!(run(h, &format!("rsf.parentbone {child} {parent} head")).as_deref(), Some("ok"));
    let p = *h.sim.world().get::<Parented>(ce).unwrap();
    assert_eq!((p.bone, p.local_pos.x, p.local_pos.y), (eyes, 3.0, -2.0), "head → its target bone, 2 m up");
    assert_eq!(run(h, &format!("rsf.parentbone {child} {parent} spine1")).as_deref(), Some("ok"));
    let p = *h.sim.world().get::<Parented>(ce).unwrap();
    assert_eq!((p.bone, p.local_pos.y), (spine, -0.5), "an unknown bone: the model transform");
    assert_eq!(h.sim.world().get::<crate::entity::Transform>(ce).unwrap().position.x, 43.0, "world pose kept");
    let frame = |h: &Harness| crate::entity::bounds::world_frame(h.sim.world(), ce).0;
    let before = frame(h);
    let shift = |h: &mut Harness, dx: f32| h.sim.world_mut().get_mut::<crate::entity::Transform>(pe).unwrap().position.x += dx;
    shift(h, 5.0);
    assert_eq!((before.x, frame(h).x, frame(h).y), (43.0, 48.0, before.y), "the bone child follows its parent");
    shift(h, -5.0);
    assert_eq!(run(h, &format!("rsf.parent {child} 0")).as_deref(), Some("43 43"));
    h.sim.world_mut().remove_resource::<Bones>();
}

/// HeldEntity.GetItem finds a belt item's own entry; EndLooting/EnsureDismounted with nothing open
/// are no-ops; OnPlayerInput fired for the gather swings' ticks with their buttons.
pub(super) fn held_and_input(h: &mut Harness, user: u64) {
    assert_eq!(run(h, &format!("rsf.helditem {user}")).as_deref(), Some("True True True"));
}
