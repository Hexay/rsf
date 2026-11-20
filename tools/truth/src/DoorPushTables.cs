using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>The server-side tables <see cref="DoorPushDump"/>'s baseline runs give: doorclips.json, doorboxes.json.</summary>
    internal static partial class DoorPushDump
    {
        /// <summary>
        /// doorclips.json (crates/rsf-server/src/truth/door_clips.rs): per prefab the length of the
        /// one state whose finish cleared Busy in the uninterrupted open and close. A side left out:
        /// Busy never on, never cleared, or several states played (SmallRamp).
        /// </summary>
        private static List<object> Clips()
        {
            var by = new SortedDictionary<uint, SortedDictionary<string, object>>();
            foreach (var r in Live.Where(r => r.Fraction < 0))
            {
                if (!by.TryGetValue(r.PrefabID, out var c)) by[r.PrefabID] = c = new SortedDictionary<string, object> { ["prefabID"] = r.PrefabID };
                if (!r.BusyAtEnd && r.Busy.Count == 1) c[r.Closing ? "close" : "open"] = r.Busy.Values.First();
            }
            return by.Values.Cast<object>().ToList();
        }

        /// <summary>
        /// The push boxes' poses at <paramref name="n"/> (the playing state's normalizedTime), kept
        /// while the boxes can be on (0.05..0.85) and at least 0.01 apart.
        /// </summary>
        private static void Sample(Run r, Door d, float n)
        {
            var boxes = d.vehiclePhysBoxes;
            if (boxes == null || boxes.Length == 0 || n < 0.05f || n > 0.85f) return;
            while (r.Samples.Count < boxes.Length) r.Samples.Add(new List<float[]>());
            var root = d.transform;
            var inv = Quaternion.Inverse(root.rotation);
            for (var i = 0; i < boxes.Length; i++)
            {
                var list = r.Samples[i];
                if (boxes[i] == null || (list.Count > 0 && n - list[list.Count - 1][0] < 0.01f)) continue;
                var p = inv * (boxes[i].transform.position - root.position);
                var q = inv * boxes[i].transform.rotation;
                list.Add(new[] { n, p.x, p.y, p.z, q.x, q.y, q.z, q.w });
            }
        }

        /// <summary>
        /// doorboxes.json (crates/rsf-server/src/base/door_push.rs): per push-box door, each box's
        /// collider (center, size), interestLayers and its pose samples over the open and the close.
        /// </summary>
        private static List<object> Boxes()
        {
            var by = new SortedDictionary<uint, SortedDictionary<string, object>>();
            // only clips Clips() measured: a several-state door's samples mix its states (SmallRamp)
            foreach (var r in Live.Where(r => r.Fraction < 0 && r.Samples.Count > 0 && r.Busy.Count == 1 && !r.BusyAtEnd && r.Door != null && !r.Door.IsDestroyed))
            {
                if (!by.TryGetValue(r.PrefabID, out var c))
                {
                    by[r.PrefabID] = c = new SortedDictionary<string, object> { ["prefabID"] = r.PrefabID };
                    c["boxes"] = r.Door.vehiclePhysBoxes.Select(b =>
                    {
                        var x = Out.Obj();
                        var bx = b != null ? b.GetComponent<BoxCollider>() : null;
                        if (b != null) x["interestLayers"] = b.InterestLayers.value;
                        if (bx != null) { x["center"] = new[] { bx.center.x, bx.center.y, bx.center.z }; x["size"] = new[] { bx.size.x, bx.size.y, bx.size.z }; }
                        return (object)x;
                    }).ToList();
                }
                c[r.Closing ? "close" : "open"] = r.Samples;
            }
            return by.Values.Cast<object>().ToList();
        }
    }
}
