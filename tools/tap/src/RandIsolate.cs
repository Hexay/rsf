using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using UnityEngine;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DET_ISOLATE=&lt;type,…&gt; (default Buoyancy,BuoyancyPoint,BoatAI; "none" = off): every
    /// UnityEngine.Random caller declared on those types draws from a stream of its own type, so
    /// draws whose count follows PhysX state (batched buoyancy, boat avoidance) don't shift the
    /// global stream. Private streams are InitState(seed ^ FNV(type)) at the start frame. The census
    /// sees none of them (its prefix runs outside the swap). See research/determinism-spike.md § Stage 2.
    /// </summary>
    internal static class RandIsolate
    {
        private static readonly Dictionary<Type, Random.State> Streams = new Dictionary<Type, Random.State>();
        private static string[] _types = Array.Empty<string>();
        internal static int Patched;

        public static void Arm(Harmony harmony)
        {
            var env = Environment.GetEnvironmentVariable("RSF_DET_ISOLATE") ?? "Buoyancy,BuoyancyPoint,BoatAI";
            if (env == "none") return;
            _types = env.Split(',');
            var prefix = new HarmonyMethod(typeof(RandIsolate), nameof(Prefix)) { priority = Priority.Last };
            var finalizer = new HarmonyMethod(typeof(RandIsolate), nameof(Finalizer)) { priority = Priority.First };
            var asm = typeof(BaseEntity).Assembly;
            foreach (var m in IlScan.Callers(asm, t => t.DeclaringType == typeof(Random) && t.Name != "get_state" && t.Name != "set_state")
                         .Where(m => m.DeclaringType != null && _types.Contains(m.DeclaringType.Name)))
            {
                try { harmony.Patch(m, prefix: prefix, finalizer: finalizer); Patched++; }
                catch (Exception ex) { Debug.LogWarning($"[rsf-det] isolate {m.DeclaringType.Name}.{m.Name}: {ex.Message}"); }
            }
            Debug.Log($"[rsf-det] isolated draws: {Patched} methods of {env}");
        }

        /// At the start frame, after the global reseed.
        public static void Reseed()
        {
            var keep = Random.state;
            Streams.Clear();
            foreach (var t in typeof(BaseEntity).Assembly.GetTypes().Where(t => _types.Contains(t.Name)))
            {
                Random.InitState(DetClock.Seed ^ (int)(InvokeOrder.Phase(t.Name) * int.MaxValue));
                Streams[t] = Random.state;
            }
            Random.state = keep;
        }

        private static Random.State _global;
        private static Type _inside;

        /// Nested isolated calls (same or another listed type) draw from the outermost one's stream.
        private static void Prefix(MethodBase __originalMethod, out bool __state)
        {
            __state = false;
            if (_inside != null || !Streams.TryGetValue(__originalMethod.DeclaringType, out var own)) return;
            _global = Random.state;
            Random.state = own;
            _inside = __originalMethod.DeclaringType;
            __state = true;
        }

        private static Exception Finalizer(Exception __exception, bool __state)
        {
            if (!__state) return __exception;
            Streams[_inside] = Random.state;
            Random.state = _global;
            _inside = null;
            return __exception;
        }
    }
}
