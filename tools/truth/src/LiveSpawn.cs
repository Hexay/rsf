using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using HarmonyLib;
using UnityEngine;
using Debug = UnityEngine.Debug;

namespace Rsf.Truth
{
    /// <summary>
    /// Live spawn oracle (RSF_LIVE_IN script, RSF_LIVE_OUT answers): replays console spawns under the
    /// server's normal frame loop, unlike DropOracle's Script-mode Simulate. Script lines, run in order
    /// from ServerMgr.Update: `spawn <prefab, '|' = space> px py pz qx qy qz qw` (CreateEntity + Spawn,
    /// as entity.spawn), `wait <seconds>`, `track <steps> [tag…]` (spawns by 1-based order; default the
    /// last). Writes `spawn` (time, fixedTime, frame), per fixed step and tracked body `pre <tag>` (first
    /// FixedUpdate) and `post <tag> <k>` (after the physics step) with pose, velocities, sleeping,
    /// kinematic and Buoyancy state, `wp <tag> <i>` per buoyancy point before the step (its world
    /// position; WaterLevel.GetWaterInfo surface/depth with waves+volumes and without volumes;
    /// TerrainMeta water map and height map; `off` = BuoyancyPoint.randomOffset bits), and a `w` line for every Rigidbody/Transform write on
    /// a spawned body (method, args, three callers).
    /// </summary>
    [DefaultExecutionOrder(-32000)]
    internal sealed class LiveSpawn : MonoBehaviour
    {
        public static bool Armed => !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("RSF_LIVE_IN"));

        private static readonly StringBuilder Sb = new StringBuilder();
        private static readonly Dictionary<UnityEngine.Object, int> Watched = new Dictionary<UnityEngine.Object, int>();
        private static readonly string[] RbMethods =
        {
            "set_linearVelocity", "set_angularVelocity", "set_position", "set_rotation", "MovePosition", "MoveRotation",
            "AddForce", "AddForceAtPosition", "AddTorque", "AddRelativeForce", "AddRelativeTorque", "Sleep", "WakeUp",
            "set_isKinematic", "set_centerOfMass", "set_linearDamping", "set_angularDamping", "set_detectCollisions",
        };
        private static readonly string[] TfMethods = { "set_position", "set_rotation", "SetPositionAndRotation", "set_localPosition", "set_localRotation" };

        private Queue<string[]> _script;
        private float _until;
        private readonly List<(int Tag, BaseEntity E, Rigidbody Rb, Buoyancy B)> _tracked = new List<(int, BaseEntity, Rigidbody, Buoyancy)>();
        private readonly List<BaseEntity> _spawnedList = new List<BaseEntity>();
        private int _spawned;

        public static void Arm(Harmony h)
        {
            var prefix = new HarmonyMethod(typeof(LiveSpawn), nameof(WritePrefix));
            void PatchAll(Type t, string[] names)
            {
                foreach (var m in AccessTools.GetDeclaredMethods(t).Where(m => names.Contains(m.Name)))
                {
                    try { h.Patch(m, prefix: prefix); }
                    catch (Exception ex) { Sb.Append("unpatched ").Append(t.Name).Append('.').Append(m.Name).Append(' ').Append(ex.GetType().Name).Append('\n'); }
                }
            }
            PatchAll(typeof(Rigidbody), RbMethods);
            PatchAll(typeof(Transform), TfMethods);
        }

