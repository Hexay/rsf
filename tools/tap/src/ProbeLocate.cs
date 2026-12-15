using System;
using System.Collections;
using System.Collections.Generic;
using System.Reflection;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Where a component node sits (docs/net/PROBES.md § Vectors, component nodes): its host entity
    /// (`GetComponentInParent&lt;BaseEntity&gt;`) and the member path from the host that reaches it,
    /// in `ProbeValue.Walk` syntax (`myAI.leftGun`, `~Type` for a component of the host's GameObject,
    /// `list.3`). Breadth-first over component-typed fields, so the shortest path wins.
    /// </summary>
    internal static class ProbeLocate
    {
        private const int MaxDepth = 3;

        /// Null too for a component without a native object (destroyed, or a plain `new` one), where the lookup throws.
        public static BaseEntity Host(Component c) => c is BaseNetworkable || !c ? null : c.GetComponentInParent<BaseEntity>();

        /// The path from `host` to `target`, or null when no component-typed member chain reaches it.
        public static string Path(BaseEntity host, Component target)
        {
            if (host == null || target == null) return null;
            var seen = new HashSet<object>(RefEq.Instance) { host };
            var level = new List<(object, string)> { (host, null) };
            for (var depth = 0; depth < MaxDepth && level.Count > 0; depth++)
            {
                var next = new List<(object, string)>();
                foreach (var (o, path) in level)
                    foreach (var (child, name) in Members(o, depth == 0))
                    {
                        if (child == null || !seen.Add(child)) continue;
                        var p = path == null ? name : path + "." + name;
                        if (ReferenceEquals(child, target)) return p;
                        next.Add((child, p));
                    }
                level = next;
            }
            return null;
        }

        /// Component-valued fields (and list items) of `o`, then for the host its GameObject's components.
        private static IEnumerable<(object, string)> Members(object o, bool host)
        {
            foreach (var f in FieldsOf(o.GetType()))
            {
                object v;
                try { v = f.GetValue(o); }
                catch { continue; }
                if (v is IList list)
                {
                    for (var i = 0; i < list.Count && i < ProbeValue.MaxItems; i++)
                        if (list[i] is Component c && !(c is BaseNetworkable)) yield return (c, f.Name + "." + i);
                }
                else if (v is Component c && !(c is BaseNetworkable)) yield return (c, f.Name);
            }
            if (host && o is Component hc)
                foreach (var c in hc.GetComponents<Component>())
                    if (!(c is BaseNetworkable) && c != null) yield return (c, "~" + c.GetType().FullName);
        }

        private static readonly Dictionary<Type, FieldInfo[]> Cache = new Dictionary<Type, FieldInfo[]>();

        private static FieldInfo[] FieldsOf(Type type)
        {
            if (Cache.TryGetValue(type, out var fs)) return fs;
            var list = new List<FieldInfo>();
            for (var t = type; t != null && t != typeof(MonoBehaviour); t = t.BaseType)
                foreach (var f in t.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly))
                    if (Holds(f.FieldType)) list.Add(f);
            return Cache[type] = list.ToArray();
        }

        /// A component type that is not an entity, or a list/array of one.
        private static bool Holds(Type t)
        {
            if (t.IsArray) t = t.GetElementType();
            else if (t.IsGenericType && typeof(IList).IsAssignableFrom(t) && t.GetGenericArguments().Length == 1) t = t.GetGenericArguments()[0];
            return typeof(Component).IsAssignableFrom(t) && !typeof(BaseNetworkable).IsAssignableFrom(t)
                && !typeof(Transform).IsAssignableFrom(t);
        }
    }
}
