using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using HarmonyLib;
using Unity.Collections;
using UnityEngine;
using Rsf.Truth;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_BODYSTEPS=&lt;net id or type name,…&gt; (a type: its later spawns): those entities' PhysX bodies into bodysteps.jsonl (floats as f32 bits in hex).
    /// `spawn`: the transform as BaseNetworkable.Spawn returns. `body`: at the body's first FixedUpdate, its Rigidbody
    /// settings, its colliders (type, layer, material, trigger) and its PhysX shapes (PxShapes.Record words). `step`: at
    /// every FixedUpdate, before the scripts and the step, the transform and `core`, the 0x100 bytes of the actor's
    /// Sc::BodyCore (offsets in ProbePx), read from memory: no Rigidbody getter runs per step, since one may sync transforms.
    /// RSF_TAP_BODYSTEPS_SHAPES=1 adds the shapes' words and `anim` (Animated) to every `step`: an Animator moves a parachute's.
    /// `contact`: after the step, each of its contact pairs, both colliders (`providesContacts` only adds PhysX's reports).
    /// </summary>
    internal static class BodyStepTap
    {
        private const int Core = 0x80, CoreBytes = 0x100;
        private static HashSet<ulong> _ids;
        private static HashSet<string> _types;
        private static readonly SortedDictionary<ulong, (BaseEntity e, Rigidbody rb, long actor)> Live = new SortedDictionary<ulong, (BaseEntity, Rigidbody, long)>();
        private static readonly bool All = Environment.GetEnvironmentVariable("RSF_TAP_BODYSTEPS_ALL") == "1";
        private static readonly bool Shapes = Environment.GetEnvironmentVariable("RSF_TAP_BODYSTEPS_SHAPES") == "1";
        private static readonly float NearRadius = float.TryParse(Environment.GetEnvironmentVariable("RSF_TAP_BODYSTEPS_NEAR"), NumberStyles.Float, CultureInfo.InvariantCulture, out var r) ? r : 1f;
        private static readonly HashSet<int> Others = new HashSet<int>();
        private static StreamWriter _out;

        public static void Arm(Harmony harmony, string dir)
        {
            var spec = Environment.GetEnvironmentVariable("RSF_TAP_BODYSTEPS");
            if (string.IsNullOrEmpty(spec)) return;
            var names = spec.Split(',').ToLookup(s => ulong.TryParse(s, out _));
            _ids = new HashSet<ulong>(names[true].Select(s => ulong.Parse(s, CultureInfo.InvariantCulture)));
            _types = new HashSet<string>(names[false]);
            _out = new StreamWriter(Path.Combine(dir, "bodysteps.jsonl")) { AutoFlush = true };
            harmony.Patch(AccessTools.Method(typeof(BaseNetworkable), nameof(BaseNetworkable.Spawn)), postfix: new HarmonyMethod(typeof(BodyStepTap), nameof(SpawnPostfix)));
            harmony.Patch(AccessTools.Method(typeof(ServerMgr), "FixedUpdate"), prefix: new HarmonyMethod(typeof(BodyStepTap), nameof(StepPrefix)));
            Physics.ContactEvent += OnContact;
            Debug.Log($"[rsf-tap] bodysteps: {_ids.Count} ids, {_types.Count} types");
        }

        private static void SpawnPostfix(BaseNetworkable __instance)
        {
            if (__instance?.net == null || !(_ids.Contains(__instance.net.ID.Value) || _types.Contains(__instance.GetType().Name)) || !(__instance is BaseEntity e)) return;
            var rb = e.GetComponent<Rigidbody>();
            _out.WriteLine(Head("spawn", e).Append(Transform(e)).Append(",\"rb\":").Append(rb == null ? "false" : "true").Append('}'));
            if (rb != null) Live[e.net.ID.Value] = (e, rb, 0);
        }

        /// `awake`: every awake non-kinematic Rigidbody before the step (net id or -1, name, RigidSim ID); its contacts are then reported too.
        private static void Awake()
        {
            var rows = new List<string>();
            foreach (var rb in UnityEngine.Object.FindObjectsByType<Rigidbody>(FindObjectsSortMode.None))
            {
                if (rb.isKinematic || rb.IsSleeping()) continue;
                if (Others.Add(rb.GetInstanceID()))
                    foreach (var c in rb.GetComponentsInChildren<Collider>(true)) c.providesContacts = true;
                var net = rb.GetComponentInParent<BaseNetworkable>()?.net;
                rows.Add($"[{(net == null ? -1 : (long)net.ID.Value)},\"{rb.name.Split('/').Last()}\",{PxIds.Rid(rb)},{rb.GetInstanceID()}]");
            }
            _out.WriteLine($"{{\"k\":\"awake\",\"f\":{DetClock.FrameCount()},\"ft\":{F(Time.fixedTime)},\"id\":-1,\"bodies\":[{string.Join(",", rows)}]}}");
        }

        private static void StepPrefix()
        {
            if (All && Live.Count > 0) Awake();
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
                        foreach (var c in rb.GetComponentsInChildren<Collider>(true)) c.providesContacts = true;
                    }
                    var core = actor == 0 ? null : PxIds.Bytes(actor + Core, CoreBytes);
                    _out.WriteLine(Head("step", e).Append(Transform(e)).Append(",\"core\":\"")
                        .Append(core == null ? "" : BitConverter.ToString(core).Replace("-", "").ToLowerInvariant()).Append('"')
                        .Append(Shapes && actor != 0 ? ",\"shapes\":[" + string.Join(",", PxShapes.List(actor).Select(s => F(PxShapes.Record(s)))) + "]" : "")
                        .Append(Shapes ? Animated(e) : "").Append('}'));
                }
                catch (Exception ex) { Debug.LogError("[rsf-tap] bodysteps " + id + ": " + ex); Live.Remove(id); }
            }
        }

        /// `contact`: a named body's pair after the step: the other collider, then per point position, normal, separation, impulse.
        private static void OnContact(PhysicsScene scene, NativeArray<ContactPairHeader>.ReadOnly headers)
        {
            foreach (var h in headers)
                for (int i = 0; i < h.pairCount; i++)
                {
                    ref readonly var p = ref h.GetContactPair(i);
                    if (All) _out.WriteLine($"{{\"k\":\"pair\",\"ft\":{F(Time.fixedTime)},\"id\":-1,\"bodies\":[{h.bodyInstanceID},{h.otherBodyInstanceID}],\"points\":{p.contactCount}}}");
                    foreach (var kv in Live)
                    {
                        var body = kv.Value.rb;
                        if (body == null || (h.bodyInstanceID != body.GetInstanceID() && h.otherBodyInstanceID != body.GetInstanceID())) continue;
                        var first = h.bodyInstanceID == body.GetInstanceID();
                        var other = first ? p.otherCollider : p.collider;
                        var own = first ? p.collider : p.otherCollider;
                        var points = new List<string>();
                        for (int j = 0; j < p.contactCount; j++)
                        {
                            ref readonly var c = ref p.GetContactPoint(j);
                            points.Add(F(c.position.x, c.position.y, c.position.z, c.normal.x, c.normal.y, c.normal.z, c.separation, c.impulse.x, c.impulse.y, c.impulse.z));
                        }
                        _out.WriteLine(Head("contact", kv.Value.e).Append($",\"other\":\"{(other == null ? "" : other.name)}\",\"own\":{Side(own)},\"with\":{Side(other)},\"points\":[").Append(string.Join(",", points)).Append("]}"));
                    }
                }
        }

        /// One collider of a contact pair: type, path, layer, its entity's net id (-1: none), material (null: none).
        private static string Side(Collider c)
        {
            if (c == null) return "null";
            var net = c.GetComponentInParent<BaseNetworkable>()?.net;
            return $"{{\"t\":\"{c.GetType().Name}\",\"path\":\"{PathOf(c)}\",\"layer\":{c.gameObject.layer},\"id\":{(net == null ? -1 : (long)net.ID.Value)},\"mat\":{Material(c)}}}";
        }

        private static string PathOf(Collider c)
        {
            var path = c.name;
            for (var t = c.transform.parent; t != null; t = t.parent) path = t.name + "/" + path;
            return path;
        }

        private static string Material(Collider c)
        {
            var m = c.sharedMaterial;
            return m == null ? "null" : $"[{(int)m.frictionCombine},{(int)m.bounceCombine},{F(m.staticFriction, m.dynamicFriction, m.bounciness)}]";
        }

        /// `anim`: per Animator under the entity its update and culling mode, state, next state, both times, float parameters and
        /// the local transform of every solid collider's chain up to the entity.
        private static string Animated(BaseEntity e)
        {
            var rows = new List<string>();
            foreach (var a in e.GetComponentsInChildren<Animator>(true))
            {
                if (!a.isActiveAndEnabled || a.runtimeAnimatorController == null) continue;
                AnimatorStateInfo now = a.GetCurrentAnimatorStateInfo(0), next = a.GetNextAnimatorStateInfo(0);
                var floats = a.parameters.Where(p => p.type == AnimatorControllerParameterType.Float).Select(p => $"[\"{p.name}\",{F(a.GetFloat(p.nameHash))}]");
                var cols = a.GetComponentsInChildren<Collider>(true).Where(c => !c.isTrigger).Select(c => $"[\"{c.name}\",{Chain(e.transform, c.transform)}]");
                rows.Add($"{{\"mode\":[{(int)a.updateMode},{(int)a.cullingMode}],\"state\":[{now.fullPathHash},{next.fullPathHash}],\"time\":{F(now.normalizedTime, next.normalizedTime)},\"floats\":[{string.Join(",", floats)}],\"cols\":[{string.Join(",", cols)}]}}");
            }
            return rows.Count == 0 ? "" : ",\"anim\":[" + string.Join(",", rows) + "]";
        }

        private static string Chain(Transform root, Transform t)
        {
            var links = new List<string>();
            for (; t != null && t != root; t = t.parent) links.Add($"[{V(t.localPosition)},{Q(t.localRotation)},{V(t.localScale)}]");
            return "[" + string.Join(",", links) + "]";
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
            var near = Physics.OverlapSphere(e.transform.position, NearRadius, -1, QueryTriggerInteraction.Ignore);
            sb.Append("],\"near\":[").Append(string.Join(",", near.Where(c => c.attachedRigidbody == null).Select(Near)));
            sb.Append("],\"near_bodies\":[").Append(string.Join(",", near.Where(c => c.attachedRigidbody != null && c.attachedRigidbody != rb).Select(NearBody)));
            return sb.Append("]}");
        }

        private static string NearBody(Collider c) =>
            $"{{\"t\":\"{c.GetType().Name}\",\"path\":\"{PathOf(c)}\",\"layer\":{c.gameObject.layer},\"body\":\"{c.attachedRigidbody.name}\",\"kinematic\":{B(c.attachedRigidbody.isKinematic)},\"p\":{V(c.transform.position)},\"q\":{Q(c.transform.rotation)},\"s\":{V(c.transform.lossyScale)}}}";

        /// A static collider beside the body: its transform, its actor's global pose (q, p) and shape words.
        private static string Near(Collider c)
        {
            var sim = PxIds.Find(c, "col");
            var core = sim == 0 ? 0 : PxIds.P(sim + PxIds.O[5]);
            var pose = core == 0 ? new float[0] : Enumerable.Range(0, 7).Select(i => BitConverter.Int32BitsToSingle((int)PxIds.U(core + 16 + 4 * i))).ToArray();
            var shapes = core == 0 ? "" : string.Join(",", PxShapes.List(core - PxIds.O[1]).Select(s => F(PxShapes.Record(s).Take(17).ToArray())));
            return $"{{\"t\":\"{c.GetType().Name}\",\"path\":\"{PathOf(c)}\",\"layer\":{c.gameObject.layer},\"offset\":{F(c.contactOffset)},\"mat\":{Material(c)},\"p\":{V(c.transform.position)},\"q\":{Q(c.transform.rotation)},\"s\":{V(c.transform.lossyScale)},\"pose\":{F(pose)},\"shapes\":[{shapes}]}}";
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