        public static void Run()
        {
            var go = new GameObject("rsf-live");
            DontDestroyOnLoad(go);
            var me = go.AddComponent<LiveSpawn>();
            me._script = new Queue<string[]>(File.ReadAllLines(Environment.GetEnvironmentVariable("RSF_LIVE_IN"))
                .Where(l => l.Trim().Length > 0 && !l.StartsWith("#"))
                .Select(l => l.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries)));
        }

        private static void WritePrefix(MethodBase __originalMethod, object __instance, object[] __args)
        {
            if (Watched.Count == 0 || !(__instance is UnityEngine.Object o) || !Watched.TryGetValue(o, out var tag)) return;
            Sb.Append("w ").Append(tag).Append(' ').Append(Stamp()).Append(' ').Append(__originalMethod.DeclaringType?.Name)
              .Append('.').Append(__originalMethod.Name).Append(" [").Append(string.Join(";", __args.Select(a => a is Vector3 v ? V(v) : a is Quaternion q ? Q(q) : Convert.ToString(a, CultureInfo.InvariantCulture)))).Append("] <");
            var frames = new StackTrace(2, false).GetFrames() ?? new StackFrame[0];
            Sb.Append(string.Join(" < ", frames.Take(3).Select(f => f.GetMethod()).Where(m => m != null).Select(m => m.DeclaringType?.Name + "." + m.Name))).Append('\n');
        }

        private void Update()
        {
            while (_script.Count > 0 && Time.time >= _until)
            {
                var t = _script.Dequeue();
                if (t[0] == "wait") _until = Time.time + F(t[1]);
                else if (t[0] == "spawn") Spawn(t);
                else if (t[0] == "track") { Track(int.Parse(t[1]), t.Skip(2).Select(int.Parse).DefaultIfEmpty(_spawned)); return; }
            }
        }

        private void Spawn(string[] t)
        {
            var pos = new Vector3(F(t[2]), F(t[3]), F(t[4]));
            var rot = new Quaternion(F(t[5]), F(t[6]), F(t[7]), F(t[8]));
            var e = GameManager.server.CreateEntity(t[1].Replace('|', ' '), pos, rot);
            int tag = ++_spawned;
            var rb = e.GetComponent<Rigidbody>();
            if (rb != null) Watched[rb] = tag;
            Watched[e.transform] = tag;
            Sb.Append("spawn ").Append(tag).Append(' ').Append(Stamp()).Append(' ').Append(e.PrefabName).Append(" rb ").Append(rb != null ? 1 : 0).Append('\n');
            e.Spawn();
            _spawnedList.Add(e);
        }

        private void Track(int steps, IEnumerable<int> tags)
        {
            foreach (var tag in tags)
            {
                var e = _spawnedList[tag - 1];
                _tracked.Add((tag, e, e.GetComponent<Rigidbody>(), e.GetComponentInChildren<Buoyancy>()));
            }
            foreach (var t in _tracked) Line("track " + t.Tag, t);
            StartCoroutine(Post(steps));
        }

        private void FixedUpdate()
        {
            foreach (var t in _tracked.Where(t => t.Rb != null))
            {
                Line("pre " + t.Tag, t);
                Points(t);
            }
        }

        private IEnumerator Post(int steps)
        {
            var wait = new WaitForFixedUpdate();
            for (int k = 1; k <= steps; k++)
            {
                yield return wait;
                foreach (var t in _tracked.Where(t => t.Rb != null)) Line("post " + t.Tag + " " + k, t);
            }
            Finish();
        }

        private static void Line(string tag, (int Tag, BaseEntity E, Rigidbody Rb, Buoyancy B) t)
        {
            var rb = t.Rb;
            Sb.Append(tag).Append(' ').Append(Stamp()).Append(' ').Append(V(rb.position)).Append(' ').Append(Q(rb.rotation))
              .Append(' ').Append(V(rb.linearVelocity)).Append(' ').Append(V(rb.angularVelocity))
              .Append(" sleep ").Append(rb.IsSleeping() ? 1 : 0).Append(" kin ").Append(rb.isKinematic ? 1 : 0);
            if (t.B != null)
                Sb.Append(" buoy ").Append(t.B.enabled ? 1 : 0).Append(' ').Append(t.B.BuoyancyPriority).Append(' ').Append(t.B.submergedFraction.ToString("R", CultureInfo.InvariantCulture));
            Sb.Append('\n');
        }

        private static void Points((int Tag, BaseEntity E, Rigidbody Rb, Buoyancy B) t)
        {
            if (t.B?.points == null) return;
            for (int i = 0; i < t.B.points.Length; i++)
            {
                var p = t.B.points[i].transform.position;
                var wv = WaterLevel.GetWaterInfo(p, waves: true, volumes: true, t.E);
                var wn = WaterLevel.GetWaterInfo(p, waves: true, volumes: false, t.E);
                Sb.Append("wp ").Append(t.Tag).Append(' ').Append(i).Append(' ').Append(V(p))
                  .Append(" vol ").Append(wv.isValid ? 1 : 0).Append(' ').Append(F(wv.surfaceLevel)).Append(' ').Append(F(wv.currentDepth))
                  .Append(" novol ").Append(wn.isValid ? 1 : 0).Append(' ').Append(F(wn.surfaceLevel)).Append(' ').Append(F(wn.currentDepth))
                  .Append(" watermap ").Append(TerrainMeta.WaterMap != null ? F(TerrainMeta.WaterMap.GetHeight(p)) : "-")
                  .Append(" height ").Append(F(TerrainMeta.HeightMap.GetHeight(p)))
                  .Append(" off ").Append(BitConverter.SingleToInt32Bits(t.B.points[i].randomOffset).ToString("x8")).Append('\n');
            }
        }

        private void Finish()
        {
            _tracked.Clear();
            Watched.Clear();
            var output = Environment.GetEnvironmentVariable("RSF_LIVE_OUT");
            File.WriteAllText(output, Sb.ToString());
            File.WriteAllText(output + ".done", "1");
            Debug.Log("[rsf-truth] live spawn oracle done");
        }

        private static string Stamp() =>
            string.Format(CultureInfo.InvariantCulture, "t {0:R} ft {1:R} f {2} infixed {3}", Time.time, Time.fixedTime, Time.frameCount, Time.inFixedTimeStep ? 1 : 0);

        private static float F(string w) => DropPile.F(w);
        private static string F(float f) => f.ToString("R", CultureInfo.InvariantCulture);
        private static string V(Vector3 v) => string.Format(CultureInfo.InvariantCulture, "{0:R},{1:R},{2:R}", v.x, v.y, v.z);
        private static string Q(Quaternion q) => string.Format(CultureInfo.InvariantCulture, "{0:R},{1:R},{2:R},{3:R}", q.x, q.y, q.z, q.w);
    }
}
