using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using HarmonyLib;
using UnityEngine;
using Rsf.Truth;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_BODYSTEPS=&lt;net id,…&gt;: those entities' PhysX bodies into bodysteps.jsonl (floats as f32 bits in hex).
    /// `spawn`: the transform as BaseNetworkable.Spawn returns. `body`: at the body's first FixedUpdate, its Rigidbody
    /// settings, its colliders (type, layer, material, trigger) and its PhysX shapes (PxShapes.Record words). `step`: at
    /// every FixedUpdate, before the scripts and the step, the transform and `core`, the 0x100 bytes of the actor's
    /// Sc::BodyCore (offsets in ProbePx), read from memory: no Rigidbody getter runs per step, since one may sync transforms.
    /// </summary>
    internal static class BodyStepTap
    {
        private const int Core = 0x80, CoreBytes = 0x100;
        private static HashSet<ulong> _ids;
        private static readonly SortedDictionary<ulong, (BaseEntity e, Rigidbody rb, long actor)> Live = new SortedDictionary<ulong, (BaseEntity, Rigidbody, long)>();
        private static StreamWriter _out;

        public static void Arm(Harmony harmony, string dir)
        {
            var spec = Environment.GetEnvironmentVariable("RSF_TAP_BODYSTEPS");
            if (string.IsNullOrEmpty(spec)) return;
            _ids = new HashSet<ulong>(spec.Split(',').Select(s => ulong.Parse(s, CultureInfo.InvariantCulture)));
            _out = new StreamWriter(Path.Combine(dir, "bodysteps.jsonl")) { AutoFlush = true };
            harmony.Patch(AccessTools.Method(typeof(BaseNetworkable), nameof(BaseNetworkable.Spawn)), postfix: new HarmonyMethod(typeof(BodyStepTap), nameof(SpawnPostfix)));
            harmony.Patch(AccessTools.Method(typeof(ServerMgr), "FixedUpdate"), prefix: new HarmonyMethod(typeof(BodyStepTap), nameof(StepPrefix)));
            Debug.Log($"[rsf-tap] bodysteps: {_ids.Count} ids");
        }

        private static void SpawnPostfix(BaseNetworkable __instance)
        {
            if (__instance?.net == null || !_ids.Contains(__instance.net.ID.Value) || !(__instance is BaseEntity e)) return;
            var rb = e.GetComponent<Rigidbody>();
            _out.WriteLine(Head("spawn", e).Append(Transform(e)).Append(",\"rb\":").Append(rb == null ? "false" : "true").Append('}'));
            if (rb != null) Live[e.net.ID.Value] = (e, rb, 0);
        }

        private static void StepPrefix()
        {
            foreach (var id in Live.Keys.ToArray())
            {
                var (e, rb, actor) = Live[id];
                if (e == null || e.IsDestroyed || rb == null) { Live.Remove(id); continue; }
                try
                {
                    if (actor == 0)
                    {
                        actor = PxIds.Actor(rb);
                        Live[id] = (e, rb, actor);
                        _out.WriteLine(Body(e, rb, actor));
                    }
                    var core = actor == 0 ? null : PxIds.Bytes(actor + Core, CoreBytes);
                    _out.WriteLine(Head("step", e).Append(Transform(e)).Append(",\"core\":\"")
                        .Append(core == null ? "" : BitConverter.ToString(core).Replace("-", "").ToLowerInvariant()).Append("\"}"));
                }
                catch (Exception ex) { Debug.LogError("[rsf-tap] bodysteps " + id + ": " + ex); Live.Remove(id); }
            }
        }

        private static StringBuilder Body(BaseEntity e, Rigidbody rb, long actor)
        {
            var sb = Head("body", e).Append(",\"rid\":").Append(actor == 0 ? -1 : PxIds.Rid(rb)).Append(",\"mass\":").Append(F(rb.mass))
                .Append(",\"tensor\":").Append(F(rb.inertiaTensor.x, rb.inertiaTensor.y, rb.inertiaTensor.z))
                .Append(",\"tensor_q\":").Append(Q(rb.inertiaTensorRotation)).Append(",\"com\":").Append(V(rb.centerOfMass))
                .Append(",\"damping\":").Append(F(rb.linearDamping, rb.angularDamping)).Append(",\"sleep\":").Append(F(rb.sleepThreshold))
                .Append(",\"max_w\":").Append(F(rb.maxAngularVelocity)).Append(",\"max_depen\":").Append(F(rb.maxDepenetrationVelocity))
                .Append($",\"iters\":[{rb.solverIterations},{rb.solverVelocityIterations}],\"constraints\":{(int)rb.constraints},\"ccd\":{(int)rb.collisionDetectionMode}")
                .Append($",\"interp\":{(int)rb.interpolation},\"gravity\":{B(rb.useGravity)},\"kinematic\":{B(rb.isKinematic)},\"auto_sync\":{B(Physics.autoSyncTransforms)},\"cols\":[");
            var first = true;
            foreach (var c in rb.GetComponentsInChildren<Collider>(true))
            {
                var m = c.sharedMaterial;
                sb.Append(first ? "" : ",").Append($"{{\"t\":\"{c.GetType().Name}\",\"path\":\"{c.name}\",\"layer\":{c.gameObject.layer},\"on\":{B(c.enabled && c.gameObject.activeInHierarchy)},\"trigger\":{B(c.isTrigger)},\"offset\":")
                    .Append(F(c.contactOffset)).Append(",\"p\":").Append(V(c.transform.localPosition)).Append(",\"q\":").Append(Q(c.transform.localRotation)).Append(",\"s\":").Append(V(c.transform.lossyScale));
                if (m != null) sb.Append($",\"mat\":\"{m.name}\",\"combine\":[{(int)m.frictionCombine},{(int)m.bounceCombine}],\"friction\":").Append(F(m.staticFriction, m.dynamicFriction, m.bounciness));
                sb.Append('}');
                first = false;
            }
            sb.Append("],\"shapes\":[");
            if (actor != 0) sb.Append(string.Join(",", PxShapes.List(actor).Select(s => F(PxShapes.Record(s)))));
            sb.Append("],\"near\":[").Append(string.Join(",", Physics.OverlapSphere(e.transform.position, 1f, -1, QueryTriggerInteraction.Ignore)
                .Where(c => c.attachedRigidbody == null).Select(Near)));
            return sb.Append("]}");
        }

        /// A static collider beside the body: its transform, its actor's global pose (q, p) and shape words.
        private static string Near(Collider c)
        {
            var path = c.name;
            for (var t = c.transform.parent; t != null; t = t.parent) path = t.name + "/" + path;
            var sim = PxIds.Find(c, "col");
            var core = sim == 0 ? 0 : PxIds.P(sim + PxIds.O[5]);
            var pose = core == 0 ? new float[0] : Enumerable.Range(0, 7).Select(i => BitConverter.Int32BitsToSingle((int)PxIds.U(core + 16 + 4 * i))).ToArray();
            var shapes = core == 0 ? "" : string.Join(",", PxShapes.List(core - PxIds.O[1]).Select(s => F(PxShapes.Record(s).Take(17).ToArray())));
            return $"{{\"t\":\"{c.GetType().Name}\",\"path\":\"{path}\",\"layer\":{c.gameObject.layer},\"p\":{V(c.transform.position)},\"q\":{Q(c.transform.rotation)},\"s\":{V(c.transform.lossyScale)},\"pose\":{F(pose)},\"shapes\":[{shapes}]}}";
        }

        private static StringBuilder Head(string kind, BaseEntity e) => new StringBuilder(1024)
            .Append($"{{\"k\":\"{kind}\",\"f\":{DetClock.FrameCount()},\"tt\":").Append(F(Time.time)).Append(",\"ft\":").Append(F(Time.fixedTime))
            .Append(",\"id\":").Append(e.net.ID.Value.ToString(CultureInfo.InvariantCulture)).Append(",\"name\":\"").Append(e.ShortPrefabName).Append('"');

        private static string Transform(BaseEntity e) => ",\"p\":" + V(e.transform.position) + ",\"q\":" + Q(e.transform.rotation);

        private static string B(bool b) => b ? "true" : "false";
        private static string V(Vector3 v) => F(v.x, v.y, v.z);
        private static string Q(Quaternion q) => F(q.x, q.y, q.z, q.w);
        private static string F(params float[] f) => "[" + string.Join(",", f.Select(x => "\"" + BitConverter.SingleToInt32Bits(x).ToString("x8") + "\"")) + "]";
    }
}
