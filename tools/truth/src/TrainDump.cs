using System;
using System.Collections;
using System.Collections.Generic;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// trains.&lt;size&gt;.&lt;seed&gt;.json: every scene TrainTrackSpline (path order) with its transform matrices, its
    /// WorldSplineData (shared entries once: start/end point and tangent, Length, the LUT as base64
    /// f32 LE <c>[distance, x, y, z]</c> in AddEntry order), its next/prev connections
    /// (<c>[spline, orientation, angle]</c>) and straightest indices; <c>SidingSplines</c> order;
    /// every TrainCar prefab's bogie offsets, bounds and decay spacing. Floats as bits. The tunnel
    /// network is the world's (SEED/SIZE).
    /// </summary>
    internal static class TrainDump
    {
        internal static string Bits(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        internal static List<object> V(Vector3 v) => new List<object> { Bits(v.x), Bits(v.y), Bits(v.z) };

        /// <summary>Local poses root first: <c>[px, py, pz, qx, qy, qz, qw, sx, sy, sz]</c>.</summary>
        internal static List<object> Chain(Transform t)
        {
            var l = new List<object>();
            for (; t != null; t = t.parent)
            {
                var p = t.localPosition;
                var q = t.localRotation;
                var s = t.localScale;
                l.Add(new List<object> { Bits(p.x), Bits(p.y), Bits(p.z), Bits(q.x), Bits(q.y), Bits(q.z), Bits(q.w), Bits(s.x), Bits(s.y), Bits(s.z) });
            }
            l.Reverse();
            return l;
        }

        public static void Trains(Out o)
        {
            var splines = new List<TrainTrackSpline>(UnityEngine.Object.FindObjectsOfType<TrainTrackSpline>());
            var paths = new Dictionary<TrainTrackSpline, string>();
            foreach (var s in splines) paths[s] = VehicleDump.Path(s.transform, null) + "@" + string.Join(",", V(s.transform.position));
            splines.Sort((a, b) => string.CompareOrdinal(paths[a], paths[b]));
            var index = new Dictionary<TrainTrackSpline, int>();
            for (int i = 0; i < splines.Count; i++) index[splines[i]] = i;

            var datas = new List<object>();
            var dataIndex = new Dictionary<WorldSplineData, int>();
            var list = new List<object>();
            foreach (var s in splines)
            {
                var d = s.GetData();
                if (!dataIndex.TryGetValue(d, out var di))
                {
                    di = datas.Count;
                    dataIndex[d] = di;
                    datas.Add(Data(d));
                }
                var rec = Out.Obj();
                rec["path"] = paths[s];
                rec["data"] = di;
                rec["dataIndex"] = s.dataIndex;
                rec["isStation"] = s.isStation;
                rec["aboveGroundSpawn"] = s.aboveGroundSpawn;
                rec["hierarchy"] = s.hierarchy;
                rec["active"] = s.isActiveAndEnabled;
                rec["chain"] = Chain(s.transform);
                var q = s.transform.rotation;
                rec["rotation"] = new List<object> { Bits(q.x), Bits(q.y), Bits(q.z), Bits(q.w) };
                rec["localScale"] = V(s.transform.localScale);
                rec["next"] = Links(s, "nextTracks", index);
                rec["prev"] = Links(s, "prevTracks", index);
                rec["straightestNext"] = Traverse.Create(s).Field("straightestNextIndex").GetValue<int>();
                rec["straightestPrev"] = Traverse.Create(s).Field("straightestPrevIndex").GetValue<int>();
                list.Add(rec);
            }
            var sidings = new List<object>();
            foreach (var s in TrainTrackSpline.SidingSplines) sidings.Add(s != null && index.TryGetValue(s, out var i) ? (object)i : null);

            var root = Out.Obj();
            root["splines"] = list;
            root["datas"] = datas;
            root["sidings"] = sidings;
            root["cars"] = Cars();
            o.Write($"trains.{World.Size}.{World.Seed}.json", root, list.Count);
        }

        internal static SortedDictionary<string, object> Data(WorldSplineData d)
        {
            var rec = Out.Obj();
            rec["length"] = Bits(d.Length);
            rec["start"] = V(d.GetStartPoint());
            rec["end"] = V(d.GetEndPoint());
            rec["startTangent"] = V(d.GetStartTangent());
            rec["endTangent"] = V(d.GetEndTangent());
            var bytes = new List<byte>();
            int entries = d.LUTValues.Count;
            foreach (var e in d.LUTValues)
                foreach (var p in e.points)
                    foreach (var f in new[] { p.distance, p.pos.x, p.pos.y, p.pos.z }) bytes.AddRange(BitConverter.GetBytes(f));
            rec["lutEntries"] = entries;
            rec["lut"] = Convert.ToBase64String(bytes.ToArray());
            return rec;
        }

        private static List<object> Links(TrainTrackSpline s, string field, Dictionary<TrainTrackSpline, int> index)
        {
            var l = new List<object>();
            foreach (var info in (IEnumerable)Traverse.Create(s).Field(field).GetValue())
            {
                var t = Traverse.Create(info);
                var track = t.Field("track").GetValue<TrainTrackSpline>();
                l.Add(new List<object>
                {
                    track != null && index.TryGetValue(track, out var i) ? (object)i : null,
                    (int)t.Field("orientation").GetValue<TrainTrackSpline.TrackOrientation>(),
                    Bits(t.Field("angle").GetValue<float>()),
                });
            }
            return l;
        }

        private static List<object> Cars()
        {
            var cars = new List<object>();
            foreach (var kv in Game.Entities())
            {
                if (kv.Key.IndexOf("/trains/", StringComparison.OrdinalIgnoreCase) < 0) continue;
                var car = Game.Prefab(kv.Key)?.GetComponent<TrainCar>();
                if (car == null) continue;
                var t = Traverse.Create(car);
                var rec = Out.Obj();
                rec["prefab"] = kv.Key.ToLowerInvariant();
                rec["type"] = car.CarType.ToString();
                rec["frontBogieLocalOffset"] = V(t.Field("frontBogieLocalOffset").GetValue<Vector3>());
                rec["rearBogieLocalOffset"] = V(t.Field("rearBogieLocalOffset").GetValue<Vector3>());
                rec["boundsCenter"] = V(car.bounds.center);
                rec["boundsExtents"] = V(car.bounds.extents);
                foreach (var f in new[] { "decayTickSpacing", "collisionDamageDivide", "derailCollisionForce" })
                    rec[f] = Bits(t.Field(f).GetValue<float>());
                rec["collisionEffect"] = car.collisionEffect?.resourcePath;
                cars.Add(rec);
            }
            return cars;
        }
    }
}
