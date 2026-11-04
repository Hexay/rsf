using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// The mod's server convars/commands, added to ConsoleSystem.Index.Server.Dict. Mods load before
    /// Bootstrap.Init_Tier0 rebuilds that dictionary, so registration re-runs after Index.Initialize;
    /// `+rsf.loopbackauth 1` on the command line then applies like any convar.
    /// </summary>
    internal static class Commands
    {
        private static TapWriter _tap;

        public static void Arm(Harmony h, TapWriter tap)
        {
            _tap = tap;
            h.Patch(AccessTools.Method(typeof(ConsoleSystem.Index), nameof(ConsoleSystem.Index.Initialize)),
                postfix: new HarmonyMethod(typeof(Commands), nameof(Register)));
            if (ConsoleSystem.Index.All != null) Register();
        }

        private static void Register()
        {
            Add(new ConsoleSystem.Command
            {
                Name = "loopbackauth", Parent = "rsf", FullName = "rsf.loopbackauth", ServerAdmin = true, Variable = true,
                Description = "Skip the Steam ticket check for 127.0.0.1 connections (botfarm, local staging only)",
                GetOveride = () => LoopbackAuth.Enabled ? "1" : "0",
                SetOveride = v => LoopbackAuth.Enabled = v == "1" || v == "true" || v == "True",
            });
            var mark = new ConsoleSystem.Command
            {
                Name = "mark", Parent = "rsf", FullName = "rsf.mark", ServerAdmin = true, Arguments = "<label>",
                Description = "Write a marker record into the tap stream",
            };
            mark.Call = Mark;
            Add(mark);
        }

        private static void Add(ConsoleSystem.Command c)
        {
            ConsoleSystem.Index.Server.Dict[c.FullName] = c;
        }

        private static void Mark(ConsoleSystem.Arg arg)
        {
            var raw = arg.RawCommand?.Trim() ?? "";
            var space = raw.IndexOf(' ');
            var label = Label(space < 0 ? "" : raw.Substring(space + 1).Trim().Trim('"'));
            var t = _tap?.Mark(label, Server()?.GetLastUIDGiven() ?? 0);
            arg.ReplyWith(t == null ? "rsf.mark: tap closed" : $"rsf.mark {label} t={t}");
            Debug.Log($"[rsf-tap] mark {label} t={t}");
        }

        // Network.Net lives in an assembly the mod does not reference.
        private static Network.Server Server() =>
            AccessTools.Field(AccessTools.TypeByName("Network.Net"), "sv")?.GetValue(null) as Network.Server;

        /// rsf_net::tap parses string values without escapes: no quotes, backslashes or controls.
        private static string Label(string s)
        {
            var sb = new StringBuilder(s.Length);
            foreach (var c in s) sb.Append(c == '"' || c == '\\' || c < 0x20 ? '_' : c);
            return sb.ToString();
        }
    }
}
