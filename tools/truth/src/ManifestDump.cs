using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;

namespace Rsf.Truth
{
    /// <summary>manifest.json: build identity, protocol numbers, per-file counts, errors, timestamps. Written last; the runner waits on it.</summary>
    internal static class ManifestDump
    {
        public static void Write(Out o, DateTime startedUtc)
        {
            var m = Out.Obj();
            m["build"] = Environment.GetEnvironmentVariable("RSF_TRUTH_BUILD");
            m["protocol"] = Protocol();
            m["buildInfo"] = BuildInfo();
            m["unityVersion"] = UnityEngine.Application.unityVersion;
            m["manifestCrc"] = GameManifest.CRC;
            m["worldSize"] = ConVar.Server.worldsize;
            m["seed"] = ConVar.Server.seed;
            m["files"] = o.Counts;
            m["errors"] = o.Errors;
            m["startedUtc"] = startedUtc.ToString("o");
            m["finishedUtc"] = DateTime.UtcNow.ToString("o");
            o.Write("manifest.json", m, -1);
        }

        // Rust.Protocol members are consts: read at runtime, or they'd be the values of the build we compiled against.
        private static SortedDictionary<string, object> Protocol()
        {
            var d = Out.Obj();
            var t = typeof(Rust.Protocol);
            foreach (var f in t.GetFields(BindingFlags.Public | BindingFlags.Static)) d[f.Name] = f.GetValue(null);
            foreach (var p in t.GetProperties(BindingFlags.Public | BindingFlags.Static)) d[p.Name] = Game.Try(() => p.GetValue(null)?.ToString());
            return d;
        }

        private static object BuildInfo()
        {
            var type = AppDomain.CurrentDomain.GetAssemblies()
                .Select(a => { try { return a.GetType("Facepunch.BuildInfo", false); } catch { return null; } })
                .FirstOrDefault(t => t != null);
            var current = type?.GetProperty("Current", BindingFlags.Public | BindingFlags.Static)?.GetValue(null);
            return current == null ? null : Props(current, 0);
        }

        private static object Props(object o, int depth)
        {
            if (o == null || o is string || o.GetType().IsPrimitive || o is Enum || o is DateTime) return o?.ToString();
            if (depth > 2) return o.ToString();
            var d = Out.Obj();
            foreach (var p in o.GetType().GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.GetIndexParameters().Length == 0))
                d[p.Name] = Game.Try(() => Props(p.GetValue(o), depth + 1));
            return d;
        }
    }
}
