using System;
using System.Collections;
using System.Collections.Generic;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// ch47.json: the CH47 event's data (docs/server/EVENTS.md § CH47). World-dependent (run on the
    /// world the check uses): `dropZones` (CH47DropZone positions, static list order),
    /// `landingZones` (position, rotation, dropoffScale). Prefab: the live body (`body`: Rigidbody
    /// constants after ServerInit, colliders), `dismountPositions` (pose chains), each mount point's
    /// seat `mountAnchor` chain within the seat prefab (`seatAnchors`, by seat prefab), the dropped
    /// crate's body (`crate`) and `serverGibs` with its pieces (`servergibs`, `gibs`: HeliDump.Gibs).
    /// Floats as hex bits.
    /// </summary>
    internal static class Ch47Dump
    {
        private const string Path = "assets/prefabs/npc/ch47/ch47scientists.entity.prefab";

        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        private static List<object> Q(Quaternion q) => new List<object> { H(q.x), H(q.y), H(q.z), H(q.w) };

        public static void Ch47(Out o)
        {
            var root = Out.Obj();
            root["dropZones"] = Zones(typeof(CH47DropZone), "dropZones", null);
            root["landingZones"] = Zones(typeof(CH47LandingZone), "landingZones", z => H(((CH47LandingZone)z).dropoffScale));
            var go = Game.Prefab(Path);
            var heli = go == null ? null : go.GetComponent<CH47HelicopterAIController>();
            if (heli != null)
            {
                root["body"] = Live(Path, EventDump.Body(go));
                var dismount = new List<object>();
                foreach (var t in heli.dismountPositions ?? new Transform[0]) dismount.Add(HeliDump.ChainOf(t, go.transform));
                root["dismountPositions"] = dismount;
                var seats = Out.Obj();
                foreach (var mp in heli.mountPoints)
                {
                    var seat = mp.prefab?.Get()?.GetComponent<BaseMountable>();
                    if (seat != null && seat.mountAnchor != null) seats[mp.prefab.resourcePath] = HeliDump.ChainOf(seat.mountAnchor, seat.transform);
                }
                root["seatAnchors"] = seats;
                var crate = heli.lockedCratePrefab?.Get();
                if (crate != null) root["crate"] = Live(heli.lockedCratePrefab.resourcePath, EventDump.Body(crate));
                var gibs = Traverse.Create(heli).Field("serverGibs").GetValue<GameObjectRef>();
                root["servergibs"] = gibs?.resourcePath;
                root["gibs"] = HeliDump.Gibs(gibs);
            }
            o.Write("ch47.json", root, heli == null ? 0 : 1);
        }

        private static List<object> Zones(Type t, string field, Func<object, object> extra)
        {
            var r = new List<object>();
            var list = (IList)AccessTools.Field(t, field).GetValue(null);
            foreach (Component z in list)
            {
                var rec = Out.Obj();
                rec["position"] = V(z.transform.position);
                rec["rotation"] = Q(z.transform.rotation);
                rec["name"] = z.name;
                if (extra != null) rec["dropoffScale"] = extra(z);
                r.Add(rec);
            }
            return r;
        }

        /// <summary>The spawned body's Rigidbody after ServerInit (mass frame included).</summary>
        internal static SortedDictionary<string, object> Live(string path, SortedDictionary<string, object> b)
        {
            var ent = GameManager.server.CreateEntity(path, new Vector3(0f, 900f, 0f), Quaternion.identity);
            if (ent == null) return b;
            ent.Spawn();
            var rb = ent.GetComponent<Rigidbody>();
            if (rb != null)
            {
                b["centerOfMass"] = V(rb.centerOfMass);
                b["inertiaTensor"] = V(rb.inertiaTensor);
                b["inertiaTensorRotation"] = Q(rb.inertiaTensorRotation);
                b["maxAngularVelocity"] = H(rb.maxAngularVelocity);
                b["maxDepenetrationVelocity"] = H(rb.maxDepenetrationVelocity);
                b["solverIterations"] = rb.solverIterations;
                b["solverVelocityIterations"] = rb.solverVelocityIterations;
                b["sleepThreshold"] = H(rb.sleepThreshold);
            }
            ent.Kill();
            return b;
        }
    }
}
