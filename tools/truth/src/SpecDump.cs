using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Newtonsoft.Json.Linq;
using UnityEngine;
using static Rsf.Truth.OracleValues;

namespace Rsf.Truth
{
    /// <summary>
    /// Spec dump (docs/truth/TRUTH-EXTRACTOR.md § Spec dump): RSF_DUMP_SPEC names a JSON spec (one object or an
    /// array); each writes the member paths `fields` of every live `type` object (from `from`, else the server
    /// entities or the scene), kept by `prefab` and `where`, as &lt;name&gt;.&lt;size&gt;.&lt;seed&gt;[.t&lt;s&gt;].json at
    /// each `at` second after boot.
    /// </summary>
    internal static class SpecDump
    {
        private sealed class Job
        {
            public JObject Spec;
            public float At;
        }

        private static readonly List<Job> Jobs = new List<Job>();
        private static float _boot;

        public static bool Pending => Jobs.Count > 0;

        public static void Run(Out o)
        {
            var path = Environment.GetEnvironmentVariable("RSF_DUMP_SPEC");
            if (string.IsNullOrEmpty(path)) return;
            var tok = JToken.Parse(File.ReadAllText(path));
            _boot = Time.time;
            foreach (JObject spec in tok is JArray a ? a : new JArray(tok))
            {
                var ats = spec["at"] is JArray l ? l.Select(x => (float)x) : new[] { (float?)spec["at"] ?? 0f };
                foreach (var at in ats) Jobs.Add(new Job { Spec = spec, At = at });
            }
            Tick(o);
        }

        /// <summary>Writes every job that is due; true once none is left.</summary>
        public static bool Tick(Out o)
        {
            var now = Time.time - _boot;
            foreach (var j in Jobs.Where(j => j.At <= now).ToList())
            {
                Jobs.Remove(j);
                var name = (string)j.Spec["name"];
                var file = j.At > 0 ? $"{name}.{World.Size}.{World.Seed}.t{j.At}.json" : $"{name}.{World.Size}.{World.Seed}.json";
                try { Write(o, j.Spec, file, now); }
                catch (Exception ex) { o.Errors["dump." + file] = ex.ToString(); }
            }
            return Jobs.Count == 0;
        }

        private static void Write(Out o, JObject spec, string file, float since)
        {
            var type = FindType((string)spec["type"]) ?? throw new Exception("no type " + spec["type"]);
            var fields = (spec["fields"] as JArray ?? new JArray()).Select(f => (string)f).ToArray();
            var where = (spec["where"] as JObject ?? new JObject()).Properties().ToArray();
            var prefab = spec["prefab"] == null ? null : Glob((string)spec["prefab"]);
            var bits = ((string)spec["floats"] ?? "bits") == "bits";
            var rows = new List<object>();
            foreach (var obj in Objects(type, (string)spec["from"]))
            {
                if (prefab != null && !prefab.IsMatch(PrefabOf(obj) ?? "")) continue;
                if (!where.All(w => Matches(Get(obj, w.Name), w.Value))) continue;
                var row = Out.Obj();
                foreach (var f in fields)
                {
                    try { row[f] = Value(Get(obj, f), bits); }
                    catch (Exception ex) { row[f] = "<error: " + (ex.InnerException ?? ex).Message + ">"; }
                }
                rows.Add(row);
            }
            var tree = Out.Obj();
            tree["spec"] = spec;
            tree["build"] = Environment.GetEnvironmentVariable("RSF_TRUTH_BUILD");
            tree["world"] = $"{World.Size}/{World.Seed}";
            tree["secondsAfterBoot"] = since;
            tree["time"] = Time.time;
            tree["rows"] = rows;
            o.Write(file, tree, rows.Count);
        }

        /// <summary>`from` (a selector, its list or dictionary values) or the default source, kept to `type`:
        /// entities in serverEntities order, other Unity objects (inactive too) by hierarchy path.</summary>
        private static IEnumerable<object> Objects(Type type, string from)
        {
            if (from != null)
            {
                var src = Select(from);
                var items = src is IDictionary d ? (IEnumerable)d.Values : src as IEnumerable ?? new[] { src };
                return items.Cast<object>().Where(type.IsInstanceOfType).ToList();
            }
            if (typeof(BaseNetworkable).IsAssignableFrom(type))
                return BaseNetworkable.serverEntities.Cast<object>().Where(type.IsInstanceOfType).ToList();
            if (!typeof(UnityEngine.Object).IsAssignableFrom(type)) throw new Exception(type.Name + " is not a Unity object: give `from`");
            return UnityEngine.Object.FindObjectsOfType(type, true).Cast<object>()
                .OrderBy(x => PathOf(x) ?? "", StringComparer.Ordinal).ToList();
        }

        /// <summary>A member path (OracleValues.Path segments) plus `$type`, `$path` (hierarchy) and `$owner`
        /// (the BaseEntity at or above a component); a null on the way yields null.</summary>
        private static object Get(object root, string path)
        {
            var cur = root;
            foreach (var seg in path.Split('.'))
            {
                if (cur == null || cur is UnityEngine.Object u && u == null) return null;
                switch (seg)
                {
                    case "$type": cur = cur.GetType().Name; break;
                    case "$path": cur = PathOf(cur); break;
                    case "$owner": cur = cur is Component c ? c.GetComponentInParent<BaseEntity>(true) : null; break;
                    default:
                        var hits = OracleValues.Path(cur, seg);
                        cur = seg.EndsWith("[]") ? hits : hits.Single();
                        break;
                }
            }
            return cur;
        }

        private static string PathOf(object o) =>
            o is Component c ? VehicleDump.Path(c.transform, null) : o is GameObject g ? VehicleDump.Path(g.transform, null) : null;

        private static string PrefabOf(object o)
        {
            var e = o as BaseNetworkable ?? (o is Component c ? c.GetComponentInParent<BaseEntity>(true) : null);
            return e == null ? null : e.PrefabName;
        }

        private static Regex Glob(string pattern) =>
            new Regex("^" + Regex.Escape(pattern).Replace("\\*", ".*") + "$", RegexOptions.CultureInvariant);

        /// <summary>A `where` value: equal JSON (floats as values), an enum by name, or any of a list.</summary>
        private static bool Matches(object actual, JToken want)
        {
            if (want is JArray any) return any.Any(w => Matches(actual, w));
            if (actual is Enum e && want.Type == JTokenType.String) return e.ToString() == (string)want;
            var have = Value(actual, false);
            return JToken.DeepEquals(have == null ? JValue.CreateNull() : JToken.FromObject(have), want);
        }

        /// <summary>OracleValues.Encode (f32/f64 as hex bits, a Unity object as its name), with bools as
        /// JSON bools and, when !bits, floats as numbers.</summary>
        private static object Value(object v, bool bits)
        {
            switch (v)
            {
                case bool b: return b;
                case UnityEngine.Object u: return u == null ? null : Encode(u, 1);
            }
            if (!bits)
                switch (v)
                {
                    case float f: return f;
                    case double d: return d;
                    case Vector2 a: return new List<object> { a.x, a.y };
                    case Vector3 a: return new List<object> { a.x, a.y, a.z };
                    case Quaternion a: return new List<object> { a.x, a.y, a.z, a.w };
                }
            if (v is IList l && !(v is string)) return l.Cast<object>().Select(x => Value(x, bits)).ToList();
            return Encode(v);
        }
    }
}
