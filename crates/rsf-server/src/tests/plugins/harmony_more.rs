//! Harmony routes of Chat.say and BroadcastPlayerAction (grimm.Spawns/DiscordLinks and
//! HideAdminActions-style prefixes), BaseMountable.MountPlayer and BaseOven.SVSwitch (Auxide-style
//! prefix and postfix): `plugins::route_server`, `plugins::route_entity`.

use std::time::Duration;

use rsf_plugins::{Site, patched};

use super::super::craft_fixture::lines;
use super::super::damage_fixture::player;
use super::super::harness::Harness;
use super::spawn::spawn;
use super::{chat, run};
use crate::entity::player::Player;
use crate::vehicle::mount::Mounted;

pub(super) const MORE: &str = r#"
using HarmonyLib;
using Oxide.Core.Plugins;

namespace Oxide.Plugins
{
    [Info("RsfHarmonyMore", "rsf", "1.0.0")]
    class RsfHarmonyMore : RustPlugin
    {
        static string order = "";
        static bool skipMount, skipSwitch;

        [HarmonyPatch(typeof(ConVar.Chat), "say"), AutoPatch]
        static class Say_Patch
        {
            static bool Prefix(ConsoleSystem.Arg arg) { order += "say;"; return !arg.FullString.ToString().Contains("/hide"); }
        }

        [HarmonyPatch(typeof(ConVar.Chat), "BroadcastPlayerAction", typeof(BasePlayer), typeof(string)), AutoPatch]
        static class Action_Patch
        {
            static bool Prefix(BasePlayer subject, string action) { order += $"action {subject?.userID} {action};"; return !action.Contains("gave"); }
        }

        [HarmonyPatch(typeof(ConVar.Chat), "BroadcastPlayerAction", typeof(BasePlayer), typeof(string), typeof(BasePlayer), typeof(string)), AutoPatch]
        static class Action2_Patch
        {
            static bool Prefix(string middle, string suffix) => !middle.Contains("gave") && !suffix.Contains("gave");
        }

        [HarmonyPatch(typeof(BaseMountable), "MountPlayer"), AutoPatch]
        static class Mount_Patch
        {
            static bool Prefix(BasePlayer player) { order += $"mount {player.userID};"; return !skipMount; }
            static void Postfix(BaseMountable __instance) => order += $"mounted {__instance.net.ID.Value};";
        }

        object CanMountEntity(BasePlayer player, BaseMountable entity) { order += "can;"; return null; }

        [HarmonyPatch(typeof(BaseOven), "SVSwitch"), AutoPatch]
        static class Switch_Patch
        {
            static bool Prefix(BaseEntity.RPCMessage msg) { order += $"switch {msg.player.userID} {msg.read != null};"; return !skipSwitch; }
            static void Postfix(BaseOven __instance) => order += $"switched {__instance.IsOn()};";
        }

        object OnOvenToggle(BaseOven oven, BasePlayer player) { order += "toggle;"; return null; }

        [ConsoleCommand("rsf.more")]
        void More(ConsoleSystem.Arg arg)
        {
            if (arg.HasArgs()) (skipMount, skipSwitch) = (arg.GetString(0) == "1", arg.GetString(1) == "1");
            arg.ReplyWith(order);
            order = "";
        }

        [ConsoleCommand("rsf.mount")]
        void Mount(ConsoleSystem.Arg arg)
        {
            var seat = BaseNetworkable.serverEntities.Find(new NetworkableId(ulong.Parse(arg.GetString(0)))) as BaseMountable;
            seat.MountPlayer(BasePlayer.FindByID(ulong.Parse(arg.GetString(1))));
            arg.ReplyWith("ok");
        }

        [ConsoleCommand("rsf.act")]
        void Act(ConsoleSystem.Arg arg)
        {
            ConVar.Chat.BroadcastPlayerAction(BasePlayer.FindByID(ulong.Parse(arg.GetString(0))), arg.GetString(1));
            arg.ReplyWith("ok");
        }
    }
}
"#;

fn order(h: &mut Harness, line: &str) -> String {
    run(h, line).unwrap_or_default()
}

/// The `SERVER` action lines broadcast in the next frame.
fn actions(h: &mut Harness) -> Vec<String> {
    lines(&h.advance(Duration::from_millis(50))).into_iter().filter(|l| l.contains("SERVER</color>")).collect()
}

