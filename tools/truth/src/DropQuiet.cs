using System;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// Holds DropOracle until the world is quiet: `RSF_DROP_QUIET=<Type,Type,…>` waits (up to
    /// `RSF_DROP_QUIET_S` s, default 600) until no dynamic Rigidbody owned by one of those entity
    /// types is awake. Awake bodies elsewhere share the drop's solver task and can put its contact
    /// in a SIMD block (docs/archive/physx/physx-stage12.md), so freshly spawned vehicles still settling
    /// change vanilla's answer per boot.
    /// </summary>
    internal static class DropQuiet
    {
        private static DateTime start, next;

        internal static bool Ready()
        {
            var env = Environment.GetEnvironmentVariable("RSF_DROP_QUIET");
            if (string.IsNullOrEmpty(env)) return true;
            var now = DateTime.UtcNow;
            if (start == default) start = now;
            if (now < next) return false;
            next = now.AddSeconds(2);
            var types = env.Split(',');
            var awake = UnityEngine.Object.FindObjectsByType<Rigidbody>(FindObjectsSortMode.None)
                .Where(rb => !rb.isKinematic && !rb.IsSleeping())
                .Select(rb => rb.GetComponentInParent<BaseEntity>())
                .Where(e => e != null && types.Contains(e.GetType().Name))
                .Select(e => e.GetType().Name).ToList();
            var limit = double.TryParse(Environment.GetEnvironmentVariable("RSF_DROP_QUIET_S"), out var s) ? s : 600;
            var waited = (now - start).TotalSeconds;
            if (awake.Count > 0 && waited < limit) return false;
            Debug.Log($"[rsf-truth] drop oracle after {waited:F0} s, {awake.Count} of {env} awake: {string.Join(",", awake)}");
            return true;
        }
    }
}
