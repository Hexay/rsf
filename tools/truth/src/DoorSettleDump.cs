using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// doorsettle.json: where a Door's colliders sit over time with no flag change after it comes
    /// into being (docs/physics/PHYSICS.md § Door poses): each Door prefab spawned shut ("spawn") and
    /// spawned as a save load does with Open set ("load": <c>isLoadingSave</c> across Spawn, then
    /// PostServerLoad). Per instance and collider, the local chain right after, 3 frames after and
    /// <see cref="Seconds"/> after, with the animator's <c>isInitialized</c>/<c>enabled</c>. Runs over
    /// frames: <see cref="Tick"/> from ServerMgr.Update until done.
    /// </summary>
    internal static class DoorSettleDump
    {
        public const float Seconds = 2.5f;
        private static readonly List<Probe> Live = new List<Probe>();
        private static int _frame;
        private static float _start;

        private sealed class Probe
        {
            public string Path, Mode;
            public Door Door;
            public List<Collider> Colliders;
            public SortedDictionary<string, object> Rec;
        }

        public static bool Pending => Live.Count > 0;

        public static void Start(Out o)
        {
            var i = 0;
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null || go.GetComponent<Door>() == null) continue;
                // load first: Door.InitializeNavGate measures the first instance per prefab only
                foreach (var mode in new[] { "load", "spawn" })
                {
                    var x = 100f + 6f * (i % 40);
                    var z = 300f + 6f * (i / 40);
                    i++;
                    Add(e.Key, mode, new Vector3(x, TerrainMeta.HeightMap.GetHeight(new Vector3(x, 0f, z)), z), Quaternion.identity);
                }
            }
            // door 1645's saved pose in the regress windows (building-demolish-s1, inv5-beartrap-s31)
            const string site = "assets/bundled/prefabs/static/door.hinged.industrial_a_c.prefab";
            var sitePos = new Vector3(712.8871f, 4.914f, -650.1745f);
            Add(site, "site-spawn", sitePos, Quaternion.Euler(0f, 76.244415f, 0f));
            Add(site, "site-load", sitePos, Quaternion.Euler(0f, 76.244415f, 0f));
            _frame = 0;
            _start = Time.realtimeSinceStartup;
        }

        /// <summary>A Door at the pose, spawned shut or ("load" in the mode) as a save load with Open.</summary>
        private static void Add(string path, string mode, Vector3 at, Quaternion rot)
        {
            if (!(GameManager.server.CreateEntity(path, at, rot) is Door d)) return;
            if (mode.EndsWith("load"))
            {
                d.SetFlagLocal(BaseEntity.Flags.Open, true);
                Rust.Application.isLoadingSave = true;
                try { d.Spawn(); }
                finally { Rust.Application.isLoadingSave = false; }
                d.PostServerLoad();
            }
            else d.Spawn();
            var p = new Probe { Path = path, Mode = mode, Door = d, Colliders = d.GetComponentsInChildren<Collider>(true).Where(c => !c.isTrigger).ToList(), Rec = Out.Obj() };
            p.Rec["path"] = path;
            p.Rec["prefabID"] = d.prefabID;
            p.Rec["mode"] = mode;
            p.Rec["readings"] = new List<object>();
            Read(p, "after");
            Live.Add(p);
        }

        private static void Read(Probe p, string when)
        {
            var r = Out.Obj();
            r["when"] = when;
            ((List<object>)p.Rec["readings"]).Add(r);
            // a door can destroy itself between readings (ground checks)
            if (p.Door == null || p.Door.IsDestroyed) { r["destroyed"] = true; return; }
            var anim = p.Door.model != null ? p.Door.model.GetType().GetField("animator")?.GetValue(p.Door.model) : null;
            r["flags"] = (int)p.Door.flags;
            r["rootBits"] = Bits(p.Door.transform.position, p.Door.transform.rotation);
            r["initialized"] = anim?.GetType().GetProperty("isInitialized")?.GetValue(anim);
            r["enabled"] = anim?.GetType().GetProperty("enabled")?.GetValue(anim);
            r["colliders"] = p.Colliders.Select(c =>
            {
                if (c == null) return null;
                var s = Out.Obj();
                s["path"] = DoorPoseDump.PathOf(p.Door.transform, c.transform);
                s["chain"] = DoorPoseDump.Chain(p.Door.transform, c.transform);
                var t = c.transform;
                s["worldBits"] = Bits(t.position, t.rotation, t.lossyScale);
                var center = c is BoxCollider b ? b.center : c is SphereCollider sp ? sp.center : c is CapsuleCollider k ? k.center : Vector3.zero;
                s["centerBits"] = Bits(t.TransformPoint(center));
                return (object)s;
            }).ToList();
        }

        /// <summary>Vectors and quaternions as f32 bit patterns (hex), xyz(w) in order.</summary>
        private static string Bits(Vector3 p, Quaternion? r = null, Vector3? s = null)
        {
            var fs = new List<float> { p.x, p.y, p.z };
            if (r is Quaternion q) fs.AddRange(new[] { q.x, q.y, q.z, q.w });
            if (s is Vector3 v) fs.AddRange(new[] { v.x, v.y, v.z });
            return string.Join(" ", fs.Select(f => System.BitConverter.ToInt32(System.BitConverter.GetBytes(f), 0).ToString("x8")));
        }

        /// <summary>True once every reading is taken and doorsettle.json is written.</summary>
        public static bool Tick(Out o)
        {
            _frame++;
            var late = Time.realtimeSinceStartup - _start >= Seconds;
            if (_frame != 3 && !late) return false;
            foreach (var p in Live) Read(p, late ? "late" : "frame3");
            if (!late) return false;
            o.Write("doorsettle.json", Live.Select(p => (object)p.Rec).ToList(), Live.Count);
            foreach (var p in Live) if (p.Door != null && !p.Door.IsDestroyed) p.Door.Kill();
            Live.Clear();
            return true;
        }
    }
}
