using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// doorposes.json (docs/physics/PHYSICS.md § Door poses): each Door prefab spawned at the origin and
    /// its animator snapped to each end state the server can hold (<c>UpdateAnimationParameters(init:
    /// true)</c>: Update(0) + Update(20)): closed, open and, with <c>canReverseOpen</c>, open reversed
    /// (<c>Flags.Reserved1</c>). Per non-trigger collider: path, the bake's key (names with same-name
    /// occurrence, collider ordinal), layer, shape and, per state, whether it is enabled and the local TRS chain
    /// from the root's child down to its GameObject (the bake's <c>Part.chain</c>).
    /// </summary>
    internal static class DoorPoseDump
    {
        private const BindingFlags Inst = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;

        public static void DoorPoses(Out o)
        {
            var origin = new Vector3(0f, TerrainMeta.HeightMap != null ? TerrainMeta.HeightMap.GetHeight(Vector3.zero) : 0f, 0f);
            var snap = typeof(AnimatedBuildingBlock).GetMethod("UpdateAnimationParameters", Inst);
            var prefabs = new List<object>();
            var failed = Out.Obj();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null || go.GetComponent<Door>() == null) continue;
                Door d = null;
                try
                {
                    d = GameManager.server.CreateEntity(e.Key, origin, Quaternion.identity) as Door;
                    if (d == null) { failed[e.Key] = "not a Door entity"; continue; }
                    d.Spawn();
                    prefabs.Add(Prefab(e.Key, d, snap));
                }
                catch (Exception ex) { failed[e.Key] = ex.GetType().Name + ": " + ex.Message; }
                finally { if (d != null && !d.IsDestroyed) d.Kill(); }
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            tree["failed"] = failed;
            o.Write("doorposes.json", tree, prefabs.Count);
        }

        private static SortedDictionary<string, object> Prefab(string path, Door d, MethodInfo snap)
        {
            var anim = d.model != null ? d.model.GetType().GetField("animator")?.GetValue(d.model) : null;
            var initialized = anim?.GetType().GetProperty("isInitialized")?.GetValue(anim) as bool?;
            var colliders = d.GetComponentsInChildren<Collider>(true).Where(c => !c.isTrigger).ToList();
            var states = new List<(string, bool, bool)> { ("closed", false, false), ("open", true, false) };
            if (d.canReverseOpen) states.Add(("reverse", true, true));
            var recs = colliders.Select(c => Collider(d.transform, c)).ToList();
            // as Spawn left it (ServerInit's own snap, if the animator was initialized by then)
            for (var i = 0; i < colliders.Count; i++) recs[i]["spawn"] = Chain(d.transform, colliders[i].transform);
            foreach (var (name, open, reverse) in states)
            {
                Snap(d, snap, false, false);
                Snap(d, snap, open, reverse);
                for (var i = 0; i < colliders.Count; i++)
                {
                    var c = colliders[i];
                    var s = Out.Obj();
                    s["enabled"] = c.enabled && c.gameObject.activeInHierarchy;
                    s["chain"] = Chain(d.transform, c.transform);
                    ((SortedDictionary<string, object>)recs[i]["states"])[name] = s;
                }
            }
            Snap(d, snap, false, false);
            // loaded with Open, as PostServerLoad leaves it: after a nav-gate cache miss, then a hit
            Door.ClearNavGateCache();
            foreach (var name in new[] { "loadedFirst", "loadedCached" })
            {
                var l = GameManager.server.CreateEntity(path, d.transform.position, d.transform.rotation) as Door;
                if (l == null) continue;
                try
                {
                    l.SetFlagLocal(BaseEntity.Flags.Open, true);
                    Rust.Application.isLoadingSave = true;
                    try { l.Spawn(); }
                    finally { Rust.Application.isLoadingSave = false; }
                    l.PostServerLoad();
                    var lc = l.GetComponentsInChildren<Collider>(true).Where(c => !c.isTrigger).ToList();
                    for (var i = 0; i < lc.Count && i < recs.Count; i++)
                    {
                        var s = Out.Obj();
                        s["enabled"] = lc[i].enabled && lc[i].gameObject.activeInHierarchy;
                        s["chain"] = Chain(l.transform, lc[i].transform);
                        ((SortedDictionary<string, object>)recs[i]["states"])[name] = s;
                    }
                }
                finally { if (!l.IsDestroyed) l.Kill(); }
            }
            var rec = Out.Obj();
            rec["path"] = path;
            rec["prefabID"] = d.prefabID;
            rec["type"] = d.GetType().Name;
            rec["canReverseOpen"] = d.canReverseOpen;
            // reflection: Animator lives in UnityEngine.AnimationModule, which the mod doesn't reference
            rec["hasAnimator"] = anim is UnityEngine.Object a && a != null;
            rec["animatorInitializedAfterSpawn"] = initialized;
            rec["colliders"] = recs.Cast<object>().ToList();
            return rec;
        }

        /// <summary>The flags set locally, then the animator snapped to their end state.</summary>
        internal static void Snap(Door d, MethodInfo snap, bool open, bool reverse)
        {
            d.SetFlagLocal(BaseEntity.Flags.Reserved1, reverse);
            d.SetFlagLocal(BaseEntity.Flags.Open, open);
            snap?.Invoke(d, new object[] { true });
        }

        internal static SortedDictionary<string, object> Collider(Transform root, Collider c)
        {
            var r = Out.Obj();
            r["path"] = PathOf(root, c.transform);
            // the bake's key (RawPart::key): names, not sibling indices, since PreProcess strips client-only siblings
            r["names"] = Names(root, c.transform);
            r["ordinal"] = Array.IndexOf(c.GetComponents<Collider>(), c);
            r["type"] = c.GetType().Name;
            r["layer"] = c.gameObject.layer;
            switch (c)
            {
                case BoxCollider b:
                    r["center"] = V(b.center);
                    r["size"] = V(b.size);
                    break;
                case SphereCollider s:
                    r["center"] = V(s.center);
                    r["radius"] = s.radius;
                    break;
                case CapsuleCollider k:
                    r["center"] = V(k.center);
                    r["radius"] = k.radius;
                    r["height"] = k.height;
                    r["direction"] = k.direction;
                    break;
                case MeshCollider m:
                    r["convex"] = m.convex;
                    r["vertices"] = m.sharedMesh != null ? m.sharedMesh.vertexCount : -1;
                    break;
            }
            r["states"] = Out.Obj();
            return r;
        }

        /// <summary>Local TRS from the root's child down to <paramref name="t"/>; empty on the root.</summary>
        internal static List<object> Chain(Transform root, Transform t)
        {
            var chain = new List<object>();
            for (var x = t; x != null && x != root; x = x.parent)
            {
                var n = Out.Obj();
                n["p"] = V(x.localPosition);
                var q = x.localRotation;
                n["r"] = new[] { q.x, q.y, q.z, q.w };
                n["s"] = V(x.localScale);
                chain.Add(n);
            }
            chain.Reverse();
            return chain;
        }

        internal static string PathOf(Transform root, Transform t)
        {
            var parts = new List<string>();
            for (var x = t; x != null && x != root; x = x.parent) parts.Add(x.name);
            parts.Reverse();
            return string.Join("/", parts);
        }

        /// <summary>Per level from the root's child down: [name, earlier siblings with that name,
        /// all siblings with that name] (the total makes a stripped same-named sibling a mismatch).</summary>
        private static List<object> Names(Transform root, Transform t)
        {
            var levels = new List<object>();
            for (var x = t; x != null && x != root; x = x.parent)
            {
                int before = 0, all = 0;
                for (var j = 0; j < x.parent.childCount; j++)
                {
                    if (x.parent.GetChild(j).name != x.name) continue;
                    all++;
                    if (j < x.GetSiblingIndex()) before++;
                }
                levels.Add(new object[] { x.name, before, all });
            }
            levels.Reverse();
            return levels;
        }

        private static float[] V(Vector3 v) => new[] { v.x, v.y, v.z };
    }
}
