using System;
using System.Collections.Generic;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// heli.json: the patrol helicopter prefab's server-side components (docs/server/HELI.md) —
    /// every scalar/vector field PatrolHelicopterAI, its two HelicopterTurrets and
    /// AIHelicopterAnimation declare (floats as hex bits, GameObjectRefs as paths), and the local
    /// pose chain (root's child first) of each GameObject/Transform those and PatrolHelicopter
    /// reference (muzzles, rocket tubes, rotor pivot), for a bit-exact TransformPoint.
    /// </summary>
    internal static class HeliDump
    {
        private const string Path = "assets/prefabs/npc/patrol helicopter/patrolhelicopter.prefab";

        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        private static List<object> Q(Quaternion q) => new List<object> { H(q.x), H(q.y), H(q.z), H(q.w) };

        public static void Heli(Out o)
        {
            var go = Game.Prefab(Path);
            var root = Out.Obj();
            if (go != null)
            {
                var transforms = Out.Obj();
                root["ai"] = Fields(go.GetComponent<PatrolHelicopterAI>(), go.transform, transforms);
                root["anim"] = Fields(go.GetComponent<AIHelicopterAnimation>(), go.transform, transforms);
                var ai = go.GetComponent<PatrolHelicopterAI>();
                root["leftGun"] = Fields(ai.leftGun, go.transform, transforms);
                root["rightGun"] = Fields(ai.rightGun, go.transform, transforms);
                var heli = go.GetComponent<PatrolHelicopter>();
                root["heli"] = Fields(heli, go.transform, transforms);
                root["transforms"] = transforms;
                root["gibs"] = Gibs(heli);
            }
            o.Write("heli.json", root, go == null ? 0 : 1);
        }

        internal static SortedDictionary<string, object> Fields(object c, Transform root, SortedDictionary<string, object> transforms)
        {
            var r = Out.Obj();
            if (c == null) return r;
            foreach (var f in c.GetType().GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly))
            {
                var v = f.GetValue(c);
                switch (v)
                {
                    case float x: r[f.Name] = H(x); break;
                    case int x: r[f.Name] = x; break;
                    case bool x: r[f.Name] = x; break;
                    case Enum x: r[f.Name] = Convert.ToInt32(x); break;
                    case Vector3 x: r[f.Name] = V(x); break;
                    case Quaternion x: r[f.Name] = Q(x); break;
                    case GameObjectRef x: r[f.Name] = x.resourcePath; break;
                    case GameObject x when x != null: Chain(x.transform, root, transforms); r[f.Name] = x.name; break;
                    case Transform x when x != null: Chain(x, root, transforms); r[f.Name] = x.name; break;
                }
            }
            return r;
        }

        /// <summary>ServerGib.CreateGibs' pieces: each gib source MeshRenderer's local pose, in order.</summary>
        private static List<object> Gibs(PatrolHelicopter heli)
        {
            var r = new List<object>();
            var src = heli?.servergibs?.Get()?.GetComponent<ServerGib>()?._gibSource;
            if (src == null) return r;
            foreach (var m in src.GetComponentsInChildren<MeshRenderer>(includeInactive: true))
            {
                var l = Out.Obj();
                l["name"] = m.name;
                l["position"] = V(m.transform.localPosition);
                l["rotation"] = Q(m.transform.localRotation);
                r.Add(l);
            }
            return r;
        }

        private static void Chain(Transform t, Transform root, SortedDictionary<string, object> transforms) =>
            transforms[t.name] = ChainOf(t, root);

        /// <summary>The local poses from below <paramref name="root"/> down to <paramref name="t"/>.</summary>
        internal static List<object> ChainOf(Transform t, Transform root)
        {
            var chain = new List<object>();
            for (var n = t; n != null && n != root; n = n.parent)
            {
                var l = Out.Obj();
                l["name"] = n.name;
                l["position"] = V(n.localPosition);
                l["rotation"] = Q(n.localRotation);
                l["scale"] = V(n.localScale);
                chain.Insert(0, l);
            }
            return chain;
        }
    }
}
