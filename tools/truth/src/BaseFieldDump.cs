using System;
using System.Collections.Generic;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// basefields.json: per entity prefab, the serialized fields BaseNetworkable and BaseEntity declare
    /// (enableSaving, syncPosition, flags, parentBone, …). entities.json `fields` stop at BaseEntity
    /// (Ser.Stops), so these are in no other dump. Same field filter and value forms as Ser.
    /// fieldposes.json: per entity prefab, every serialized Component- or GameObject-typed (since truthdata7) field (and array element)
    /// of the entity's own types, as the target's path and pose relative to the prefab root (bits),
    /// plus the shape of the target collider, or of its GameObject's first collider (`collider` names its
    /// type): center/size, center/radius, center/radius/height/direction. References outside the prefab are left out.
    /// </summary>
    internal static class BaseFieldDump
    {
        private static readonly Type[] BaseTypes = { typeof(BaseNetworkable), typeof(BaseEntity) };

        public static void BaseFields(Out o)
        {
            var ser = new Ser(maxDepth: 2, maxList: 64);
            var fields = new List<FieldInfo>();
            foreach (var t in BaseTypes)
                foreach (var f in t.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly))
                    if (!f.IsNotSerialized && !f.Name.Contains("<") && (f.IsPublic || f.IsDefined(typeof(SerializeField), false)))
                        fields.Add(f);
            var list = new List<object>();
            foreach (var e in Game.Entities())
            {
                var ent = Game.Prefab(e.Key)?.GetComponent<BaseEntity>();
                if (ent == null) continue;
                var vals = Out.Obj();
                foreach (var f in fields)
                {
                    object v;
                    try { v = ser.Value(f.GetValue(ent)); }
                    catch (Exception ex) { v = "<error: " + ex.GetType().Name + ">"; }
                    vals[f.Name] = v;
                }
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                rec["fields"] = vals;
                list.Add(rec);
            }
            var tree = Out.Obj();
            tree["prefabs"] = list;
            o.Write("basefields.json", tree, list.Count);
        }

        public static void FieldPoses(Out o)
        {
            var list = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var ent = go?.GetComponent<BaseEntity>();
                if (ent == null) continue;
                var root = go.transform;
                var poses = Out.Obj();
                foreach (var f in Ser.FieldsOf(ent.GetType()))
                {
                    object v;
                    try { v = f.GetValue(ent); }
                    catch { continue; }
                    // a reference outside the prefab (an ItemDefinition asset, …) has no root-relative pose
                    if (v is Component c) { if (c != null && c.transform.IsChildOf(root)) poses[f.Name] = Pose(c, root); }
                    else if (v is GameObject g) { if (g != null && g.transform.IsChildOf(root)) poses[f.Name] = Pose(g.transform, root); }
                    else if (v is Component[] arr && typeof(Component).IsAssignableFrom(f.FieldType.GetElementType()))
                    {
                        var items = new List<object>();
                        foreach (var x in arr) items.Add(x != null && x.transform.IsChildOf(root) ? Pose(x, root) : null);
                        poses[f.Name] = items;
                    }
                    else if (v is GameObject[] gos)
                    {
                        var items = new List<object>();
                        foreach (var x in gos) items.Add(x != null && x.transform.IsChildOf(root) ? Pose(x.transform, root) : null);
                        poses[f.Name] = items;
                    }
                }
                if (poses.Count == 0) continue;
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                rec["fields"] = poses;
                list.Add(rec);
            }
            var tree = Out.Obj();
            tree["prefabs"] = list;
            o.Write("fieldposes.json", tree, list.Count);
        }

        internal static object Pose(Component c, Transform root)
        {
            if (c == null) return null;
            var t = c.transform;
            var d = Out.Obj();
            d["type"] = c.GetType().Name;
            d["path"] = VehicleDump.Path(t, root);
            d["activeSelf"] = t.gameObject.activeSelf;
            d["localPosition"] = WorldBoundsDump.V(root.InverseTransformPoint(t.position));
            d["localRotation"] = WorldBoundsDump.Q(Quaternion.Inverse(root.rotation) * t.rotation);
            d["lossyScale"] = WorldBoundsDump.V(t.lossyScale);
            // a trigger component (PlayerDetectionTrigger, …): its GameObject's first collider
            var col = c as Collider ?? c.GetComponent<Collider>();
            if (col != null) d["collider"] = col.GetType().Name;
            switch (col)
            {
                case BoxCollider b:
                    d["center"] = WorldBoundsDump.V(b.center);
                    d["size"] = WorldBoundsDump.V(b.size);
                    break;
                case SphereCollider s:
                    d["center"] = WorldBoundsDump.V(s.center);
                    d["radius"] = WorldBoundsDump.Bits(s.radius);
                    break;
                case CapsuleCollider k:
                    d["center"] = WorldBoundsDump.V(k.center);
                    d["radius"] = WorldBoundsDump.Bits(k.radius);
                    d["height"] = WorldBoundsDump.Bits(k.height);
                    d["direction"] = k.direction;
                    break;
            }
            return d;
        }
    }
}
