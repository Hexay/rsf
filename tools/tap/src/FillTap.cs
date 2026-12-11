using System;
using System.Globalization;
using System.IO;
using System.Text;
using System.Threading;
using HarmonyLib;
using UnityEngine;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_FILL=1 (det runs): every try of a DensitySpawnPopulation.SubFill, to det-fill.jsonl, for
    /// `replay fillcheck` (research/audit-2026-12-11-throughput.md item 3). Floats are their uint bits.
    /// {"ev":"sub","f","pop","n","init"} per SubFill; {"ev":"smp","s"} per Sample (Random state at entry);
    /// {"ev":"try","x","z","h"[,"fac"][,"cast":{"y","layer","path","ent","prefab"}][,"sphere"]} per try;
    /// {"ev":"smp_end","ok"}; after an ok sample the filters SubFill ran: {"ev":"fr","fac"} per FilterRadius probe, {"ev":"npc","r"}, {"ev":"shore","d"},
    /// {"ev":"monument","r"}, then {"ev":"take","ok","prefab"}, {"ev":"count","n"}, {"ev":"val","k","ok","x","y","z"} per SpawnHandler.Validate stage (Prefab.Apply*s, pos after decor), {"ev":"spawn","status"}.
    /// </summary>
    internal static class FillTap
    {
        private static StreamWriter _out;
        private static int _main;
        private static int _inSub, _inSample, _nested;
        private static StringBuilder _try;

        public static void Arm(Harmony h, string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_FILL") != "1") return;
            _main = Thread.CurrentThread.ManagedThreadId;
            _out = new StreamWriter(Path.Combine(dir, "det-fill.jsonl"), false, new UTF8Encoding(false), 1 << 16);
            Patch(h, AccessTools.Method(typeof(DensitySpawnPopulation), nameof(DensitySpawnPopulation.SubFill)), nameof(SubPre), nameof(SubPost));
            Patch(h, AccessTools.Method(typeof(SpawnDistribution), nameof(SpawnDistribution.Sample),
                new[] { typeof(Vector3).MakeByRefType(), typeof(Quaternion).MakeByRefType(), typeof(ByteQuadtree.Element), typeof(bool), typeof(float), typeof(float), typeof(SpawnFilter), typeof(float) }),
                nameof(SamplePre), nameof(SamplePost));
            Patch(h, AccessTools.Method(typeof(TerrainHeightMap), nameof(TerrainHeightMap.GetHeight), new[] { typeof(Vector3) }), null, nameof(HeightPost));
            Patch(h, AccessTools.Method(typeof(SpawnFilter), nameof(SpawnFilter.GetFactor), new[] { typeof(Vector3), typeof(bool), typeof(float) }), nameof(NestPre), nameof(FactorPost));
            Patch(h, AccessTools.Method(typeof(Physics), nameof(Physics.Raycast), new[] { typeof(Vector3), typeof(Vector3), typeof(RaycastHit).MakeByRefType(), typeof(float), typeof(int) }), null, nameof(CastPost));
            Patch(h, AccessTools.Method(typeof(Physics), nameof(Physics.SphereCast), new[] { typeof(Vector3), typeof(float), typeof(Vector3), typeof(RaycastHit).MakeByRefType(), typeof(float), typeof(int) }), null, nameof(CastPost));
            Patch(h, AccessTools.Method(typeof(Physics), nameof(Physics.CheckSphere), new[] { typeof(Vector3), typeof(float), typeof(int) }), null, nameof(SpherePost));
            Patch(h, AccessTools.Method(typeof(DensitySpawnPopulation), "AnyBlockingNpcInRadius"), null, nameof(NpcPost));
            Patch(h, AccessTools.Method(typeof(TerrainTexturing), nameof(TerrainTexturing.GetCoarseDistanceToShore), new[] { typeof(Vector3) }), null, nameof(ShorePost));
            Patch(h, AccessTools.Method(typeof(TerrainPath), nameof(TerrainPath.FindMonumentWithBoundsOverlap)), null, nameof(MonumentPost));
            Patch(h, AccessTools.Method(typeof(DensitySpawnPopulation), nameof(DensitySpawnPopulation.TryTakeRandomPrefab)), null, nameof(TakePost));
            Patch(h, AccessTools.Method(typeof(SpawnDistribution), nameof(SpawnDistribution.GetCount), new[] { typeof(Vector3) }), null, nameof(CountPost));
            Patch(h, AccessTools.Method(typeof(SpawnHandler), "SpawnPopulationBase.ISpawnHandler.TrySpawn"), null, nameof(SpawnPost));
            foreach (var m in typeof(Prefab).GetMethods())
                if (m.DeclaringType == typeof(Prefab) && m.Name.StartsWith("Apply", StringComparison.Ordinal) && m.Name.EndsWith("s", StringComparison.Ordinal) && m.ReturnType == typeof(bool))
                    Patch(h, m, null, nameof(ValPost));
            Debug.Log("[rsf-tap] fill tap armed");
        }

        private static void Patch(Harmony h, System.Reflection.MethodInfo m, string pre, string post)
        {
            if (m == null) { Debug.LogWarning($"[rsf-tap] fill site missing ({pre ?? post})"); return; }
            h.Patch(m, prefix: pre == null ? null : new HarmonyMethod(typeof(FillTap), pre), postfix: post == null ? null : new HarmonyMethod(typeof(FillTap), post));
        }

        private static bool On => _out != null && _inSub > 0 && Thread.CurrentThread.ManagedThreadId == _main && DetClock.StartFrame >= 0;
        private static bool InTry => On && _inSample > 0 && _nested == 0;

        private static string B(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString(CultureInfo.InvariantCulture);

        private static void Line(string s)
        {
            _out.Write(s);
            _out.Write('\n');
        }

        private static void SubPre(DensitySpawnPopulation __instance, int numToFill, bool initialSpawn)
        {
            _inSub++;
            if (!On) return;
            Line(new StringBuilder(128).Append("{\"ev\":\"sub\",\"f\":").Append(Time.frameCount - DetClock.StartFrame)
                .Append(",\"pop\":\"").Append(__instance.name).Append("\",\"n\":").Append(numToFill)
                .Append(",\"init\":").Append(initialSpawn ? "true" : "false").Append('}').ToString());
        }

        private static void SubPost() => _inSub--;

        private static void SamplePre()
        {
            if (!On) return;
            _inSample++;
            Line("{\"ev\":\"smp\",\"s\":" + RandTap.Ints(Random.state) + "}");
        }

        private static void SamplePost(bool __result)
        {
            if (!On || _inSample == 0) return;
            FlushTry();
            _inSample--;
            Line("{\"ev\":\"smp_end\",\"ok\":" + (__result ? "true" : "false") + "}");
        }

        private static void FlushTry()
        {
            if (_try == null) return;
            Line(_try.Append('}').ToString());
            _try = null;
        }

        /// Each try's first query: the height at its drawn (x, z) opens its row.
        private static void HeightPost(Vector3 worldPos, float __result)
        {
            if (!InTry) return;
            FlushTry();
            _try = new StringBuilder(256).Append("{\"ev\":\"try\",\"x\":").Append(B(worldPos.x)).Append(",\"z\":").Append(B(worldPos.z)).Append(",\"h\":").Append(B(__result));
        }

        /// Queries made inside GetFactor are not the try's own.
        private static void NestPre() => _nested++;

        private static void FactorPost(float __result)
        {
            _nested--;
            if (InTry) _try?.Append(",\"fac\":").Append(B(__result));
            else if (On && _inSample == 0 && _nested == 0) Line("{\"ev\":\"fr\",\"fac\":" + B(__result) + "}");
        }

        private static void CastPost(bool __result, ref RaycastHit hitInfo)
        {
            if (!InTry || _try == null) return;
            if (!__result)
            {
                _try.Append(",\"cast\":null");
                return;
            }
            var ent = hitInfo.GetEntity();
            _try.Append(",\"cast\":{\"y\":").Append(B(hitInfo.point.y)).Append(",\"layer\":").Append(hitInfo.transform.gameObject.layer)
                .Append(",\"path\":\"").Append(PathOf(hitInfo.collider.transform, ent)).Append("\",\"ent\":")
                .Append(ent?.net != null ? ent.net.ID.Value.ToString(CultureInfo.InvariantCulture) : "null")
                .Append(",\"prefab\":").Append(ent != null ? ent.prefabID.ToString(CultureInfo.InvariantCulture) : "null").Append('}');
        }

        /// The collider's GameObject path below its entity (the library's part path), else from the scene root.
        private static string PathOf(Transform t, BaseEntity ent)
        {
            var root = ent != null ? ent.transform : null;
            var sb = new StringBuilder();
            for (var c = t; c != null && c != root; c = c.parent)
                sb.Insert(0, sb.Length == 0 ? c.name : c.name + "/");
            return sb.ToString().Replace("\\", "\\\\").Replace("\"", "\\\"");
        }

        private static void SpherePost(bool __result)
        {
            if (InTry) _try?.Append(",\"sphere\":").Append(__result ? "true" : "false");
        }

        private static void NpcPost(bool __result)
        {
            if (On) Line("{\"ev\":\"npc\",\"r\":" + (__result ? "true" : "false") + "}");
        }

        private static void ShorePost(float __result)
        {
            if (On) Line("{\"ev\":\"shore\",\"d\":" + B(__result) + "}");
        }

        private static void MonumentPost(MonumentInfo __result)
        {
            if (On) Line("{\"ev\":\"monument\",\"r\":" + (__result != null ? "true" : "false") + "}");
        }

        private static void TakePost(bool __result, ref Prefab<Spawnable> result)
        {
            if (On) Line("{\"ev\":\"take\",\"ok\":" + (__result ? "true" : "false") + ",\"prefab\":" + (result != null ? result.ID.ToString(CultureInfo.InvariantCulture) : "null") + "}");
        }

        private static void ValPost(bool __result, System.Reflection.MethodBase __originalMethod, object[] __args)
        {
            if (!On || _inSample != 0 || !(__args[0] is Vector3 pos)) return;
            Line("{\"ev\":\"val\",\"k\":\"" + __originalMethod.Name + "\",\"ok\":" + (__result ? "true" : "false") + ",\"x\":" + B(pos.x) + ",\"y\":" + B(pos.y) + ",\"z\":" + B(pos.z) + "}");
        }

        private static void CountPost(int __result)
        {
            if (On && _inSample == 0) Line("{\"ev\":\"count\",\"n\":" + __result + "}");
        }

        private static void SpawnPost(SpawnPopulationBase.Status __result)
        {
            if (On) Line("{\"ev\":\"spawn\",\"status\":\"" + __result + "\"}");
        }

        public static void Close()
        {
            _out?.Flush();
            _out?.Dispose();
            _out = null;
        }
    }
}
