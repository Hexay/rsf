using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Vehicle scenario commands (docs/server/VEHICLES.md § Engines and fuel):
    /// `rsf.input <player> <buttons> [mouseDx]` — one client tick's input for a connectionless bot:
    /// `serverInput.Flip` with `buttons` (BUTTON names joined by `|`, `-` for none) and a mouse delta,
    /// then `GetMounted().PlayerServerInput` as `BasePlayer.OnReceiveTick` does;
    /// `rsf.fuel <vehicle> <amount>` — `GetFuelSystem().AddFuel`;
    /// `rsf.dumpveh` — `[rsf-tap] veh <tag> <type> <flags> <fuel> <pendingFuel> <nextFuelCheckTime>
    /// <cachedHasFuel> <throttle> <brake> <health> <driver net id|0>` (floats as bits) per live tagged vehicle.
    /// </summary>
    internal static class ScenarioInput
    {
        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("input", "<player> <buttons|-> [mouseDx]", Input));
            add(cmd("fuel", "<vehicle> <amount>", Fuel));
            add(cmd("dumpveh", "", Dump));
        }

        private static void Input(ConsoleSystem.Arg arg)
        {
            if (!(Scenario.Find(arg.GetString(0)) is BasePlayer p)) { arg.ReplyWith("rsf.input: no player " + arg.GetString(0)); return; }
            var buttons = 0;
            foreach (var name in arg.GetString(1).Split('|'))
                if (name != "-" && name.Length > 0) buttons |= (int)(BUTTON)Enum.Parse(typeof(BUTTON), name, true);
            var msg = new InputMessage { ShouldPool = false, buttons = buttons, mouseDelta = new Vector3(arg.GetFloat(2), 0f, 0f), aimAngles = p.serverInput.current.aimAngles };
            p.serverInput.Flip(msg);
            var m = p.GetMounted();
            if (m != null) m.PlayerServerInput(p.serverInput, p);
            arg.ReplyWith($"rsf.input {buttons} -> {(m == null ? 0 : m.net.ID.Value)}");
        }

        private static void Fuel(ConsoleSystem.Arg arg)
        {
            var fs = (Scenario.Find(arg.GetString(0)) as BaseVehicle)?.GetFuelSystem();
            if (fs == null) { arg.ReplyWith("rsf.fuel: no fuel system " + arg.GetString(0)); return; }
            fs.AddFuel(arg.GetInt(1));
            arg.ReplyWith($"rsf.fuel {fs.GetFuelAmount()}");
        }

        private static string B(float f) => $"0x{BitConverter.ToUInt32(BitConverter.GetBytes(f), 0):x8}";

        private static object F(object o, string name) => o == null ? null : AccessTools.Field(o.GetType(), name)?.GetValue(o);

        private static void Dump(ConsoleSystem.Arg arg)
        {
            var n = 0;
            foreach (var kv in Scenario.Tags.OrderBy(k => k.Key, StringComparer.Ordinal))
            {
                if (!(kv.Value is BaseVehicle v)) continue;
                if (v.IsDestroyed) { Debug.Log($"[rsf-tap] veh {kv.Key} gone"); continue; }
                var fs = v.GetFuelSystem();
                var amount = fs == null ? -1 : fs.GetFuelAmount();
                var pending = F(fs, "pendingFuel") is float pf ? pf : 0f;
                var next = F(fs, "nextFuelCheckTime") is float nf ? nf : 0f;
                var cached = F(fs, "cachedHasFuel") is bool cb && cb;
                var g = v as GroundVehicle;
                var throttle = g != null ? g.GetThrottleInput() : 0f;
                var brake = g != null ? g.GetBrakeInput() : 0f;
                Debug.Log($"[rsf-tap] veh {kv.Key} {v.GetType().Name} {(int)v.flags} {amount} {B(pending)} {B(next)} {cached} {B(throttle)} {B(brake)} {B(v.health)} {(v.GetDriver() == null ? 0 : v.GetDriver().net.ID.Value)}");
                n++;
            }
            arg.ReplyWith($"rsf.dumpveh {n}");
        }
    }
}
