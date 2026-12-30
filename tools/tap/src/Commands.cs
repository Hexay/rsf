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
            var clear = new ConsoleSystem.Command
            {
                Name = "clearbodies", Parent = "rsf", FullName = "rsf.clearbodies", ServerAdmin = true,
                Description = "Kill every corpse, dropped backpack and dropped item (botfarm, before a window's start save)",
            };
            clear.Call = ClearBodies;
            Add(clear);
            var probes = new ConsoleSystem.Command
            {
                Name = "probes", Parent = "rsf", FullName = "rsf.probes", ServerAdmin = true, Arguments = "<probes.toml>",
                Description = "Unpatch the current function probes and arm this config's (docs/net/PROBES.md)",
            };
            probes.Call = a => a.ReplyWith(ProbeTap.Rearm(a.GetString(0)));
            Add(probes);
            var flush = new ConsoleSystem.Command
            {
                Name = "flush", Parent = "rsf", FullName = "rsf.flush", ServerAdmin = true,
                Description = "Flush the live tap/coverage/rand/probe/watch streams now (botfarm, before slicing a window)",
            };
            flush.Call = a => { TapMod.FlushStreams(); a.ReplyWith("rsf.flush done"); };
            Add(flush);
            var postload = new ConsoleSystem.Command
            {
                Name = "postload", Parent = "rsf", FullName = "rsf.postload", ServerAdmin = true,
                Description = "Count the loaded save's post-load work still pending (botfarm boot; tools/tap/src/PostLoad.cs)",
            };
            postload.Call = a => a.ReplyWith("rsf.postload " + PostLoad.Pending());
            Add(postload);
            Scenario.Register(Add);
        }

        /// Bodies left by earlier windows are PhysX rigidbodies ours cannot follow (docs/physics/PHYSICS.md § Dropped bodies).
        private static void ClearBodies(ConsoleSystem.Arg arg)
        {
            var doomed = new System.Collections.Generic.List<BaseEntity>();
            foreach (var e in BaseNetworkable.serverEntities)
                if (e is BaseCorpse || e is DroppedItemContainer || e is WorldItem) doomed.Add((BaseEntity)e);
            foreach (var e in doomed)
                if (!e.IsDestroyed) e.Kill();
            arg.ReplyWith($"rsf.clearbodies killed {doomed.Count}");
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
            GroupOrderTap.Mark(label);
            var t = _tap?.Mark(label, Server()?.GetLastUIDGiven() ?? 0);
            BodyTap.Mark();
            OcclusionSeenTap.Mark();
            HerdTap.Mark(label);
            LivestockTap.Mark(label);
            GrazeTap.Mark(label);
            FishTap.Mark(label);
            RealReadTap.Mark();
            DecayOrderTap.Mark();
            TurretTriggerTap.Mark();
            ReputationTap.Mark();
            ProbeTap.Mark();
            VehicleSleepTap.Mark();
            FoodSleepTap.Mark();
            FixedGridTap.Mark();
            arg.ReplyWith(t == null ? "rsf.mark: tap closed" : $"rsf.mark {label} t={t}");
            Debug.Log($"[rsf-tap] mark {label} t={t}");
        }

        // Network.Net lives in an assembly the mod does not reference.
        internal static Network.Server Server() =>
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
