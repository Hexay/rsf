//! plugins/world_hooks.rs: arguments and cancels of the world-action hooks, RustCore's ban pair
//! through `banid`/`unban`, OnTick (docs/server/PLUGINS-HOOKS.md).

use std::time::Duration;

use rsf_plugins::Hook;

use super::super::damage_fixture::player;
use super::super::harness::Harness;
use super::{generic, run};
use crate::plugins::world_hooks as wh;

pub(super) const ACTIONS: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfActions", "rsf", "1.0.0")]
    class RsfActions : RustPlugin
    {
        string seen = "";
        int ticks;

        object OnStructureDemolish(BaseCombatEntity e, BasePlayer player, bool immediate) { seen += "demolish " + immediate + ";"; return false; }
        object OnCodeEntered(BaseEntity l, BasePlayer player, string code) { seen += "code " + code + ";"; return code == "1234" ? false : (object)null; }
        object CanBeWounded(BasePlayer player, HitInfo info) { seen += "wounded? " + info.damageTypes.Total() + ";"; return false; }
        object OnPlayerRecover(BasePlayer player) { seen += "recover;"; return null; }
        object OnSwitchToggle(BaseEntity e, BasePlayer player) { seen += "switch " + (player != null) + ";"; return true; }
        void OnUserBanned(string name, string id, string ip, string reason, long expiry) { seen += "banned " + name + " " + id + " " + reason + ";"; }
        void OnUserUnbanned(string name, string id, string ip) { seen += "unbanned " + id + ";"; }
        void OnTick() => ticks++;

        [ConsoleCommand("rsf.actions")]
        void Seen(ConsoleSystem.Arg arg) { arg.ReplyWith(seen + (ticks > 0 ? "ticked" : "")); seen = ""; ticks = 0; }
    }
}
"#;

pub(super) fn hooks(h: &mut Harness) {
    let p = player(h, 1);
    run(h, "rsf.actions");
    let w = h.sim.world_mut();
    assert!(wh::structure_demolish(w, p, p, true), "non-null cancels");
    assert!(wh::code_entered(w, p, p, "1234"));
    assert!(!wh::code_entered(w, p, p, "0000"), "null goes on");
    assert_eq!(wh::can_be_wounded(w, p, &generic(30.0)), Some(false), "the bool is the answer");
    assert!(!wh::single(w, Hook::OnPlayerRecover, p));
    assert!(wh::switch_toggle(w, p, p, false));
    // OnTick's first DoTick is 1 s after the start.
    h.advance(Duration::from_millis(1100));
    assert_eq!(
        run(h, "rsf.actions").as_deref(),
        Some("demolish True;code 1234;code 0000;wounded? 30;recover;switch True;ticked")
    );

    run(h, "banid 76561198000000042 \"Someone\" \"cheating\"");
    run(h, "unban 76561198000000042");
    h.advance(Duration::from_millis(50));
    let seen = run(h, "rsf.actions").unwrap_or_default();
    assert!(seen.starts_with("banned Someone 76561198000000042 cheating;unbanned 76561198000000042;"), "{seen}");
}
