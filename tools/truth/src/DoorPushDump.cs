using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// doorpush.json (docs/physics/PHYSICS.md § Door push boxes): every Door prefab opened through
    /// <c>SetOpen(true)</c>, and in a second instance opened then closed (<c>SetOpen(false)</c> once
    /// settled): when Busy clears is each clip's length. A door with <c>vehiclePhysBoxes</c> adds
    /// instances interrupted at <see cref="Fractions"/> of the clip the way <c>Door.OnObjects</c> does
    /// (ReverseDoorAnimation, SetOpen(!open, suppress), StopCheckingForBlockages).
    /// Per instance and frame (Time.time since the open): flags, and per push box its activeSelf,
    /// enabled and collider world pose as f32 bits. Static: each box's path, layer, interestLayers,
    /// colliders and the Rigidbody above it. Runs over frames: <see cref="Tick"/> from ServerMgr.Update.
    /// </summary>
    internal static partial class DoorPushDump
    {
        private const BindingFlags Inst = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;
        private static readonly float[] Fractions = { -1f, 0.25f, 0.5f, 0.75f };
        private const float Seconds = 45f;
        private static readonly List<Run> Live = new List<Run>();
        private static readonly List<object> Prefabs = new List<object>();
        private static float _start;

        private sealed class Run
        {
            public Door Door;
            public uint PrefabID;
            public float Fraction, InterruptAt;
            public bool Interrupted, Closed, Closing;
            public bool BusyAtEnd;
            /// <summary>The states current while Busy after the run's own flag change, by fullPathHash: their length.</summary>
            public Dictionary<int, float> Busy = new Dictionary<int, float>();
            /// <summary>Per push box: [normalizedTime, pos xyz, rot xyzw] relative to the door root.</summary>
            public List<List<float[]>> Samples = new List<List<float[]>>();
            public float CloseAt, ClosedAtT = float.PositiveInfinity;
            public string Last;
            public List<object> Frames = new List<object>();
            public SortedDictionary<string, object> States = Out.Obj();
            public SortedDictionary<string, object> Rec;
        }

        public static bool Pending => Live.Count > 0;

        private static bool _stability;

        public static void Start(Out o)
        {
            _stability = ConVar.Server.stability;
            ConVar.Server.stability = false;
            var i = 0;
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var proto = go != null ? go.GetComponent<Door>() : null;
                if (proto == null) continue;
                // every door: its clips' Busy spans; push-box doors also: interrupted at Fractions
                var pushes = proto.vehiclePhysBoxes != null && proto.vehiclePhysBoxes.Length > 0;
                var runs = new List<object>();
                SortedDictionary<string, object> statics = null;
                foreach (var close in new[] { false, true })
                foreach (var f in pushes ? Fractions : new[] { -1f })
                {
                    var x = 100f + 12f * (i % 20);
                    var z = 500f + 12f * (i / 20);
                    i++;
                    var at = new Vector3(x, TerrainMeta.HeightMap.GetHeight(new Vector3(x, 0f, z)), z);
                    if (!(GameManager.server.CreateEntity(e.Key, at, Quaternion.identity) is Door d)) continue;
                    d.Spawn();
                    // standing alone on terrain: no socket, no ground
                    foreach (var g in d.GetComponentsInChildren<GroundWatch>(true)) Object.Destroy(g);
                    foreach (var g in d.GetComponentsInChildren<DestroyOnGroundMissing>(true)) Object.Destroy(g);
                    statics ??= Statics(d);
                    var openLen = (float)typeof(Door).GetField("openAnimLength", Inst).GetValue(d);
                    var closeLen = (float)typeof(Door).GetField("closeAnimLength", Inst).GetValue(d);
                    // a closing run closes once the open has long settled; its fractions are of the shorter clip
                    var closeAt = close ? openLen + 1f : float.PositiveInfinity;
                    var len = close ? Mathf.Min(openLen, closeLen) : openLen;
                    var from = close ? closeAt : 0f;
                    var r = new Run { Door = d, PrefabID = d.prefabID, Closing = close, Fraction = f, CloseAt = closeAt, InterruptAt = f < 0 ? float.PositiveInfinity : from + f * len, Rec = Out.Obj() };
                    r.Rec["fraction"] = f;
                    r.Rec["closing"] = close;
                    r.Rec["closeAt"] = close ? (object)closeAt : null;
                    r.Rec["rootBits"] = Bits(d.transform.position, d.transform.rotation);
                    r.Rec["frames"] = r.Frames;
                    r.Rec["states"] = r.States;
                    runs.Add(r.Rec);
                    Live.Add(r);
                }
                if (statics == null) continue;
                statics["path"] = e.Key;
                statics["runs"] = runs;
                Prefabs.Add(statics);
            }
            foreach (var r in Live) r.Door.SetOpen(true);
            _start = Time.time;
            foreach (var r in Live) Read(r, 0f);
        }

        private static SortedDictionary<string, object> Statics(Door d)
        {
            var s = Out.Obj();
            s["prefabID"] = d.prefabID;
            s["type"] = d.GetType().Name;
            s["openAnimLength"] = typeof(Door).GetField("openAnimLength", Inst).GetValue(d);
            s["closeAnimLength"] = typeof(Door).GetField("closeAnimLength", Inst).GetValue(d);
            s["checkPhysBoxesOnOpen"] = d.checkPhysBoxesOnOpen;
            s["canReverseOpen"] = d.canReverseOpen;
            s["boxes"] = (d.vehiclePhysBoxes ?? new TriggerNotify[0]).Select(b =>
            {
                var r = Out.Obj();
                if (b == null) return (object)r;
                r["path"] = DoorPoseDump.PathOf(d.transform, b.transform);
                r["layer"] = b.gameObject.layer;
                r["interestLayers"] = b.InterestLayers.value;
                var rb = b.GetComponentInParent<Rigidbody>(true);
                r["rigidbody"] = rb == null ? null : (object)(rb.isKinematic ? "kinematic" : "dynamic");
                r["restChain"] = DoorPoseDump.Chain(d.transform, b.transform);
                r["colliders"] = b.GetComponents<Collider>().Select(c =>
                {
                    var k = Out.Obj();
                    k["type"] = c.GetType().Name;
                    k["isTrigger"] = c.isTrigger;
                    if (c is BoxCollider bx) { k["center"] = new[] { bx.center.x, bx.center.y, bx.center.z }; k["size"] = new[] { bx.size.x, bx.size.y, bx.size.z }; }
                    return (object)k;
                }).ToList();
                return (object)r;
            }).ToList();
            return s;
        }

        private static void Read(Run r, float t)
        {
            var d = r.Door;
            var f = Out.Obj();
            f["t"] = t;
            if (d == null || d.IsDestroyed) { f["destroyed"] = true; r.Frames.Add(f); return; }
            f["flags"] = (int)d.flags;
            f["dt"] = Time.deltaTime;
            State(r, d, t);
            f["boxes"] = (d.vehiclePhysBoxes ?? new TriggerNotify[0]).Select(b =>
            {
                if (b == null) return null;
                var x = Out.Obj();
                x["active"] = b.gameObject.activeInHierarchy;
                x["enabled"] = b.enabled;
                var c = b.GetComponent<Collider>();
                if (c != null) x["worldBits"] = Bits(c.transform.position, c.transform.rotation);
                x["chain"] = DoorPoseDump.Chain(d.transform, b.transform);
                return (object)x;
            }).ToList();
            // only frames where something changed (flags, a box's state or pose)
            var key = f["flags"] + "|" + string.Join(";", ((List<object>)f["boxes"]).Select(b => b is SortedDictionary<string, object> x ? $"{x["active"]},{x["enabled"]},{(x.TryGetValue("worldBits", out var w) ? w : "")}" : "-"));
            if (key == r.Last) return;
            r.Last = key;
            r.Frames.Add(f);
        }

        /// <summary>
        /// Per animator state seen on layer 0 (keyed by fullPathHash): its length and speed, and the
        /// first/last frame times and normalizedTime bits, plus when the layer was in transition.
        /// </summary>
        private static void State(Run r, Door d, float t)
        {
            var a = d.model != null ? d.model.animator : null;
            if (a == null || !a.isActiveAndEnabled || !d.HasFlag(BaseEntity.Flags.Busy)) return;
            var s = a.GetCurrentAnimatorStateInfo(0);
            var k = s.fullPathHash.ToString();
            if (!r.States.TryGetValue(k, out var o))
            {
                var n = Out.Obj();
                n["length"] = s.length;
                n["speed"] = s.speed;
                n["speedMultiplier"] = s.speedMultiplier;
                n["firstT"] = t;
                n["firstNormalized"] = s.normalizedTime;
                n["transitionT"] = new List<object>();
                r.States[k] = o = n;
            }
            var m = (SortedDictionary<string, object>)o;
            m["lastT"] = t;
            // the change's own frame still shows the old state: the animator updates after it
            if (t > (r.Closing ? r.ClosedAtT : 0f) && !a.IsInTransition(0))
            {
                r.Busy[s.fullPathHash] = s.length;
                if (r.Fraction < 0) Sample(r, d, s.normalizedTime);
            }
            m["lastNormalized"] = s.normalizedTime;
            if (a.IsInTransition(0))
            {
                var tr = (List<object>)m["transitionT"];
                if (tr.Count == 0) tr.Add(a.GetAnimatorTransitionInfo(0).duration);
                tr.Add(t);
            }
        }

        /// <summary>Door.OnObjects' interruption, after its blocker checks.</summary>
        private static void Interrupt(Door d)
        {
            var open = d.HasFlag(BaseEntity.Flags.Open);
            var reverse = d.HasFlag(BaseEntity.Flags.Reserved1);
            typeof(Door).GetMethod("ReverseDoorAnimation", Inst).Invoke(d, new object[] { open, reverse });
            d.SetOpen(!open, true);
            typeof(Door).GetMethod("StopCheckingForBlockages", Inst).Invoke(d, null);
        }

        private static string Bits(Vector3 p, Quaternion q)
        {
            var fs = new[] { p.x, p.y, p.z, q.x, q.y, q.z, q.w };
            return string.Join(" ", fs.Select(v => System.BitConverter.ToInt32(System.BitConverter.GetBytes(v), 0).ToString("x8")));
        }

        /// <summary>True once the runs are over and doorpush.json is written.</summary>
        public static bool Tick(Out o)
        {
            var t = Time.time - _start;
            foreach (var r in Live)
            {
                if (!r.Closed && t >= r.CloseAt && r.Door != null && !r.Door.IsDestroyed)
                {
                    r.Door.SetOpen(false);
                    r.Closed = true;
                    r.ClosedAtT = t;
                    r.Rec["closedAt"] = t;
                }
                if (!r.Interrupted && t >= r.InterruptAt && r.Door != null && !r.Door.IsDestroyed)
                {
                    Interrupt(r.Door);
                    r.Interrupted = true;
                    r.Rec["interruptedAt"] = t;
                }
                Read(r, t);
            }
            if (t < Seconds) return false;
            foreach (var r in Live) r.BusyAtEnd = r.Door != null && !r.Door.IsDestroyed && r.Door.HasFlag(BaseEntity.Flags.Busy);
            o.Write("doorpush.json", Prefabs, Prefabs.Count);
            var clips = Clips();
            o.Write("doorclips.json", clips, clips.Count);
            var boxes = Boxes();
            o.Write("doorboxes.json", boxes, boxes.Count);
            foreach (var r in Live) if (r.Door != null && !r.Door.IsDestroyed) r.Door.Kill();
            Live.Clear();
            ConVar.Server.stability = _stability;
            return true;
        }
    }
}
