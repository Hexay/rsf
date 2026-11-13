using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// safezones.&lt;size&gt;.&lt;seed&gt;.json: <c>TriggerSafeZone.allSafeZones</c> in list order, each
    /// trigger collider's <c>bounds.center</c> and <c>GetRadius(transform.localScale)</c> (as
    /// MLRS.SetUserTargetHitPos reads them), floats as bits. Monument zones exist only on a world
    /// that has them (SEED/SIZE).
    /// </summary>
    internal static class SafeZoneDump
    {
        private static string Bits(float v) => ((uint)System.BitConverter.SingleToInt32Bits(v)).ToString("x8");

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
                list.Add(rec);
            }
            var tree = Out.Obj();
            tree["safeZones"] = list;
            o.Write($"safezones.{World.Size}.{World.Seed}.json", tree, list.Count);
        }
    }
}
