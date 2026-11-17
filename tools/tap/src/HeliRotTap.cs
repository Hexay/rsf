using System;
using System.Collections.Generic;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_HELIROT=1: `rsf.dumpev` heli lines gain the rotation `UpdateRotation` read (`rp`), the
    /// Lerp it computed (`rl`), what the setter kept (`rq`) and the root Rigidbody's state, to find
    /// the writer that moves h1's rotation between frames (docs/server/HELI.md § Known gaps).
    /// </summary>
    internal static class HeliRotTap
    {
        private sealed class Rec
        {
            public Quaternion Pre, Lerp, Post, Move;
            public int Frame, Calls;
            public float Fixed;
        }

        private static Dictionary<PatrolHelicopterAI, Rec> _recs;

        public static void Arm(Harmony h)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_HELIROT") != "1") return;
            _recs = new Dictionary<PatrolHelicopterAI, Rec>();
            h.Patch(AccessTools.Method(typeof(PatrolHelicopterAI), nameof(PatrolHelicopterAI.UpdateRotation)),
                prefix: new HarmonyMethod(typeof(HeliRotTap), nameof(Pre)), postfix: new HarmonyMethod(typeof(HeliRotTap), nameof(Post)));
            h.Patch(AccessTools.Method(typeof(PatrolHelicopterAI), nameof(PatrolHelicopterAI.MoveToDestination)),
                prefix: new HarmonyMethod(typeof(HeliRotTap), nameof(Move)));
            foreach (var m in AccessTools.GetDeclaredMethods(typeof(BaseEntity)))
                if (m.Name == nameof(BaseEntity.SetParent))
                    h.Patch(m, prefix: new HarmonyMethod(typeof(HeliRotTap), nameof(SetParent)));
        }

        private static void SetParent(BaseEntity __instance, object[] __args)
        {
            if (!(__instance is PatrolHelicopter)) return;
            var stack = new System.Diagnostics.StackTrace(1, false).ToString().Replace("\n", " <");
            if (stack.Length > 600) stack = stack.Substring(0, 600);
            Debug.Log($"[rsf-tap] helirot parent f{Time.frameCount - DetClock.StartFrame} {ScenarioHeli.Fmt(__instance)} args={string.Join(",", __args)} {Parent(__instance.transform)} at {stack}");
        }

        private static Rec Get(PatrolHelicopterAI ai)
        {
            if (!_recs.TryGetValue(ai, out var r)) _recs[ai] = r = new Rec();
            return r;
        }

        private static void Move(PatrolHelicopterAI __instance) => Get(__instance).Move = __instance.transform.rotation;

        private static bool Same(Quaternion a, Quaternion b) =>
            BitConverter.ToInt32(BitConverter.GetBytes(a.x), 0) == BitConverter.ToInt32(BitConverter.GetBytes(b.x), 0) &&
            BitConverter.ToInt32(BitConverter.GetBytes(a.y), 0) == BitConverter.ToInt32(BitConverter.GetBytes(b.y), 0) &&
            BitConverter.ToInt32(BitConverter.GetBytes(a.z), 0) == BitConverter.ToInt32(BitConverter.GetBytes(b.z), 0) &&
            BitConverter.ToInt32(BitConverter.GetBytes(a.w), 0) == BitConverter.ToInt32(BitConverter.GetBytes(b.w), 0);

        private static void Pre(PatrolHelicopterAI __instance)
        {
            var r = Get(__instance);
            var now = __instance.transform.rotation;
            if (r.Frame == Time.frameCount - 1 && !Same(now, r.Post))
                Debug.Log($"[rsf-tap] helirot gap f{Time.frameCount - DetClock.StartFrame} {Id(__instance)} post={ScenarioHeli.Fmt(r.Post)} pre={ScenarioHeli.Fmt(now)} " +
                          $"fixed={ScenarioHeli.Fmt(r.Fixed)}->{ScenarioHeli.Fmt(Time.fixedTime)} move={ScenarioHeli.Fmt(r.Move)} {Parent(__instance.transform)}");
            r.Pre = now;
            if (r.Frame != Time.frameCount) r.Calls = 0;
            r.Frame = Time.frameCount;
            r.Calls++;
        }

        private static void Post(PatrolHelicopterAI __instance)
        {
            var r = Get(__instance);
            r.Lerp = Quaternion.Lerp(r.Pre, __instance.targetRotation, __instance.rotationSpeed * Time.deltaTime);
            r.Post = __instance.transform.rotation;
            r.Fixed = Time.fixedTime;
            if (!Same(r.Post, r.Lerp))
                Debug.Log($"[rsf-tap] helirot set f{Time.frameCount - DetClock.StartFrame} {Id(__instance)} lerp={ScenarioHeli.Fmt(r.Lerp)} kept={ScenarioHeli.Fmt(r.Post)} {Parent(__instance.transform)}");
        }

        private static string Parent(Transform t)
        {
            var p = t.parent;
            var ent = t.GetComponent<BaseEntity>();
            var pe = ent == null ? null : ent.GetParentEntity();
            var s = $"lr={ScenarioHeli.Fmt(t.localRotation)} lp={ScenarioHeli.Fmt(t.localPosition)} ls={ScenarioHeli.Fmt(t.localScale)} pent={(pe == null ? "-" : pe.ShortPrefabName + "#" + ScenarioHeli.Fmt(pe))}";
            if (p == null) return s + " par=-";
            return s + $" par={p.name} prot={ScenarioHeli.Fmt(p.rotation)} ppos={ScenarioHeli.Fmt(p.position)} plossy={ScenarioHeli.Fmt(p.lossyScale)} proot={p.root.name}";
        }

        private static string Id(PatrolHelicopterAI ai) => ScenarioHeli.Fmt(ai.GetComponent<BaseNetworkable>());

        public static string Tokens(PatrolHelicopterAI ai)
        {
            if (_recs == null) return "";
            var r = Get(ai);
            var rb = ai.GetComponent<Rigidbody>();
            var rbs = rb == null ? "rb=none" :
                $"rb.kin={rb.isKinematic} rb.interp={(int)rb.interpolation} rb.sleep={rb.IsSleeping()} rb.rot={ScenarioHeli.Fmt(rb.rotation)} " +
                $"rb.pos={ScenarioHeli.Fmt(rb.position)} rb.com={ScenarioHeli.Fmt(rb.centerOfMass)} rb.itr={ScenarioHeli.Fmt(rb.inertiaTensorRotation)} " +
                $"rb.it={ScenarioHeli.Fmt(rb.inertiaTensor)} rb.cd={(int)rb.collisionDetectionMode} rb.det={rb.detectCollisions}";
            var t = ai.transform;
            return $" rm={ScenarioHeli.Fmt(r.Move)} rp={ScenarioHeli.Fmt(r.Pre)} rl={ScenarioHeli.Fmt(r.Lerp)} rq={ScenarioHeli.Fmt(r.Post)} " +
                   $"rc={r.Calls} rf={Time.frameCount - r.Frame} lr={ScenarioHeli.Fmt(t.localRotation)} par={(t.parent == null ? "-" : t.parent.name)} " +
                   $"fixed={ScenarioHeli.Fmt(Time.fixedTime)} fdt={ScenarioHeli.Fmt(Time.fixedDeltaTime)} sync={Physics.autoSyncTransforms} {rbs}";
        }
    }
}
