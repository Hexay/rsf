using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// craneposes.json (research/physics/query-order.md § worlditem-spoil): each MagnetCrane prefab spawned at
    /// the origin, its Animator evaluated (<c>MagnetCrane.UpdateAnimator(0)</c> + <c>Animator.Update(0)</c>)
    /// at the default arm state and a grid of (Arm_01, Arm_02, Yaw) values. Per non-trigger collider:
    /// DoorPoseDump's record (path, bake key, layer, shape) and, per state, enabled + local TRS chain.
    /// <c>spawn</c> is the chain as Spawn left it, before any evaluation.
    /// </summary>
    internal static class CranePoseDump
    {
        private const BindingFlags Inst = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;
        private static readonly float[] Arms = { -1f, 0f, 1f };
        private static readonly float[] Yaws = { 0f, 0.5f, 1f };

        public static void CranePoses(Out o)
        {
            var origin = new Vector3(0f, TerrainMeta.HeightMap != null ? TerrainMeta.HeightMap.GetHeight(Vector3.zero) : 0f, 0f);
            var prefabs = new List<object>();
            var failed = Out.Obj();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null || go.GetComponent<MagnetCrane>() == null) continue;
                MagnetCrane m = null;
                try
                {
                    m = GameManager.server.CreateEntity(e.Key, origin, Quaternion.identity) as MagnetCrane;
                    if (m == null) { failed[e.Key] = "not a MagnetCrane entity"; continue; }
                    m.Spawn();
                    var rec = Prefab(e.Key, m);
                    m.Kill();
                    m = GameManager.server.CreateEntity(e.Key, origin, Quaternion.identity) as MagnetCrane;
                    m.Spawn();
                    rec["trajectory"] = Trajectory(m);
                    prefabs.Add(rec);
                }
                catch (Exception ex) { failed[e.Key] = ex.GetType().Name + ": " + ex.Message; }
                finally { if (m != null && !m.IsDestroyed) m.Kill(); }
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            tree["failed"] = failed;
            tree["arms"] = Arms;
            tree["yaws"] = Yaws;
            o.Write("craneposes.json", tree, prefabs.Count);
        }

        private static SortedDictionary<string, object> Prefab(string path, MagnetCrane m)
        {
            var colliders = m.GetComponentsInChildren<Collider>(true).Where(c => !c.isTrigger).ToList();
            var recs = colliders.Select(c => DoorPoseDump.Collider(m.transform, c)).ToList();
            for (var i = 0; i < colliders.Count; i++) recs[i]["spawn"] = DoorPoseDump.Chain(m.transform, colliders[i].transform);
            var fields = new[] { "extensionArmState", "raiseArmState", "yawState" }.Select(n => typeof(MagnetCrane).GetField(n, Inst)).ToArray();
            var defaults = fields.Select(f => (float)f.GetValue(m)).ToArray();
            // reflection: Animator lives in UnityEngine.AnimationModule, which the mod doesn't reference
            var anim = typeof(MagnetCrane).GetField("animator")?.GetValue(m);
            var update = anim?.GetType().GetMethod("Update", new[] { typeof(float) });
            var animType = anim?.GetType();
            var inTransition = animType?.GetMethod("IsInTransition", new[] { typeof(int) });
            var layerCount = animType?.GetProperty("layerCount");
            var convergence = Out.Obj();
            // MagnetCrane.FixedUpdate's order: UpdateAnimator(fixedDeltaTime), then the Fixed-mode Animator step.
            // Each state runs MaxSteps steps from the previous state's pose; a collider's `lastChange` = the last step
            // its chain differs from the step before (constant from lastChange + 1 to MaxSteps), `changes` = how many.
            void Pose(string name, float[] s)
            {
                for (var k = 0; k < 3; k++) fields[k].SetValue(m, s[k]);
                var dt = Time.fixedDeltaTime;
                var prev = colliders.Select(x => Signature(m.transform, x)).ToArray();
                var last = new int[colliders.Count];
                var changes = new int[colliders.Count];
                int lastChange = 0, transitions = 0;
                for (var n = 1; n <= MaxSteps; n++)
                {
                    m.UpdateAnimator(dt);
                    update?.Invoke(anim, new object[] { dt });
                    for (var l = 0; l < (int)(layerCount?.GetValue(anim) ?? 0); l++)
                        if ((bool)inTransition.Invoke(anim, new object[] { l })) transitions++;
                    for (var i = 0; i < colliders.Count; i++)
                    {
                        var sig = Signature(m.transform, colliders[i]);
                        if (sig == prev[i]) continue;
                        last[i] = lastChange = n;
                        changes[i]++;
                        prev[i] = sig;
                    }
                }
                var c = Out.Obj();
                c["lastChange"] = lastChange;
                c["steps"] = MaxSteps;
                c["transitionSteps"] = transitions;
                convergence[name] = c;
                for (var i = 0; i < colliders.Count; i++)
                {
                    var st = Out.Obj();
                    st["enabled"] = colliders[i].enabled && colliders[i].gameObject.activeInHierarchy;
                    st["chain"] = DoorPoseDump.Chain(m.transform, colliders[i].transform);
                    st["lastChange"] = last[i];
                    st["changes"] = changes[i];
                    ((SortedDictionary<string, object>)recs[i]["states"])[name] = st;
                }
            }
            Pose("default", defaults);
            foreach (var a1 in Arms)
            foreach (var a2 in Arms)
            foreach (var y in Yaws)
                Pose(FormattableString.Invariant($"{a1:R},{a2:R},{y:R}"), new[] { a1, a2, y });
            Pose("default.again", defaults);
            var rec = Out.Obj();
            rec["fixedDeltaTime"] = Time.fixedDeltaTime;
            rec["updateMode"] = animType?.GetProperty("updateMode")?.GetValue(anim)?.ToString();
            rec["layerCount"] = layerCount?.GetValue(anim);
            rec["convergence"] = convergence;
            rec["path"] = path;
            rec["prefabID"] = m.prefabID;
            rec["defaults"] = defaults;
            rec["hasAnimator"] = anim is UnityEngine.Object a && a != null;
            rec["colliders"] = recs.Cast<object>().ToList();
            return rec;
        }

        private const int MaxSteps = 600;
        private const int TrajectorySteps = 128;

        /// <summary>
        /// A fresh crane's vanilla ticks (no driver, synced state as the tick leaves it): per fixed step n since
        /// spawn, VehicleFixedUpdate (its <c>yawState %= 1f</c>, UpdateAnimator) then the Fixed-mode Animator step.
        /// Per collider: its chain at step 0 and at every step it changed (`[step, chain]`); per step the state.
        /// </summary>
        private static SortedDictionary<string, object> Trajectory(MagnetCrane m)
        {
            var colliders = m.GetComponentsInChildren<Collider>(true).Where(c => !c.isTrigger).ToList();
            var fields = new[] { "extensionArmState", "raiseArmState", "yawState" }.Select(n => typeof(MagnetCrane).GetField(n, Inst)).ToArray();
            var anim = typeof(MagnetCrane).GetField("animator")?.GetValue(m);
            var update = anim?.GetType().GetMethod("Update", new[] { typeof(float) });
            var dt = Time.fixedDeltaTime;
            var prev = colliders.Select(c => Signature(m.transform, c)).ToArray();
            var steps = colliders.Select(c => new List<object> { new List<object> { 0, DoorPoseDump.Chain(m.transform, c.transform) } }).ToArray();
            var states = new List<object> { fields.Select(f => (float)f.GetValue(m)).ToArray() };
            for (var n = 1; n <= TrajectorySteps; n++)
            {
                m.VehicleFixedUpdate();
                update?.Invoke(anim, new object[] { dt });
                states.Add(fields.Select(f => (float)f.GetValue(m)).ToArray());
                for (var i = 0; i < colliders.Count; i++)
                {
                    var sig = Signature(m.transform, colliders[i]);
                    if (sig == prev[i]) continue;
                    prev[i] = sig;
                    steps[i].Add(new List<object> { n, DoorPoseDump.Chain(m.transform, colliders[i].transform) });
                }
            }
            var t = Out.Obj();
            t["fixedDeltaTime"] = dt;
            t["steps"] = TrajectorySteps;
            t["states"] = states;
            t["colliders"] = colliders.Select((c, i) =>
            {
                var r = Out.Obj();
                r["path"] = DoorPoseDump.PathOf(m.transform, c.transform);
                r["ordinal"] = Array.IndexOf(c.GetComponents<Collider>(), c);
                r["changes"] = steps[i];
                return (object)r;
            }).ToList();
            return t;
        }

        /// <summary>A collider's local chain as exact float bits.</summary>
        private static string Signature(Transform root, Collider c)
        {
            var sb = new System.Text.StringBuilder();
            for (var t = c.transform; t != null && t != root; t = t.parent)
                {
                    var p = t.localPosition;
                    var q = t.localRotation;
                    sb.Append(BitConverter.SingleToInt32Bits(p.x)).Append(',').Append(BitConverter.SingleToInt32Bits(p.y)).Append(',')
                        .Append(BitConverter.SingleToInt32Bits(p.z)).Append(',').Append(BitConverter.SingleToInt32Bits(q.x)).Append(',')
                        .Append(BitConverter.SingleToInt32Bits(q.y)).Append(',').Append(BitConverter.SingleToInt32Bits(q.z)).Append(',')
                        .Append(BitConverter.SingleToInt32Bits(q.w)).Append(';');
                }
            return sb.ToString();
        }
    }
}
