using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// safezones.&lt;size&gt;.&lt;seed&gt;.json: <c>TriggerSafeZone.allSafeZones</c> in list order, each
    /// trigger collider's <c>bounds.center</c> and <c>GetRadius(transform.localScale)</c> (as
    /// MLRS.SetUserTargetHitPos reads them), the transform, height limits and the collider's own
    /// shape (TriggerSafeZone.CheckIntersects), floats as bits. Monument zones exist only on a world
    /// that has them (SEED/SIZE).
    /// </summary>
    internal static class SafeZoneDump
    {
        private static string Bits(float v) => ((uint)System.BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { Bits(v.x), Bits(v.y), Bits(v.z) };

        public static void SafeZones(Out o)
        {
            var list = new List<object>();
            foreach (var z in TriggerSafeZone.allSafeZones)
            {
                if (z == null || z.triggerCollider == null) continue;
                var c = z.triggerCollider.bounds.center;
                var rec = Out.Obj();
                rec["$path"] = VehicleDump.Path(z.transform, null);
                rec["collider"] = z.triggerCollider.GetType().Name;
                rec["center"] = new List<object> { Bits(c.x), Bits(c.y), Bits(c.z) };
                rec["radius"] = Bits(z.triggerCollider.GetRadius(z.transform.localScale));
                rec["position"] = V(z.transform.position);
                rec["rotation"] = new List<object> { Bits(z.transform.rotation.x), Bits(z.transform.rotation.y), Bits(z.transform.rotation.z), Bits(z.transform.rotation.w) };
                rec["lossyScale"] = V(z.transform.lossyScale);
                rec["maxDepth"] = Bits(z.maxDepth);
                rec["maxAltitude"] = Bits(z.maxAltitude);
                if (z.triggerCollider is SphereCollider s) rec["sphereRadius"] = Bits(s.radius);
                if (z.triggerCollider is BoxCollider b)
                {
                    rec["boxCenter"] = V(b.center);
                    rec["boxSize"] = V(b.size);
                }
                list.Add(rec);
            }
            var tree = Out.Obj();
            tree["safeZones"] = list;
            o.Write($"safezones.{World.Size}.{World.Seed}.json", tree, list.Count);
        }
    }
}
