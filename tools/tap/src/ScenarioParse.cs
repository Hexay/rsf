using System;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.parse <text>`: Mono's parse of one console argument, as bits, for rsf-vectors
    /// `cs_parse` (data/scenarios/cs-parse.txt). Reply `parse f=<GetFloat>|- d=<ToFloat>|- v=<x>,<y>,<z>`:
    /// `-` where the parse failed (both sentinel defaults came back).
    /// </summary>
    internal static class ScenarioParse
    {
        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("parse", "<text>", Parse));
            add(cmd("parseint", "<text>", ParseInt));
        }

        /// `rsf.parseint <text>`: reply `parseint i=<GetInt>|- u=<GetUInt64>|-`.
        private static void ParseInt(ConsoleSystem.Arg arg)
        {
            int i1 = arg.GetInt(0, 1), i2 = arg.GetInt(0, 2);
            ulong u1 = arg.GetUInt64(0, 1), u2 = arg.GetUInt64(0, 2);
            arg.ReplyWith($"parseint i={(i1 == i2 ? i1.ToString(System.Globalization.CultureInfo.InvariantCulture) : "-")} u={(u1 == u2 ? u1.ToString(System.Globalization.CultureInfo.InvariantCulture) : "-")}");
        }

        private static string B(float f) => $"0x{BitConverter.ToUInt32(BitConverter.GetBytes(f), 0):x8}";

        private static string Or(float a, float b) => BitConverter.ToUInt32(BitConverter.GetBytes(a), 0) == BitConverter.ToUInt32(BitConverter.GetBytes(b), 0) ? B(a) : "-";

        private static void Parse(ConsoleSystem.Arg arg)
        {
            var s = arg.GetString(0);
            var f = Or(arg.GetFloat(0, 1f), arg.GetFloat(0, 2f));
            var d = Or(Facepunch.Extend.StringExtensions.ToFloat(s, 1f), Facepunch.Extend.StringExtensions.ToFloat(s, 2f));
            var v = arg.GetVector3(0);
            arg.ReplyWith($"parse f={f} d={d} v={B(v.x)},{B(v.y)},{B(v.z)}");
        }
    }
}
