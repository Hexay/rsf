using System;
using System.Globalization;
using System.IO;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DET_SPAWNS=&lt;last frame&gt;: the net-id stream of the boot (f -1) and frames 0..last, to
    /// det-spawns.jsonl. One line per event:
    /// {"ev":"uid","f","id","what","site"} per Network.Server.TakeUID (what = entity, item:&lt;shortname&gt;,
    /// container or other; site = the managed callers, innermost first);
    /// {"ev":"spawn","f","id","prefab","type","name","parent","pos","load"} per BaseNetworkable.Spawn
    /// (load = it came with its net id: a save record); {"ev":"kill","f","id","prefab"} per Kill;
    /// {"ev":"parent","f","id","parent"} per SetParent of a spawned entity.
    /// `replay spawndiff` aligns it with ours' (docs/net/replay/STREAMS.md § Spawn stream).
    /// </summary>
    internal static class SpawnLog
    {
        private static StreamWriter _out;
        private static int _last;
        private static string _what;
        private static readonly System.Collections.Generic.Stack<bool> Loaded = new System.Collections.Generic.Stack<bool>();

        public static void Arm(Harmony harmony, string dir)
        {
            var env = Environment.GetEnvironmentVariable("RSF_DET_SPAWNS");
            if (string.IsNullOrEmpty(env)) return;
            _last = int.Parse(env, CultureInfo.InvariantCulture);
            _out = new StreamWriter(Path.Combine(dir, "det-spawns.jsonl"), false, new UTF8Encoding(false), 1 << 16);
            harmony.Patch(AccessTools.Method(typeof(Network.Server), nameof(Network.Server.TakeUID)),
                postfix: new HarmonyMethod(typeof(SpawnLog), nameof(TakeUidPostfix)));
            harmony.Patch(AccessTools.Method(typeof(BaseNetworkable), nameof(BaseNetworkable.Spawn)),
                prefix: new HarmonyMethod(typeof(SpawnLog), nameof(SpawnPrefix)),
                postfix: new HarmonyMethod(typeof(SpawnLog), nameof(SpawnPostfix)));
            harmony.Patch(AccessTools.Method(typeof(BaseNetworkable), nameof(BaseNetworkable.Kill)),
                prefix: new HarmonyMethod(typeof(SpawnLog), nameof(KillPrefix)));
            harmony.Patch(AccessTools.Method(typeof(BaseEntity), nameof(BaseEntity.SetParent), new[] { typeof(BaseEntity), typeof(uint), typeof(bool), typeof(bool) }),
                postfix: new HarmonyMethod(typeof(SpawnLog), nameof(SetParentPostfix)));
            harmony.Patch(AccessTools.Method(typeof(Item), nameof(Item.Initialize)),
                prefix: new HarmonyMethod(typeof(SpawnLog), nameof(ItemPrefix)));
            harmony.Patch(AccessTools.Method(typeof(ItemContainer), nameof(ItemContainer.GiveUID)),
                prefix: new HarmonyMethod(typeof(SpawnLog), nameof(ContainerPrefix)));
        }

        public static void Close()
        {
            _out?.Dispose();
            _out = null;
        }

        /// -1 before the start frame (boot), else frames since it; null past the last logged frame.
        private static int? Frame()
        {
            if (_out == null) return null;
            var f = DetClock.StartFrame < 0 ? -1 : Time.frameCount - DetClock.StartFrame;
            return f > _last ? (int?)null : f;
        }

        private static void ItemPrefix(ItemDefinition template) => _what = "item:" + template?.shortname;

        private static void ContainerPrefix() => _what = "container";

        private static void SpawnPrefix(BaseNetworkable __instance)
        {
            Loaded.Push(__instance.net != null);
            if (__instance.net == null) _what = "entity";
        }

        private static void TakeUidPostfix(ulong __result)
        {
            var what = _what ?? "other";
            _what = null;
            if (!(Frame() is int f)) return;
            var sb = new StringBuilder(256).Append("{\"ev\":\"uid\",\"f\":").Append(f).Append(",\"id\":").Append(__result)
                .Append(",\"what\":").Append(Json(what)).Append(",\"site\":").Append(Json(Site()));
            _out.WriteLine(sb.Append('}').ToString());
        }

        private static void SpawnPostfix(BaseNetworkable __instance)
        {
            var loaded = Loaded.Count > 0 && Loaded.Pop();
            if (!(Frame() is int f) || __instance.net == null) return;
            var p = __instance.transform.position;
            var parent = (__instance as BaseEntity)?.GetParentEntity()?.net?.ID.Value ?? 0;
            var sb = new StringBuilder(256).Append("{\"ev\":\"spawn\",\"f\":").Append(f).Append(",\"id\":").Append(__instance.net.ID.Value)
                .Append(",\"prefab\":").Append(__instance.prefabID).Append(",\"type\":").Append(Json(__instance.GetType().Name))
                .Append(",\"name\":").Append(Json(__instance.ShortPrefabName)).Append(",\"parent\":").Append(parent)
                .Append(",\"pos\":[").Append(F(p.x)).Append(',').Append(F(p.y)).Append(',').Append(F(p.z)).Append(']')
                .Append(",\"load\":").Append(loaded ? "true" : "false");
            _out.WriteLine(sb.Append('}').ToString());
        }

        /// Only spawned entities: a SetParent before Spawn shows in the spawn's `parent`.
        private static void SetParentPostfix(BaseEntity __instance)
        {
            if (!(Frame() is int f) || __instance.net == null) return;
            var parent = __instance.GetParentEntity()?.net?.ID.Value ?? 0;
            _out.WriteLine($"{{\"ev\":\"parent\",\"f\":{f},\"id\":{__instance.net.ID.Value},\"parent\":{parent}}}");
        }

        private static void KillPrefix(BaseNetworkable __instance)
        {
            if (!(Frame() is int f) || __instance.net == null || __instance.IsDestroyed) return;
            _out.WriteLine($"{{\"ev\":\"kill\",\"f\":{f},\"id\":{__instance.net.ID.Value},\"prefab\":{__instance.prefabID},\"site\":{Json(Site())}}}");
        }

        /// The managed callers outside this class, Harmony's wrappers and the uid plumbing.
        private static string Site()
        {
            var trace = new System.Diagnostics.StackTrace(2, false);
            var sb = new StringBuilder();
            var n = 0;
            for (var i = 0; i < trace.FrameCount && n < 8; i++)
            {
                var m = trace.GetFrame(i).GetMethod();
                var t = m?.DeclaringType;
                if (t == null || t == typeof(SpawnLog) || t == typeof(Network.Server)) continue;
                sb.Append(n++ == 0 ? "" : " < ").Append(t.Name).Append('.').Append(m.Name);
            }
            return sb.ToString();
        }

        private static string F(float v) => v.ToString("R", CultureInfo.InvariantCulture);

        private static string Json(string s) =>
            "\"" + (s ?? "").Replace("\\", "\\\\").Replace("\"", "\\\"") + "\"";
    }
}
