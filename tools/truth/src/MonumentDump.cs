using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// monuments.json: <c>TerrainMeta.Path.Monuments</c> (every MonumentInfo whose OBB
    /// SpawnHandler.GetSpawnPointStandard keeps players 50 m from), keyed by its root (the
    /// monument's prefab path) with its pose in root space and its <c>Bounds</c>. Monument prefabs
    /// don't load through FindPrefab (RadiationDump), so run it on a world that has them (SEED/SIZE).
    /// </summary>
    internal static class MonumentDump
    {
        private static string Bits(float v) => ((uint)System.BitConverter.SingleToInt32Bits(v)).ToString("x8");

        public static void Monuments(Out o)
        {
            var ser = new Ser(maxDepth: 1, maxList: 4);
            var list = new List<object>();
            // internal field
            var monuments = TerrainMeta.Path == null ? null
                : (List<MonumentInfo>)HarmonyLib.AccessTools.Field(typeof(TerrainPath), "Monuments").GetValue(TerrainMeta.Path);
            if (monuments != null)
            {
                foreach (var m in monuments)
                {
                    if (m == null) continue;
                    var root = m.transform.root;
                    var tf = m.transform;
                    var rec = Out.Obj();
                    rec["$root"] = root.name;
                    rec["$path"] = VehicleDump.Path(tf, null);
                    rec["name"] = m.name;
                    rec["boundsCenter"] = ser.Value(m.Bounds.center);
                    rec["boundsSize"] = ser.Value(m.Bounds.size);
                    rec["position"] = ser.Value(tf.position);
                    rec["rotation"] = ser.Value(tf.rotation);
                    rec["rootPosition"] = ser.Value(root.position);
                    rec["rootLocalPosition"] = ser.Value(root.InverseTransformPoint(tf.position));
                    rec["rootLocalRotation"] = ser.Value(Quaternion.Inverse(root.rotation) * tf.rotation);
                    // PatrolHelicopterAI's monument filters; position as bits for its distances
                    rec["type"] = (int)m.Type;
                    rec["tier"] = (int)m.Tier;
                    rec["isSafeZone"] = m.IsSafeZone;
                    rec["allowPatrolHeliCrash"] = m.AllowPatrolHeliCrash;
                    rec["displayToken"] = m.displayPhrase?.token;
                    rec["displayEnglish"] = m.displayPhrase?.english;
                    // BasePlayer.UpdateTimeCategory's monument test; the live field after world load
                    rec["shouldDisplayOnMap"] = m.shouldDisplayOnMap;
                    var p = tf.position;
                    rec["positionBits"] = new List<object> { Bits(p.x), Bits(p.y), Bits(p.z) };
                    list.Add(rec);
                }
            }
            var tree = Out.Obj();
            tree["monuments"] = list;
            // monuments.json: world::monuments' by-root lookup (any world); the per-world file keeps list order
            o.Write("monuments.json", tree, list.Count);
            o.Write($"monuments.{World.Size}.{World.Seed}.json", tree, list.Count);
        }
    }
}
