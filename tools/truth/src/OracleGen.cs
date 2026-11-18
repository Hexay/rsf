using System;
using System.Collections.Generic;
using System.Linq;
using Newtonsoft.Json.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// Input rows for one `[[gen]]` block: one generator per flat slot. Enumerating generators
    /// (list, edges, ulps) expand as a cartesian product; the block emits product × count rows,
    /// drawing every other slot afresh per row, in slot order (so `plus`/`between` see earlier slots).
    /// </summary>
    internal static class OracleGen
    {
        private static readonly object[] Edges32 =
        {
            0f, -0f, 1f, -1f, float.Epsilon, -float.Epsilon, 1.17549435e-38f, float.MaxValue, float.MinValue,
            float.PositiveInfinity, float.NegativeInfinity, float.NaN, 0.5f, 1e-5f, 360f, -360f, 180f,
        };

        public static List<object[]> Rows(JObject block, Type[] kinds, object self, int seed)
        {
            var gens = (JArray)block["in"];
            if (gens.Count != kinds.Length) throw new Exception($"gen has {gens.Count} slots, signature {kinds.Length}");
            var rng = new Random((int?)block["seed"] ?? seed);
            var count = (int?)block["count"] ?? 1;
            var lists = new List<object>[kinds.Length];
            for (var k = 0; k < kinds.Length; k++) lists[k] = Enumerate((JObject)gens[k], kinds[k], self);
            var product = lists.Aggregate(1, (n, l) => n * (l?.Count ?? 1));
            var rows = new List<object[]>(product * count);
            for (var p = 0; p < product; p++)
                for (var c = 0; c < count; c++)
                {
                    var row = new object[kinds.Length];
                    var rest = p;
                    for (var k = 0; k < kinds.Length; k++)
                    {
                        if (lists[k] != null)
                        {
                            row[k] = lists[k][rest % lists[k].Count];
                            rest /= lists[k].Count;
                        }
                        else row[k] = Draw((JObject)gens[k], kinds[k], row, rng);
                    }
                    rows.Add(row);
                }
            return rows;
        }

        private static List<object> Enumerate(JObject g, Type kind, object self)
        {
            if (g["list"] is JArray list) return list.Select(v => OracleValues.Literal(kind, ((JValue)v).Value)).ToList();
            if (g["edges"] != null)
            {
                if (kind != typeof(float)) throw new Exception("edges: f32 only");
                return Edges32.ToList();
            }
            if (g["ulps"] == null) return null;
            var n = (int)g["ulps"];
            IEnumerable<object> around = g["live"] != null
                ? OracleValues.Path(self, (string)g["live"])
                : ((JArray)g["around"]).Select(v => OracleValues.Literal(kind, ((JValue)v).Value));
            var outv = new List<object>();
            foreach (var a in around)
                for (var u = -n; u <= n; u++) outv.Add(OracleValues.Ulps(OracleValues.Narrow(kind, OracleValues.Wide(a)), u));
            return outv;
        }

        private static object Draw(JObject g, Type kind, object[] row, Random rng)
        {
            if (g["zero"] != null && rng.NextDouble() < (double)g["zero"]) return OracleValues.Narrow(kind, 0);
            if (g["same"] != null) return row[(int)g["same"]];
            if (g["bits"] != null)
            {
                var hi = (uint)rng.Next(1 << 16);
                var lo = (uint)rng.Next(1 << 16);
                if (kind == typeof(float)) return BitConverter.Int32BitsToSingle((int)(hi << 16 | lo));
                if (kind == typeof(int)) return (int)(hi << 16 | lo);
                throw new Exception("bits: f32/i32 only");
            }
            if (g["between"] is JArray bt)
            {
                var a = row[(int)bt[0]];
                var b = row[(int)bt[1]];
                if (a is float fa) return fa + (float)rng.NextDouble() * ((float)b - fa);
                var da = OracleValues.Wide(a);
                return OracleValues.Narrow(kind, da + rng.NextDouble() * (OracleValues.Wide(b) - da));
            }
            double v;
            if (g["range"] is JArray r) v = (double)r[0] + rng.NextDouble() * ((double)r[1] - (double)r[0]);
            else if (g["log10"] is JArray e) v = Math.Pow(10, (double)e[0] + rng.NextDouble() * ((double)e[1] - (double)e[0]));
            else throw new Exception("generator needs list/edges/ulps/range/log10/bits/between/same: " + g);
            if (g["neg"] != null && rng.NextDouble() < (double)g["neg"]) v = -v;
            if (g["plus"] == null) return OracleValues.Narrow(kind, v);
            var basev = row[(int)g["plus"]];
            if (basev is float f) return f + (float)v;
            return OracleValues.Narrow(kind, OracleValues.Wide(basev) + v);
        }
    }
}
