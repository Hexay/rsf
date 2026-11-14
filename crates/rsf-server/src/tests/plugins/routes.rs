//! Harmony routes of Chat.sayImpl / Broadcast, BasePlayer.PlayerInit and SaveRestore.Load /
//! DoAutomatedSave (`plugins::route_server`), patched by `ROUTES` from boot on: player 1's join
//! already went through the routed PlayerInit, and the boot replayed Load.

use std::time::Duration;

use rsf_plugins::{Site, patched};

use super::super::craft_fixture::lines;
use super::super::harness::Harness;
use super::{chat, run};

pub(super) const ROUTES: &str = r##"
using HarmonyLib;
using Oxide.Core.Plugins;

namespace Oxide.Plugins
{
    [Info("RsfRoutes", "rsf", "1.0.0")]
    class RsfRoutes : RustPlugin
    {
        static int inits, saves, loads, hooked;
        static bool loaded, skipSave;

        [HarmonyPatch(typeof(ConVar.Chat), "sayImpl"), AutoPatch]
        static class Say_Patch
        {
            static bool Prefix(ConsoleSystem.Arg arg) => !arg.FullString.ToString().Contains("hushed");
        }

        [HarmonyPatch(typeof(ConVar.Chat), "Broadcast"), AutoPatch]
        static class Broadcast_Patch
        {
            static bool Prefix(ref string message)
            {
                if (!message.StartsWith("rsf:")) return true;
                message += "!";
                return message != "rsf:drop!";
            }
        }

        [HarmonyPatch(typeof(BasePlayer), "PlayerInit"), AutoPatch]
        static class Init_Patch
        {
            static void Prefix(BasePlayer __instance, Network.Connection c) { if (c != null && c.userid == __instance.userID) inits++; }
        }

        [HarmonyPatch(typeof(SaveRestore), "DoAutomatedSave"), AutoPatch]
        static class Save_Patch
        {
            static bool Prefix() { saves++; return !skipSave; }
        }

        [HarmonyPatch(typeof(SaveRestore), "Load"), AutoPatch]
        static class Load_Patch
        {
            static void Postfix(bool __result) { loads++; loaded = __result; }
        }

        void OnServerSave() => hooked++;

        [ConsoleCommand("rsf.routes")]
        void Routes(ConsoleSystem.Arg arg)
        {
            if (arg.HasArgs()) skipSave = arg.GetString(0) == "1";
            arg.ReplyWith($"{inits} {saves} {hooked} {loads} {loaded}");
        }

        [ConsoleCommand("rsf.bcast")]
        void Bcast(ConsoleSystem.Arg arg) { ConVar.Chat.Broadcast(arg.GetString(0), "rsf", "#f00"); arg.ReplyWith("ok"); }
    }
}
"##;

fn counts(h: &mut Harness, line: &str) -> String {
    run(h, line).unwrap_or_default()
}

fn broadcasts(h: &mut Harness) -> Vec<String> {
    lines(&h.advance(Duration::from_millis(50))).into_iter().filter(|l| l.contains("rsf:")).collect()
}

pub(super) fn chat_init_and_save(h: &mut Harness) {
    for site in [Site::ChatSayImpl, Site::ChatBroadcast, Site::BasePlayerPlayerInit, Site::SaveRestoreDoAutomatedSave, Site::SaveRestoreLoad] {
        assert!(patched(site), "{site:?} patched");
    }
    // Player 1's PlayerInit ran through the patch (the proxy has its user id); no save to load.
    assert_eq!(counts(h, "rsf.routes"), "1 0 0 1 False");

    // Past the chat rate limit. The prefix skips "hushed"; Oxide's chat hook still answers /echo.
    h.advance(Duration::from_secs(2));
    assert_eq!(chat(h, "hushed words"), Vec::<String>::new(), "the prefix skipped sayImpl");
    assert_eq!(chat(h, "/echo routed"), [r#"chat.add "2" "0" "routed""#]);

    // Ours and a plugin's own Broadcast run the prefix: the message it left, or none.
    crate::conn::chat::broadcast(h.sim.world_mut(), "rsf:a", "SERVER", "#eee");
    assert_eq!(broadcasts(h), [r##"chat.add "2" "0" "<color=#eee>SERVER</color> rsf:a!""##]);
    assert_eq!(counts(h, "rsf.bcast rsf:b"), "ok");
    assert_eq!(broadcasts(h), [r##"chat.add "2" "0" "<color=#f00>rsf</color> rsf:b!""##]);
    crate::conn::chat::broadcast(h.sim.world_mut(), "rsf:drop", "SERVER", "#eee");
    assert_eq!(broadcasts(h), Vec::<String>::new(), "the prefix skipped Broadcast");

    // server.save's DoAutomatedSave: the prefix, then OnServerSave (no save path here); skipped: neither.
    crate::persist::do_automated_save(h.sim.world_mut(), true);
    assert_eq!(counts(h, "rsf.routes 1"), "1 1 1 1 False");
    crate::persist::do_automated_save(h.sim.world_mut(), true);
    assert_eq!(counts(h, "rsf.routes 0"), "1 2 1 1 False");
}
