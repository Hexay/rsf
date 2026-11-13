//! A player proxy's metabolism and inventory come from the server; a plugin's metabolism write goes
//! back; OnPlayerHealthChange fires from the health setter outside Hurt.

use std::time::Duration;

use super::super::damage_fixture::player;
use super::super::harness::Harness;
use crate::entity::player::Player;
use crate::metabolism::Metabolism;

pub(super) const PLAYER: &str = r#"
using System.Linq;

namespace Oxide.Plugins
{
    [Info("RsfPlayer", "rsf", "1.0.0")]
    class RsfPlayer : RustPlugin
    {
        string seen = "";

        void OnPlayerHealthChange(BasePlayer player, float oldValue, float newValue) => seen += $"health {oldValue} {newValue};";

        bool lootAll, keepAlive;

        object CanLootPlayer(BasePlayer target, BasePlayer looter) => lootAll ? (object)true : null;

        object OnPlayerDeath(BasePlayer player, HitInfo info) => keepAlive ? (object)false : null;

        [ConsoleCommand("rsf.playerhooks")]
        void Hooks(ConsoleSystem.Arg arg)
        {
            lootAll = arg.GetString(0) == "1";
            keepAlive = arg.GetString(1) == "1";
            arg.ReplyWith("ok");
        }

        [ConsoleCommand("rsf.player")]
        void State(ConsoleSystem.Arg arg)
        {
            var p = BasePlayer.FindByID(ulong.Parse(arg.GetString(0)));
            if (arg.Args.Length > 1) p.metabolism.calories.value = float.Parse(arg.GetString(1));
            var belt = string.Join(",", p.inventory.containerBelt.itemList.Select(i => $"{i.info.shortname}x{i.amount}@{i.position}"));
            arg.ReplyWith($"{p.metabolism.calories.value} {p.metabolism.hydration.max} {belt};{seen}");
            seen = "";
        }
    }
}
"#;

fn state(h: &mut Harness, args: &str) -> String {
    crate::console::run_server(h.sim.world_mut(), &format!("rsf.player {args}")).unwrap_or_default()
}

pub(super) fn sync(h: &mut Harness) {
    let p = player(h, 1);
    h.advance(Duration::from_millis(50));
    let w = h.sim.world();
    let user = w.get::<Player>(p).unwrap().userid;
    let m = w.get::<Metabolism>(p).unwrap();
    let (calories, hydration_max) = (m.calories.value, m.hydration.max);
    let reply = state(h, &user.to_string());
    let meta = reply.split(';').next().unwrap();
    assert!(meta.starts_with(&format!("{calories} {hydration_max} ")), "{reply}");
    assert!(meta.contains("rockx1@"), "the belt's rock: {reply}");

    assert!(state(h, &format!("{user} 42.5")).starts_with("42.5 "));
    assert_eq!(h.sim.world().get::<Metabolism>(p).unwrap().calories.value, 42.5, "the plugin's write");

    let w = h.sim.world_mut();
    let hp = w.get::<Player>(p).unwrap().health;
    crate::combat::state::set_any_health(w, p, hp - 1.0);
    let reply = state(h, &user.to_string());
    assert!(reply.contains(&format!(";health {hp} {};", hp - 1.0)), "{reply}");
    action_hooks(h, p);
}

/// CanLootPlayer's `bool` is the answer; OnPlayerDeath's non-null keeps the player alive.
fn action_hooks(h: &mut Harness, p: bevy_ecs::entity::Entity) {
    use crate::persist::sleeper_loot::can_be_looted_unrouted;
    let hooks = |h: &mut Harness, args: &str| crate::console::run_server(h.sim.world_mut(), &format!("rsf.playerhooks {args}"));
    assert!(!can_be_looted_unrouted(h.sim.world_mut(), p, p));
    assert_eq!(hooks(h, "1 1").as_deref(), Some("ok"));
    assert!(can_be_looted_unrouted(h.sim.world_mut(), p, p), "CanLootPlayer's true");
    crate::combat::wounded::die(h.sim.world_mut(), p, None);
    assert_ne!(h.sim.world().get::<Player>(p).unwrap().lifestate, crate::entity::player::life::DEAD, "OnPlayerDeath cancelled it");
    assert_eq!(hooks(h, "0 0").as_deref(), Some("ok"));
}
