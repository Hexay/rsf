using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `when = { ent = [..], user = [..], prefab = "..", frames = "a-b", t = "a-b", args = { k = v } }`
    /// (docs/net/PROBES.md § When): every key given must hold, else the call records nothing and
    /// takes none of the fn's cap. `frames` = det frames when DetClock runs, else Time.frameCount.
    /// </summary>
    internal sealed class ProbeWhen
    {
        public ulong[] Ent = Array.Empty<ulong>(), User = Array.Empty<ulong>();
        public string Prefab;
        public double[] Frames, T;
        /// Recorded name (param or watch path) → its value as probe.jsonl writes it.
        public (string Key, string Json)[] Args = Array.Empty<(string, string)>();

        public static int Frame => DetClock.StartFrame >= 0 ? Time.frameCount - DetClock.StartFrame : Time.frameCount;

        public bool Admits(BaseNetworkable owner, BasePlayer user, double now, Func<string, string> recorded)
        {
            var ent = owner?.net?.ID.Value;
            if (Ent.Length > 0 && (ent == null || Array.IndexOf(Ent, ent.Value) < 0)) return false;
            if (User.Length > 0 && (user == null || Array.IndexOf(User, (ulong)user.userID) < 0)) return false;
            if (Frames != null && !In(Frames, Frame)) return false;
            if (T != null && !In(T, now)) return false;
            if (Prefab != null && (owner == null || owner.PrefabName == null || owner.PrefabName.ToLowerInvariant().IndexOf(Prefab, StringComparison.Ordinal) < 0)) return false;
            foreach (var (k, json) in Args)
                if (recorded(k) != json) return false;
            return true;
        }

        private static bool In(double[] r, double x) => r[0] <= x && x <= r[1];

        /// `"a-b"` (inclusive) or `"a"`.
        public static double[] Range(string s)
        {
            var parts = s.Split('-');
            double N(string x) => double.TryParse(x.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out var d) ? d : throw new FormatException("probes: when range " + s);
            return parts.Length == 1 ? new[] { N(parts[0]), N(parts[0]) }
                : parts.Length == 2 ? new[] { N(parts[0]), N(parts[1]) } : throw new FormatException("probes: when range " + s);
        }

        /// The managed callers of a probed fn, innermost first: past this, the prefix and the
        /// patched method's own frame ([`Name`]).
        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
        public static void AppendStack(StringBuilder sb, int n)
        {
            var trace = new System.Diagnostics.StackTrace(3, false);
            sb.Append(",\"stack\":[");
            for (var i = 0; i < Math.Min(trace.FrameCount, n); i++)
            {
                if (i > 0) sb.Append(',');
                ProbeValue.Str(sb, Name(trace.GetFrame(i).GetMethod()));
            }
            sb.Append(']');
        }

        private static readonly Regex PatchSuffix = new Regex(@"_Patch\d+$");
        private static readonly Regex GenericArgs = new Regex(@"`\d+(\[\[.*\]\])?");
        private static readonly Regex LocalFn = new Regex(@"^<(\w+)>g__(\w+)\|[\d_]+$");

        /// `Type.Method` as probes name it: a Harmony replacement (`DynamicMethodDefinition`,
        /// `T.M_PatchN`) by its original, generic types without their arguments, a local function
        /// `<M>g__F|1_0` as `M.F` (ours' port tags spell them so).
        private static string Name(System.Reflection.MethodBase m)
        {
            if (m == null) return "?";
            var t = m.DeclaringType;
            if (t == null || t.FullName == "MonoMod.Utils.DynamicMethodDefinition") return GenericArgs.Replace(PatchSuffix.Replace(m.Name, ""), "");
            var local = LocalFn.Match(m.Name);
            var name = local.Success ? local.Groups[1].Value + "." + local.Groups[2].Value : m.Name;
            return TypeName(t) + "." + name;
        }

        private static string TypeName(Type t)
        {
            var name = t.Name;
            var tick = name.IndexOf('`');
            if (tick >= 0) name = name.Substring(0, tick);
            if (t.IsNested) return TypeName(t.DeclaringType) + "+" + name;
            return string.IsNullOrEmpty(t.Namespace) ? name : t.Namespace + "." + name;
        }

        /// The value text of a `when.args` entry: a string token in quotes, an array bracketed.
        public static string Json(string tok, Func<string> next)
        {
            if (tok == "[")
            {
                var items = new List<string>();
                for (var t = next(); t != "]"; t = next())
                    if (t != ",") items.Add(Json(t, next));
                return "[" + string.Join(",", items) + "]";
            }
            if (tok.Length > 0 && tok[0] == '"')
            {
                var sb = new StringBuilder();
                ProbeValue.Str(sb, tok.Substring(1));
                return sb.ToString();
            }
            return tok;
        }
    }
}
