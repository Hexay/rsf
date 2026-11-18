using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;
using UnityEngine;
using static Rsf.Truth.OracleValues;

namespace Rsf.Truth
{
    /// <summary>
    /// Generic method oracle (docs/truth/TRUTH-EXTRACTOR.md § Oracle): reads RSF_ORACLE_IN (the
    /// data/oracle/*.toml specs as one JSON array, from `oracle spec`), invokes each `fn` by
    /// reflection (managed or icall) on generated inputs and writes `oracle.&lt;name&gt;.jsonl`: a header
    /// (fn, signature, each `this` with its `state`) then `{"t","in","out"|"err"}` rows in exact bits.
    /// </summary>
    internal static class OracleRunner
    {
        public static void Run(Out o)
        {
            var path = Environment.GetEnvironmentVariable("RSF_ORACLE_IN");
            if (string.IsNullOrEmpty(path)) return;
            foreach (JObject spec in JArray.Parse(File.ReadAllText(path)))
            {
                var name = (string)spec["name"];
                try
                {
                    var sb = new StringBuilder();
                    var rows = One(spec, sb);
                    o.WriteText($"oracle.{name}.jsonl", sb.ToString(), rows);
                }
                catch (Exception ex) { o.Errors["oracle." + name] = ex.ToString(); }
            }
        }

        private static int One(JObject spec, StringBuilder sb)
        {
            var fnName = (string)spec["fn"];
            var sep = fnName.LastIndexOf("::", StringComparison.Ordinal);
            var type = FindType(fnName.Substring(0, sep)) ?? throw new Exception("no type " + fnName);
            var args = Types(spec["args"]);
            var sets = (spec["set"] as JArray ?? new JArray()).Select(s => ((string)s["path"], Ty.Parse((string)s["type"]))).ToArray();
            var reads = (spec["read"] as JArray ?? new JArray()).Select(r => (string)r).ToArray();
            var state = (spec["state"] as JArray ?? new JArray()).Select(r => (string)r).ToArray();
            var method = Resolve(type, fnName.Substring(sep + 2), args);
            var sync = (bool?)spec["sync_physics"] ?? false;
            var seed = (int?)spec["seed"] ?? 26139947;

            var selves = new List<object>();
            Ty[] ctor = new Ty[0];
            Type newType = null;
            if (spec["this"] is JArray sel) selves.AddRange(sel.Select(s => Select((string)s)));
            else if (spec["this"] is JObject nw)
            {
                newType = FindType((string)nw["new"]) ?? throw new Exception("no type " + nw["new"]);
                ctor = Types(nw["args"]);
                selves.Add(null);
            }
            else selves.Add(null);

            var kinds = new List<Type>();
            foreach (var t in ctor.Concat(args).Concat(sets.Select(s => s.Item2))) t.Leaves(kinds);

            var header = new JObject
            {
                ["oracle"] = spec["name"], ["fn"] = fnName, ["build"] = Environment.GetEnvironmentVariable("RSF_TRUTH_BUILD"),
                ["world"] = $"{ConVar.Server.worldsize}/{ConVar.Server.seed}",
                ["in"] = new JArray(ctor.Concat(args).Concat(sets.Select(s => s.Item2)).Select(t => t.Name)),
                ["this"] = new JArray(selves.Select((s, i) => s == null ? null : new JObject
                {
                    ["sel"] = spec["this"][i],
                    ["state"] = JToken.FromObject(state.ToDictionary(p => p, p => Encode(Path(s, p).Single(), 1))),
                })),
            };
            sb.Append(header.ToString(Formatting.None)).Append('\n');

            var n = 0;
            for (var ti = 0; ti < selves.Count; ti++)
                foreach (JObject block in (JArray)spec["gen"])
                    foreach (var row in OracleGen.Rows(block, kinds.ToArray(), selves[ti], seed))
                    {
                        var line = new JObject { ["t"] = ti, ["in"] = new JArray(row.Select(v => JToken.FromObject(Encode(v)))) };
                        try
                        {
                            var i = 0;
                            var self = newType != null ? Construct(newType, ctor.Select(c => c.Build(row, ref i)).ToArray()) : selves[ti];
                            var a = args.Select(t => t.Build(row, ref i)).ToArray();
                            foreach (var (p, t) in sets) OracleValues.Set(self, p, t.Build(row, ref i));
                            if (sync) Physics.SyncTransforms();
                            var ret = method.Invoke(method.IsStatic ? null : self, a);
                            var outs = new JArray();
                            if (method.ReturnType != typeof(void)) Flat(outs, ret);
                            foreach (var p in reads) Flat(outs, Path(self, p).Single());
                            line["out"] = outs;
                        }
                        catch (Exception ex)
                        {
                            var e = ex is TargetInvocationException tie && tie.InnerException != null ? tie.InnerException : ex;
                            line["err"] = e.GetType().Name + ": " + e.Message;
                        }
                        sb.Append(line.ToString(Formatting.None)).Append('\n');
                        n++;
                    }
            return n;
        }

        private static Ty[] Types(JToken t) => (t as JArray ?? new JArray()).Select(s => Ty.Parse((string)s)).ToArray();

        private static void Flat(JArray into, object v)
        {
            var e = Encode(v);
            if (e is List<object> l) foreach (var x in l) into.Add(JToken.FromObject(x));
            else into.Add(e == null ? JValue.CreateNull() : JToken.FromObject(e));
        }

        private static MethodInfo Resolve(Type t, string name, Ty[] args)
        {
            var hits = t.GetMethods(Any).Where(m => m.Name == name && m.GetParameters().Length == args.Length
                && m.GetParameters().Select(p => p.ParameterType).SequenceEqual(args.Select(a => a.Clr))).ToArray();
            if (hits.Length != 1) throw new Exception($"{hits.Length} overloads of {t.Name}::{name}({string.Join(",", args.Select(a => a.Name))})");
            return hits[0];
        }

        /// <summary>A constructor taking the parts, or `params T[]` packing them all.</summary>
        private static object Construct(Type t, object[] parts)
        {
            var types = parts.Select(p => p.GetType()).ToArray();
            var direct = t.GetConstructor(types);
            if (direct != null) return direct.Invoke(parts);
            var arr = Array.CreateInstance(types[0], parts.Length);
            for (var i = 0; i < parts.Length; i++) arr.SetValue(parts[i], i);
            return Activator.CreateInstance(t, arr);
        }
    }
}
