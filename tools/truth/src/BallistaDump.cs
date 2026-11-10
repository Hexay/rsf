using System;
using System.Collections.Generic;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// components.json `BallistaNodes` for every BallistaGun (Cannon, Mortar): each Transform field
    /// the aim, ground/side checks and firing read, as paths into one node list (root→node chains
    /// with local TRS), plus <c>areaChecks</c> and the toggled <c>playerServerCollider</c>.
    /// </summary>
    internal static class BallistaDump
    {
        private const BindingFlags Declared = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;

        public static void Add(Ser ser, GameObject go, BallistaGun gun, List<object> comps)
        {
            var root = go.transform;
            var nodes = new List<Transform>();
            var refs = Out.Obj();
            void Note(string name, Transform t)
            {
                refs[name] = t != null ? VehicleDump.Path(t, root) : null;
                if (t != null) Chain(t, root, nodes);
            }
            Note("mountAnchor", gun.mountAnchor);
            Note("eyePositionOverride", gun.eyePositionOverride);
            Note("eyeCenterOverride", gun.eyeCenterOverride);
            var dismounts = new List<object>();
            foreach (var t in gun.dismountPositions ?? new Transform[0])
            {
                dismounts.Add(t != null ? VehicleDump.Path(t, root) : null);
                if (t != null) Chain(t, root, nodes);
            }
            refs["dismountPositions"] = dismounts;
            for (var type = gun.GetType(); type != null && typeof(BallistaGun).IsAssignableFrom(type); type = type.BaseType)
                foreach (var f in type.GetFields(Declared))
                {
                    if (f.FieldType == typeof(Transform)) Note(f.Name, (Transform)f.GetValue(gun));
                    else if (f.FieldType == typeof(Transform[]))
                    {
                        var list = new List<object>();
                        foreach (var t in (Transform[])f.GetValue(gun) ?? new Transform[0])
                        {
                            list.Add(t != null ? VehicleDump.Path(t, root) : null);
                            if (t != null) Chain(t, root, nodes);
                        }
                        refs[f.Name] = list;
                    }
                }

            var d = Out.Obj();
            d["$type"] = "BallistaNodes";
            d["transforms"] = refs;
            var areas = new List<object>();
            foreach (var b in (Bounds[])Field("areaChecks").GetValue(gun) ?? new Bounds[0]) areas.Add(ser.Value(b));
            d["areaChecks"] = areas;
            var cap = (CapsuleCollider)Field("playerServerCollider").GetValue(gun);
            if (cap != null)
            {
                Chain(cap.transform, root, nodes);
                var c = VehicleDump.Collider(ser, root, cap);
                c["localCenter"] = ser.Value(cap.center);
                c["layer"] = cap.gameObject.layer;
                c["$active"] = cap.gameObject.activeSelf;
                c["$path"] = VehicleDump.Path(cap.transform, root);
                d["playerServerCollider"] = c;
            }
            else d["playerServerCollider"] = null;
            var list2 = new List<object>();
            foreach (var t in nodes) list2.Add(Node(ser, t, root));
            d["nodes"] = list2;
            comps.Add(d);
        }

        private static FieldInfo Field(string name) =>
            typeof(BallistaGun).GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);

        /// <summary>Adds root…t to <paramref name="nodes"/>, parents first, each once.</summary>
        private static void Chain(Transform t, Transform root, List<Transform> nodes)
        {
            var chain = new List<Transform>();
            for (var n = t; n != null; n = n == root ? null : n.parent) chain.Add(n);
            chain.Reverse();
            foreach (var n in chain)
                if (!nodes.Contains(n)) nodes.Add(n);
        }

        private static SortedDictionary<string, object> Node(Ser ser, Transform t, Transform root)
        {
            var d = Out.Obj();
            d["path"] = VehicleDump.Path(t, root);
            d["parent"] = t == root ? null : VehicleDump.Path(t.parent, root);
            d["localPosition"] = ser.Value(t.localPosition);
            d["localRotation"] = ser.Value(t.localRotation);
            d["localScale"] = ser.Value(t.localScale);
            return d;
        }
    }
}
