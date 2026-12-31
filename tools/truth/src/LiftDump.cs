using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// <c>liftclips.json</c> (over frames): each Lift prefab spawned alone and sent up once (<c>MoveUp</c>), until its
    /// own <c>MoveDown</c> has ended. Per <c>Busy</c> run the animator state's length, and per frame of it the
    /// normalizedTime and <c>triggerBone</c>'s pose under the lift.
    /// </summary>
    internal static class LiftDump
    {
        private const BindingFlags Inst = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;
        private const float Limit = 90f;
        private const float Step = 0.05f;

        private class Run
        {
            public Lift Lift;
            public Transform Bone;
            public bool Sent;
            public float Seen;
            public SortedDictionary<string, object> Rec = Out.Obj();
        }

        private static readonly List<Run> Live = new List<Run>();
        private static float _started;

        public static bool Pending => Live.Count > 0;

        public static void Start(Out o)
        {
            _started = Time.time;
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null || go.GetComponent<Lift>() == null) continue;
                var at = new Vector3(100f + 20f * Live.Count, 200f, 500f);
                if (!(GameManager.server.CreateEntity(e.Key, at, Quaternion.identity) is Lift l)) continue;
                l.Spawn();
                foreach (var g in l.GetComponentsInChildren<GroundWatch>(true)) Object.Destroy(g);
                foreach (var g in l.GetComponentsInChildren<DestroyOnGroundMissing>(true)) Object.Destroy(g);
                var bone = l.children.Select(c => c.transform.parent).FirstOrDefault(p => p != null);
                var r = new Run { Lift = l, Bone = bone };
                var child = l.children.FirstOrDefault(c => c.GetComponentInChildren<TriggerParent>() != null);
                if (child != null)
                {
                    var b = child.GetComponentInChildren<TriggerParent>().GetComponent<Collider>().bounds;
                    var c = b.center - child.transform.position;
                    r.Rec["trigger"] = child.prefabID;
                    r.Rec["bone"] = child.parentBone;
                    // the lift and its bone stand unturned here
                    r.Rec["cabin"] = new[] { c.x, c.y, c.z, b.size.x, b.size.y, b.size.z }.Select(Bits).ToList();
                }
                r.Rec["path"] = e.Key;
                r.Rec["prefabID"] = l.prefabID;
                r.Rec["resetDelay"] = l.resetDelay;
                r.Rec["rest"] = Pose(r);
                r.Rec["open"] = Out.Obj();
                r.Rec["close"] = Out.Obj();
                Live.Add(r);
            }
        }

        private static List<string> Pose(Run r)
        {
            if (r.Bone == null) return null;
            var root = r.Lift.transform;
            var p = root.InverseTransformPoint(r.Bone.position);
            var q = Quaternion.Inverse(root.rotation) * r.Bone.rotation;
            return new[] { p.x, p.y, p.z, q.x, q.y, q.z, q.w }.Select(Bits).ToList();
        }

        private static string Bits(float f) => System.BitConverter.ToUInt32(System.BitConverter.GetBytes(f), 0).ToString("x8");

        private static void Frame(Run r)
        {
            var busy = r.Lift.HasFlag(BaseEntity.Flags.Busy);
            var open = r.Lift.HasFlag(BaseEntity.Flags.Open);
            var rec = (SortedDictionary<string, object>)r.Rec[open ? "open" : "close"];
            if (busy)
            {
                var a = r.Lift.model.animator;
                var s = a.GetCurrentAnimatorStateInfo(0);
                if (!rec.ContainsKey("busyFrom")) { rec["busyFrom"] = Time.time; rec["frames"] = new List<object>(); }
                rec["length"] = s.length;
                // the change's own frames still show the old state, past its end
                if (s.normalizedTime > 1f || Time.time - r.Seen < Step) return;
                r.Seen = Time.time;
                ((List<object>)rec["frames"]).Add(new object[] { Bits(s.normalizedTime), Pose(r) });
            }
            else if (rec.ContainsKey("busyFrom") && !rec.ContainsKey("busyTo"))
            {
                rec["busyTo"] = Time.time;
                rec["end"] = Pose(r);
            }
        }

        public static bool Tick(Out o)
        {
            var t = Time.time - _started;
            foreach (var r in Live.Where(r => r.Lift != null && !r.Lift.IsDestroyed))
            {
                if (!r.Sent && t > 2f)
                {
                    typeof(Lift).GetMethod("MoveUp", Inst).Invoke(r.Lift, null);
                    r.Sent = true;
                }
                if (r.Sent) Frame(r);
            }
            var done = Live.All(r => ((SortedDictionary<string, object>)r.Rec["close"]).ContainsKey("busyTo"));
            if (!done && t < Limit) return false;
            var all = Live.Select(r => (object)r.Rec).ToList();
            o.Write("liftclips.json", all, all.Count);
            foreach (var r in Live.Where(r => r.Lift != null && !r.Lift.IsDestroyed)) r.Lift.Kill();
            Live.Clear();
            return true;
        }
    }
}
