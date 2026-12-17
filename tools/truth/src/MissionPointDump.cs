using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// missionpoints.&lt;size&gt;.&lt;seed&gt;.json: <c>MissionPoint.server_allMissionPoints</c> in list order,
    /// each point's hierarchy path, <c>Flags</c>, <c>dropToGround</c>, <c>owner</c> (the type of the BaseEntity it sits
    /// under, "" for a scene object), world position (bits) and whether its
    /// <c>DropToGround</c> is pending on <c>InvokeHandler</c> (sender: the handler itself; Start queues it, and it
    /// requeues every 0.5 s while <c>Application.isLoading</c>).
    /// </summary>
    internal static class MissionPointDump
    {
        private static string Bits(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        public static void MissionPoints(Out o)
        {
            var handler = SingletonComponent<InvokeHandler>.Instance;
            var list = new List<object>();
            foreach (var p in MissionPoint.server_allMissionPoints)
            {
                if (p == null) continue;
                var drop = (Action)Delegate.CreateDelegate(typeof(Action), p, "DropToGround");
                var rec = Out.Obj();
                rec["$path"] = VehicleDump.Path(p.transform, null);
                rec["flags"] = (int)p.Flags;
                rec["dropToGround"] = p.dropToGround;
                var owner = p.GetComponentInParent<BaseEntity>(true);
                rec["owner"] = owner == null ? "" : owner.GetType().Name;
                rec["pending"] = handler != null && InvokeHandler.IsInvoking(handler, drop);
                var x = p.transform.position;
                rec["position"] = new List<object> { Bits(x.x), Bits(x.y), Bits(x.z) };
                list.Add(rec);
            }
            var tree = Out.Obj();
            tree["missionPoints"] = list;
            o.Write($"missionpoints.{World.Size}.{World.Seed}.json", tree, list.Count);
        }
    }
}
