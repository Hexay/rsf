using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_WATCH=&lt;spec&gt; (grammar: crates/rsf-server/src/watch/spec.rs): each chosen frame, at
    /// ServerMgr.Update's end, the chosen entities' Save(forDisk) proto plus field paths, and the
    /// statics, into watch.jsonl. Records and differ: docs/net/REPLAY.md § Watch.
    /// </summary>
    internal static class WatchTap
    {
        /// Set while a watch save runs: RandTap drops what the save's own hooks write.
        internal static bool Saving;

        private static StreamWriter _out;
        private static readonly List<ulong> Ids = new List<ulong>();
        private static readonly HashSet<string> Prefabs = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        private static readonly List<(string, string[], Type)> Fields = new List<(string, string[], Type)>();
        private static readonly List<(string, Func<object>)> Statics = new List<(string, Func<object>)>();
        private static readonly MemoryStream Buf = new MemoryStream();
        private static bool _players;
        private static long _f0 = long.MinValue, _f1 = long.MaxValue, _every = 1;
        private static float _t0 = float.NegativeInfinity, _t1 = float.PositiveInfinity;

        public static void Arm(string dir)
        {
            var spec = Environment.GetEnvironmentVariable("RSF_WATCH");
            if (string.IsNullOrWhiteSpace(spec)) return;
            try { Parse(spec); }
            catch (Exception ex) { Debug.LogError("[rsf-tap] watch off: " + ex.Message); return; }
            _out = new StreamWriter(Path.Combine(dir, "watch.jsonl"), false, new UTF8Encoding(false), 1 << 16);
            var missing = Statics.Where(s => s.Item2 == null).Select(s => s.Item1);
            Debug.Log($"[rsf-tap] watch: {spec}; unresolved statics: [{string.Join(",", missing)}]");
        }

        private static string[] List(string v) =>
            v.Split(',').Select(s => s.Trim()).Where(s => s.Length > 0).ToArray();

        private static (string, string) Range(string v)
        {
            var i = v.IndexOf('-');
            if (i < 0) throw new FormatException($"range {v}: want a-b");
            return (v.Substring(0, i).Trim(), v.Substring(i + 1).Trim());
        }

        private static void Parse(string spec)
        {
            foreach (var raw in spec.Split(';').Select(s => s.Trim()).Where(s => s.Length > 0))
            {
                var eq = raw.IndexOf('=');
                var (k, v) = eq < 0 ? (raw, "") : (raw.Substring(0, eq).Trim(), raw.Substring(eq + 1));
                var inv = CultureInfo.InvariantCulture;
                switch (k)
                {
                    case "ids": case "id": Ids.AddRange(List(v).Select(ulong.Parse)); break;
                    case "prefab": case "prefabs": Prefabs.UnionWith(List(v)); break;
                    case "players": _players = true; break;
                    case "frames":
                        var (fa, fb) = Range(v);
                        if (fa.Length > 0) _f0 = long.Parse(fa, inv);
                        if (fb.Length > 0) _f1 = long.Parse(fb, inv);
                        break;
                    case "time":
                        var (ta, tb) = Range(v);
                        if (ta.Length > 0) _t0 = float.Parse(ta, inv);
                        if (tb.Length > 0) _t1 = float.Parse(tb, inv);
                        break;
                    case "every": _every = Math.Max(1, long.Parse(v.Trim(), inv)); break;
                    case "statics": Statics.AddRange(List(v).Select(p => (p, ProbeValue.Static(p)))); break;
                    case "fields":
                        Fields.AddRange(List(v).Select(p => (p, p.Split('.'), AccessTools.TypeByName(p.Split('.')[0]))));
                        break;
                    default: throw new FormatException("unknown key " + k);
                }
            }
        }

        private static IEnumerable<BaseNetworkable> Chosen()
        {
            var found = new SortedDictionary<ulong, BaseNetworkable>();
            foreach (var id in Ids)
            {
                var n = BaseNetworkable.serverEntities.Find(new NetworkableId(id));
                if (n != null) found[id] = n;
            }
            if (Prefabs.Count > 0)
                foreach (var n in BaseNetworkable.serverEntities)
                    if (n?.net != null && Prefabs.Contains(n.ShortPrefabName)) found[n.net.ID.Value] = n;
            if (_players)
                foreach (var p in BasePlayer.activePlayerList.Concat(BasePlayer.sleepingPlayerList))
                    if (p?.net != null) found[p.net.ID.Value] = p;
            return found.Values;
        }

        /// A path's value off the entity; a first segment naming a component type reads off that
        /// component (`FSMComponent.CurrentState.Name`).
        private static object Field(BaseNetworkable n, string[] parts, Type component)
        {
            if (component != null && typeof(Component).IsAssignableFrom(component))
            {
                var c = n.GetComponentInChildren(component);
                return c == null ? null : ProbeValue.Walk(c, parts, 1);
            }
            return ProbeValue.Walk(n, parts, 0);
        }

        public static void Frame()
        {
            if (_out == null) return;
            long f = DetClock.StartFrame < 0 ? Time.frameCount : Time.frameCount - DetClock.StartFrame;
            var tt = Time.time;
            if (f < _f0 || f > _f1 || tt < _t0 || tt > _t1 || (f - (_f0 == long.MinValue ? 0 : _f0)) % _every != 0) return;
            var head = "{\"f\":" + f.ToString(CultureInfo.InvariantCulture) + ",\"tt\":\"0x"
                + ((uint)BitConverter.SingleToInt32Bits(tt)).ToString("x8") + "\"";
            try
            {
                foreach (var n in Chosen()) Entity(head, n);
                if (Statics.Count > 0)
                {
                    var sb = new StringBuilder(head).Append(",\"statics\":{");
                    for (var i = 0; i < Statics.Count; i++)
                    {
                        if (i > 0) sb.Append(',');
                        ProbeValue.Str(sb, Statics[i].Item1);
                        sb.Append(':');
                        object v = null;
                        try { v = Statics[i].Item2?.Invoke(); }
                        catch { }
                        ProbeValue.Append(sb, v);
                    }
                    _out.WriteLine(sb.Append("}}").ToString());
                }
            }
            catch (Exception ex) { Debug.LogError("[rsf-tap] watch frame failed: " + ex); }
        }

        private static void Entity(string head, BaseNetworkable n)
        {
            var info = new BaseNetworkable.SaveInfo { forDisk = true, cachedTime = BaseNetworkable.ThreadSafeTime.TakeSnapshot() };
            Saving = true;
            try
            {
                using (info.msg = Facepunch.Pool.Get<ProtoBuf.Entity>())
                {
                    n.Save(info);
                    Buf.SetLength(0);
                    info.msg.WriteToStream(Buf);
                    n.PostSave(info);
                }
            }
            finally { Saving = false; }
            var sb = new StringBuilder(head, 256).Append(",\"ent\":").Append(n.net.ID.Value.ToString(CultureInfo.InvariantCulture))
                .Append(",\"pid\":").Append(n.prefabID.ToString(CultureInfo.InvariantCulture))
                .Append(",\"save\":\"").Append(Convert.ToBase64String(Buf.GetBuffer(), 0, (int)Buf.Length)).Append('"');
            if (Fields.Count > 0)
            {
                sb.Append(",\"v\":{");
                for (var i = 0; i < Fields.Count; i++)
                {
                    if (i > 0) sb.Append(',');
                    ProbeValue.Str(sb, Fields[i].Item1);
                    sb.Append(':');
                    ProbeValue.Append(sb, Field(n, Fields[i].Item2, Fields[i].Item3));
                }
                sb.Append('}');
            }
            _out.WriteLine(sb.Append('}').ToString());
        }

        public static void Flush() => _out?.Flush();

        public static void Close()
        {
            _out?.Dispose();
            _out = null;
        }
    }
}