pub(super) fn chat_and_actions(h: &mut Harness) {
    for site in [Site::ChatSay, Site::ChatBroadcastPlayerAction, Site::ChatBroadcastPlayerAction2] {
        assert!(patched(site), "{site:?} patched");
    }
    let p = player(h, 1);
    let user = h.sim.world().get::<Player>(p).unwrap().userid;
    order(h, "rsf.more");
    // Past the chat rate limit. Skipped: no sayImpl, so no chat hook answers /echo.
    h.advance(Duration::from_secs(2));
    assert_eq!(chat(h, "/hide echo"), Vec::<String>::new(), "the prefix skipped say");
    h.advance(Duration::from_secs(2));
    assert_eq!(chat(h, "/echo said"), [r#"chat.add "2" "0" "said""#], "say's body reached sayImpl");
    assert_eq!(order(h, "rsf.more"), "say;say;");

    use crate::conn::chat::{broadcast_player_action, broadcast_player_action2};
    broadcast_player_action(h.sim.world_mut(), Some(p), "gave themselves 1 x Wood");
    assert_eq!(actions(h), Vec::<String>::new(), "HideAdminActions' prefix");
    broadcast_player_action(h.sim.world_mut(), Some(p), "waved");
    let shown = actions(h);
    assert!(shown.len() == 1 && shown[0].ends_with(r#" waved""#), "{shown:?}");
    assert_eq!(order(h, "rsf.more"), format!("action {user} gave themselves 1 x Wood;action {user} waved;"));
    broadcast_player_action2(h.sim.world_mut(), Some(p), " gave ", Some(p), " 3 x Wood");
    assert_eq!(actions(h), Vec::<String>::new());
    broadcast_player_action2(h.sim.world_mut(), Some(p), " hugged ", None, "");
    assert_eq!(actions(h).len(), 1);
    // A plugin's own call: the prefix, then our port after the managed call.
    assert_eq!(run(h, &format!("rsf.act {user} danced")).as_deref(), Some("ok"));
    assert!(actions(h).iter().any(|l| l.ends_with(r#" danced""#)));
    assert_eq!(order(h, "rsf.more"), format!("action {user} danced;"));
}

pub(super) fn mount_and_switch(h: &mut Harness) {
    use crate::vehicle::mount::{anchor_position, mount_player};
    for site in [Site::BaseMountableMountPlayer, Site::BaseOvenSVSwitch] {
        assert!(patched(site), "{site:?} patched");
    }
    let p = player(h, 1);
    let user = h.sim.world().get::<Player>(p).unwrap().userid;
    let (chair, chair_id) = spawn(h, super::super::building_fixture::CHAIR, 70.0);
    let mounted = |h: &Harness| h.sim.world().get::<Mounted>(p).is_some();
    order(h, "rsf.more 1 0");
    let anchor = anchor_position(h.sim.world(), chair).into();
    mount_player(h.sim.world_mut(), p, chair, anchor);
    assert!(!mounted(h), "the prefix skipped MountPlayer");
    assert_eq!(order(h, "rsf.more 0 0"), format!("mount {user};mounted {chair_id};"));
    mount_player(h.sim.world_mut(), p, chair, anchor);
    assert!(mounted(h));
    assert_eq!(order(h, "rsf.more"), format!("mount {user};can;mounted {chair_id};"), "CanMountEntity inside the original");
    crate::vehicle::dismount::dismount_player_lite(h.sim.world_mut(), p, chair);
    assert_eq!(run(h, &format!("rsf.mount {chair_id} {user}")).as_deref(), Some("ok"));
    assert!(mounted(h), "a plugin's own MountPlayer");
    assert_eq!(order(h, "rsf.more"), format!("mount {user};mounted {chair_id};can;"), "its port runs after the call");
    crate::vehicle::dismount::dismount_player_lite(h.sim.world_mut(), p, chair);

    let (oven, _) = spawn(h, super::super::base_fixture::CAMPFIRE, 72.0);
    let on = |h: &Harness| crate::base::oven::is_on(h.sim.world(), oven);
    order(h, "rsf.more 0 1");
    crate::base::oven::sv_switch(h.sim.world_mut(), p, oven, true);
    assert!(!on(h), "the prefix skipped SVSwitch");
    assert_eq!(order(h, "rsf.more 0 0"), format!("switch {user} True;switched False;"));
    crate::base::oven::sv_switch(h.sim.world_mut(), p, oven, true);
    assert!(on(h), "lit on its startup wood");
    assert_eq!(order(h, "rsf.more"), format!("switch {user} True;toggle;switched True;"));
}
