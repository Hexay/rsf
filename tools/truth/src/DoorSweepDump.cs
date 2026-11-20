using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// doorsweeps.json (docs/physics/PHYSICS.md § Door sweeps): each Door prefab's animator run live
    /// through each swing, as a flag change leaves it to Unity's frames: snapped to the start state
    /// (DoorPoseDump.Snap), the flags set and <c>UpdateAnimationParameters(init: false)</c> (the Open
    /// bool, no snap), then <c>Animator.Update(dt)</c> per sample. Sweeps: open (closed → open), close
    /// (open → closed), reverse (closed → open with Reserved1). Per non-trigger collider whose chain
    /// moves: DoorPoseDump's record with states <c>&lt;sweep&gt;@&lt;k&gt;</c> = the chain at t = k·dt,
    /// from k = 0 (the start pose) until it rests at the end snap's chain, stops changing for
    /// <c>StillSamples</c>, or reaches <c>MaxSamples</c>.
    /// </summary>
    internal static class DoorSweepDump
    {
        private const BindingFlags Inst = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;
        private const float Dt = 1f / 30f;
        // 21 s: the longest clip (NMS_hatch, 19.3 s) with margin
        private const int MaxSamples = 630;
        // 3 s: small_ramp's close holds still 2.2 s before it moves
        private const int StillSamples = 90;

        public static void DoorSweeps(Out o)
        {
            var origin = new Vector3(0f, TerrainMeta.HeightMap != null ? TerrainMeta.HeightMap.GetHeight(Vector3.zero) : 0f, 0f);
            var snap = typeof(AnimatedBuildingBlock).GetMethod("UpdateAnimationParameters", Inst);
            var prefabs = new List<object>();
            var failed = Out.Obj();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null || go.GetComponent<Door>() == null) continue;
                Door d = null;
                try
                {
                    d = GameManager.server.CreateEntity(e.Key, origin, Quaternion.identity) as Door;
                    if (d == null) { failed[e.Key] = "not a Door entity"; continue; }
                    d.Spawn();
                    var rec = Prefab(e.Key, d, snap);
                    if (rec == null) failed[e.Key] = "no animator";
                    else prefabs.Add(rec);
                }
                catch (Exception ex) { failed[e.Key] = ex.GetType().Name + ": " + ex.Message; }
                finally { if (d != null && !d.IsDestroyed) d.Kill(); }
            }
            var tree = Out.Obj();
            tree["dt"] = Dt;
            tree["prefabs"] = prefabs;
            tree["failed"] = failed;
            o.Write("doorsweeps.json", tree, prefabs.Count);
        }

        private static SortedDictionary<string, object> Prefab(string path, Door d, MethodInfo snap)
        {
            // reflection: Animator lives in UnityEngine.AnimationModule, which the mod doesn't reference
            var anim = d.model != null ? d.model.GetType().GetField("animator")?.GetValue(d.model) : null;
            var update = anim?.GetType().GetMethod("Update", new[] { typeof(float) });
            if (update == null) return null;
            var colliders = d.GetComponentsInChildren<Collider>(true).Where(c => !c.isTrigger).ToList();
            var recs = colliders.Select(c => DoorPoseDump.Collider(d.transform, c)).ToList();
            var moved = new bool[colliders.Count];
            var sweeps = new List<(string, bool, bool, bool)> { ("open", false, true, false), ("close", true, false, false) };
            if (d.canReverseOpen) sweeps.Add(("reverse", false, true, true));
            var lengths = Out.Obj();
            foreach (var (name, from, to, reverse) in sweeps)
            {
                DoorPoseDump.Snap(d, snap, to, reverse);
                var end = colliders.Select(c => Pose(d.transform, c.transform)).ToList();
                DoorPoseDump.Snap(d, snap, from, false);
                d.SetFlagLocal(BaseEntity.Flags.Reserved1, reverse);
                d.SetFlagLocal(BaseEntity.Flags.Open, to);
                snap?.Invoke(d, new object[] { false });
                var k = 0;
                var still = 0;
                var prev = new float[colliders.Count][];
                for (; k < MaxSamples; k++)
                {
                    if (k > 0) update.Invoke(anim, new object[] { Dt });
                    var rest = true;
                    var same = k > 0;
                    for (var i = 0; i < colliders.Count; i++)
                    {
                        var s = Out.Obj();
                        s["enabled"] = colliders[i].enabled && colliders[i].gameObject.activeInHierarchy;
                        s["chain"] = DoorPoseDump.Chain(d.transform, colliders[i].transform);
                        ((SortedDictionary<string, object>)recs[i]["states"])[name + "@" + k] = s;
                        var at = Pose(d.transform, colliders[i].transform);
                        // bit-exact: swings pass through the end pose before settling (a blend into the rest state)
                        if (Bits(at) != Bits(end[i])) rest = false;
                        if (!Near(at, prev[i])) same = false;
                        prev[i] = at;
                        if (k > 0 && Bits(at) != Key0(recs[i], name)) moved[i] = true;
                    }
                    still = same ? still + 1 : 0;
                    if (k > 0 && (rest || still >= StillSamples)) break;
                }
                lengths[name] = Math.Min(k + 1, MaxSamples);
            }
            DoorPoseDump.Snap(d, snap, false, false);
            var rec = Out.Obj();
            rec["path"] = path;
            rec["prefabID"] = d.prefabID;
            rec["type"] = d.GetType().Name;
            rec["samples"] = lengths;
            rec["colliders"] = recs.Where((_, i) => moved[i]).Cast<object>().ToList();
            return rec;
        }

        /// <summary>The chain leaf-up, 7 floats (local position, rotation) per level.</summary>
        private static float[] Pose(Transform root, Transform t)
        {
            var v = new List<float>();
            for (var x = t; x != null && x != root; x = x.parent)
            {
                var p = x.localPosition;
                var q = x.localRotation;
                v.AddRange(new[] { p.x, p.y, p.z, q.x, q.y, q.z, q.w });
            }
            return v.ToArray();
        }

        /// <summary>Equal within 1e-6 per component: the still test (the arctic garage settles in denormal jitter).</summary>
        private static bool Near(float[] a, float[] b) =>
            b != null && a.Length == b.Length && a.Zip(b, (x, y) => Math.Abs(x - y)).All(e => e <= 1e-6f);

        /// <summary>A pose as exact float bits, for the moved test.</summary>
        private static string Bits(float[] v) =>
            string.Join("|", Enumerable.Range(0, v.Length / 7).Select(j =>
                string.Join(",", v.Skip(j * 7).Take(7).Select(f => BitConverter.SingleToInt32Bits(f).ToString()))));

        /// <summary>The sweep's k = 0 chain as recorded (the start pose), keyed like <see cref="Bits"/>.</summary>
        private static string Key0(SortedDictionary<string, object> rec, string sweep)
        {
            var s = (SortedDictionary<string, object>)((SortedDictionary<string, object>)rec["states"])[sweep + "@0"];
            var chain = (List<object>)s["chain"];
            var parts = new List<string>();
            for (var j = chain.Count - 1; j >= 0; j--)
            {
                var n = (SortedDictionary<string, object>)chain[j];
                var p = (float[])n["p"];
                var r = (float[])n["r"];
                parts.Add(string.Join(",", new[] { p[0], p[1], p[2], r[0], r[1], r[2], r[3] }.Select(f => BitConverter.SingleToInt32Bits(f).ToString())));
            }
            return string.Join("|", parts);
        }
    }
}
