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
}
