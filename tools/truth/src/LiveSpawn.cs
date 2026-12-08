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
    /// as entity.spawn), `wait <seconds>`, `track <steps>` (the last spawn). Writes `spawn` (time,
    /// fixedTime, frame), per fixed step `pre` (first FixedUpdate) and `post` (after the physics step)
    /// with pose, velocities, sleeping, kinematic and Buoyancy state, and a `w` line for every
    /// Rigidbody/Transform write on a spawned body (method, args, three callers).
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
        private Rigidbody _tracked;
        private Buoyancy _buoyancy;
        private BaseEntity _last;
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
                else if (t[0] == "track") { Track(int.Parse(t[1])); return; }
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
            _last = e;
        }

        private void Track(int steps)
        {
            _tracked = _last.GetComponent<Rigidbody>();
            _buoyancy = _last.GetComponentInChildren<Buoyancy>();
            Line("track");
            StartCoroutine(Post(steps));
        }

        private void FixedUpdate()
        {
            if (_tracked != null) Line("pre");
        }

        private IEnumerator Post(int steps)
        {
            var wait = new WaitForFixedUpdate();
            for (int k = 1; k <= steps && _tracked != null; k++)
            {
                yield return wait;
                Line("post " + k);
            }
            Finish();
        }

        private void Line(string tag)
        {
            var rb = _tracked;
            Sb.Append(tag).Append(' ').Append(Stamp()).Append(' ').Append(V(rb.position)).Append(' ').Append(Q(rb.rotation))
              .Append(' ').Append(V(rb.linearVelocity)).Append(' ').Append(V(rb.angularVelocity))
              .Append(" sleep ").Append(rb.IsSleeping() ? 1 : 0).Append(" kin ").Append(rb.isKinematic ? 1 : 0);
            if (_buoyancy != null)
                Sb.Append(" buoy ").Append(_buoyancy.enabled ? 1 : 0).Append(' ').Append(_buoyancy.BuoyancyPriority).Append(' ').Append(_buoyancy.submergedFraction.ToString("R", CultureInfo.InvariantCulture));
            Sb.Append('\n');
        }

        private void Finish()
        {
            Watched.Clear();
            var output = Environment.GetEnvironmentVariable("RSF_LIVE_OUT");
            File.WriteAllText(output, Sb.ToString());
            File.WriteAllText(output + ".done", "1");
            Debug.Log("[rsf-truth] live spawn oracle done");
            _tracked = null;
        }

        private static string Stamp() =>
            string.Format(CultureInfo.InvariantCulture, "t {0:R} ft {1:R} f {2} infixed {3}", Time.time, Time.fixedTime, Time.frameCount, Time.inFixedTimeStep ? 1 : 0);

        private static float F(string w) => DropPile.F(w);
        private static string V(Vector3 v) => string.Format(CultureInfo.InvariantCulture, "{0:R},{1:R},{2:R}", v.x, v.y, v.z);
        private static string Q(Quaternion q) => string.Format(CultureInfo.InvariantCulture, "{0:R},{1:R},{2:R},{3:R}", q.x, q.y, q.z, q.w);
    }
}
