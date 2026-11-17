using System;
using System.Collections;
using System.Collections.Generic;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_FIREBALL=1: logs every FireBall's transform vs Rigidbody pose at Spawn, SetVelocity and
    /// each player-loop phase of its spawn frame and the next three, to find why some spread
    /// children sit at the origin one frame after Spawn (research/events-handover.md).
    /// </summary>
    internal static class FireBallTap
    {
        private static HashSet<int> _seen;
        private static int _spreadDepth;

        public static void Arm(Harmony h)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_FIREBALL") != "1") return;
            _seen = new HashSet<int>();
            h.Patch(AccessTools.Method(typeof(BaseNetworkable), nameof(BaseNetworkable.Spawn)),
                prefix: new HarmonyMethod(typeof(FireBallTap), nameof(PreSpawn)), postfix: new HarmonyMethod(typeof(FireBallTap), nameof(PostSpawn)));
            h.Patch(AccessTools.Method(typeof(FireBall), nameof(FireBall.TryToSpread)),
                prefix: new HarmonyMethod(typeof(FireBallTap), nameof(PreSpread)), postfix: new HarmonyMethod(typeof(FireBallTap), nameof(PostSpread)));
            h.Patch(AccessTools.Method(typeof(BaseEntity), nameof(BaseEntity.SetVelocity)),
                postfix: new HarmonyMethod(typeof(FireBallTap), nameof(Vel)));
            var q = new HarmonyMethod(typeof(FireBallTap), nameof(Query));
            foreach (var t in new[] { typeof(Physics), typeof(PhysicsScene) })
            foreach (var m in t.GetMethods(System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.DeclaredOnly))
            {
                if (m.IsGenericMethodDefinition || m.IsSpecialName || (m.MethodImplementationFlags & System.Reflection.MethodImplAttributes.InternalCall) != 0) continue;
                try { h.Patch(m, prefix: q); } catch (Exception e) { Debug.Log($"[rsf-tap] fireball nopatch {t.Name}.{m.Name}: {e.Message}"); }
            }
        }

        /// From a spread child's Spawn to the next FixedUpdate: the first physics queries (each syncs
        /// transforms while autoSyncTransforms is on).
        private static int _queries = -1;

        private static void Query(System.Reflection.MethodBase __originalMethod)
        {
            if (_queries < 0 || _queries >= 4) return;
            _queries++;
            var stack = new System.Diagnostics.StackTrace(2, false).ToString().Replace("\n", " <");
            if (stack.Length > 500) stack = stack.Substring(0, 500);
            Debug.Log($"[rsf-tap] fireball query f{Frame} {__originalMethod.DeclaringType.Name}.{__originalMethod.Name} at {stack}");
        }

        internal static void FixedStart()
        {
            if (_queries >= 0) Debug.Log($"[rsf-tap] fireball fixedstart f{Frame} queries={_queries}");
            _queries = -1;
        }

        internal static int Frame => Time.frameCount - DetClock.StartFrame;

        private static string V(Vector3 v) => $"{v.x:F4},{v.y:F4},{v.z:F4}[{ScenarioHeli.Fmt(v)}]";

        /// Gotcha: Rigidbody getters sync pending transform changes (autoSyncTransforms is on), which
        /// hides the bug; only `postphys` (after Simulate's own sync) reads the body.
        internal static void Log(string where, BaseEntity e)
        {
            var t = e.transform;
            var rb = where == "postphys" ? e.GetComponent<Rigidbody>() : null;
            var rbs = rb == null ? $"rb=- changed={t.hasChanged}" :
                $"rb={V(rb.position)} interp={(int)rb.interpolation} kin={rb.isKinematic} sleep={rb.IsSleeping()} vel={V(rb.linearVelocity)} cd={(int)rb.collisionDetectionMode}";
            Debug.Log($"[rsf-tap] fireball {where} f{Frame} id={ScenarioHeli.Fmt(e)} go={e.gameObject.GetInstanceID()} t={V(t.position)} {rbs} " +
                      $"fixed={Time.fixedTime:F4} infixed={Time.inFixedTimeStep} sync={Physics.autoSyncTransforms} spread={_spreadDepth} par={(t.parent == null ? "-" : t.parent.name)}");
        }

        private static void PreSpread(FireBall __instance)
        {
            _spreadDepth++;
            Log("spread-parent", __instance);
        }

        private static void PostSpread() => _spreadDepth--;

        private static void PreSpawn(BaseNetworkable __instance)
        {
            if (!(__instance is FireBall f)) return;
            var go = f.gameObject.GetInstanceID();
            Debug.Log($"[rsf-tap] fireball pooled={_seen.Contains(go)} go={go} poolable={f.GetComponent<Poolable>() != null} pool={ConVar.Pool.enabled}");
            _seen.Add(go);
            Log("prespawn", f);
        }

        private static void PostSpawn(BaseNetworkable __instance)
        {
            if (!(__instance is FireBall f)) return;
            Log("spawn", f);
            if (_spreadDepth > 0) _queries = 0;
            f.gameObject.AddComponent<Watch>().Begin(f);
        }

        private static void Vel(BaseEntity __instance)
        {
            if (__instance is FireBall) Log("setvel", __instance);
        }

        internal sealed class Watch : MonoBehaviour
        {
            private BaseEntity _e;
            private int _until;

            public void Begin(BaseEntity e)
            {
                _e = e;
                _until = Time.frameCount + 3;
                StartCoroutine(AfterPhysics());
            }

            private bool Done()
            {
                if (_e != null && !_e.IsDestroyed && Time.frameCount <= _until) return false;
                Destroy(this);
                return true;
            }

            private IEnumerator AfterPhysics()
            {
                var wait = new WaitForFixedUpdate();
                while (true)
                {
                    yield return wait;
                    if (Done()) yield break;
                    Log("postphys", _e);
                }
            }

            private void FixedUpdate()
            {
                FixedStart();
                if (!Done()) Log("fixed", _e);
            }

            private void Update()
            {
                if (!Done()) Log("update", _e);
            }

            private void LateUpdate()
            {
                if (!Done()) Log("late", _e);
            }
        }
    }
}
