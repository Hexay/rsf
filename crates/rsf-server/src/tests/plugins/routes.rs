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
        static int inits, saves, loads, hooked, opened;

        static string boot = "";

        [HarmonyPatch(typeof(ServerMgr), "OpenConnection"), AutoPatch]
        static class Open_Patch
        {
            static void Postfix() { opened++; boot += "open;"; }
        }

        [HarmonyPatch(typeof(Bootstrap), "StartupShared"), AutoPatch]
        static class Startup_Patch
        {
            static void Prefix() => boot += "startup;";
            static void Postfix() => boot += "started;";
        }

        [ConsoleCommand("rsf.boot")]
        void Boot(ConsoleSystem.Arg arg) => arg.ReplyWith(boot);
        static bool loaded, skipSave;
        static string order = "";

        [HarmonyPatch(typeof(ConVar.Chat), "sayImpl"), AutoPatch]
        static class Say_Patch
        {
            static bool Prefix(ConsoleSystem.Arg arg) { order += "say;"; return !arg.FullString.ToString().Contains("hushed"); }
            static void Postfix() => order += "said;";
        }

        object OnPlayerChat(BasePlayer player, string message, ConVar.Chat.ChatChannel channel) { order += "chat;"; return null; }
        void OnPlayerConnected(BasePlayer player) => order += "connected;";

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
            static void Prefix(BasePlayer __instance, Network.Connection c) { if (c != null && c.userid == __instance.userID) inits++; order += "init;"; }
            static void Postfix(BasePlayer __instance) => order += $"inited {__instance.IsConnected};";
        }

        [HarmonyPatch(typeof(SaveRestore), "DoAutomatedSave"), AutoPatch]
        static class Save_Patch
        {
            static bool Prefix() { saves++; order += "save;"; return !skipSave; }
            static void Postfix() => order += "saved;";
        }

        [HarmonyPatch(typeof(SaveRestore), "Load"), AutoPatch]
        static class Load_Patch
        {
            static void Postfix(bool __result) { loads++; loaded = __result; boot += "load;"; }
        }

        void OnServerSave() { hooked++; order += "hook;"; }

        [ConsoleCommand("rsf.order")]
        void Order(ConsoleSystem.Arg arg) { arg.ReplyWith(order); order = ""; }

        [ConsoleCommand("rsf.routes")]
        void Routes(ConsoleSystem.Arg arg)
        {
            if (arg.HasArgs()) skipSave = arg.GetString(0) == "1";
            arg.ReplyWith($"{inits} {saves} {hooked} {loads} {loaded} {opened}");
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
    for site in [Site::ChatSayImpl, Site::ChatBroadcast, Site::BasePlayerPlayerInit, Site::SaveRestoreDoAutomatedSave, Site::SaveRestoreLoad, Site::ServerMgrOpenConnection, Site::BootstrapStartupShared] {
        assert!(patched(site), "{site:?} patched");
    }
    // Vanilla's boot order: StartupShared, Load, OpenConnection.
    assert_eq!(counts(h, "rsf.boot"), "startup;started;load;open;");
    // Player 1's PlayerInit ran through the patch (the proxy has its user id); no save to load.
    // ServerMgr.OpenConnection's postfix ran once, replayed at boot after Load.
    assert_eq!(counts(h, "rsf.routes"), "1 0 0 1 False 1");
    // Prefix, the body (its OnPlayerConnected), then the postfix on the joined player.
    let joined = counts(h, "rsf.order");
    assert!(joined.contains("init;connected;inited True;"), "{joined}");

    // Past the chat rate limit. The prefix skips "hushed"; Oxide's chat hook still answers /echo.
    h.advance(Duration::from_secs(2));
    assert_eq!(chat(h, "hushed words"), Vec::<String>::new(), "the prefix skipped sayImpl");
    assert_eq!(counts(h, "rsf.order"), "say;said;", "a skipped original still runs the postfix");
    assert_eq!(chat(h, "/echo routed"), [r#"chat.add "2" "0" "routed""#]);
    h.advance(Duration::from_secs(2));
    counts(h, "rsf.order");
    chat(h, "plain words");
    assert_eq!(counts(h, "rsf.order"), "say;chat;said;", "OnPlayerChat inside the original");

    // Ours and a plugin's own Broadcast run the prefix: the message it left, or none.
    crate::conn::chat::broadcast(h.sim.world_mut(), "rsf:a", "SERVER", "#eee");
    assert_eq!(broadcasts(h), [r##"chat.add "2" "0" "<color=#eee>SERVER</color> rsf:a!""##]);
    assert_eq!(counts(h, "rsf.bcast rsf:b"), "ok");
    assert_eq!(broadcasts(h), [r##"chat.add "2" "0" "<color=#f00>rsf</color> rsf:b!""##]);
    crate::conn::chat::broadcast(h.sim.world_mut(), "rsf:drop", "SERVER", "#eee");
    assert_eq!(broadcasts(h), Vec::<String>::new(), "the prefix skipped Broadcast");

    // server.save's DoAutomatedSave: the prefix, then OnServerSave (no save path here); skipped: neither.
    crate::persist::do_automated_save(h.sim.world_mut(), true);
    assert_eq!(counts(h, "rsf.routes 1"), "1 1 1 1 False 1");
    assert_eq!(counts(h, "rsf.order"), "save;hook;saved;");
    crate::persist::do_automated_save(h.sim.world_mut(), true);
    assert_eq!(counts(h, "rsf.routes 0"), "1 2 1 1 False 1");
    assert_eq!(counts(h, "rsf.order"), "save;saved;");
}
