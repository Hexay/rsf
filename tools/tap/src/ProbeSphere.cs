using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// A vector probe's `sphere` (docs/net/PROBES.md § Vectors): the entities a call finds in a grid round it, in the
    /// grid's own order and before its distance check. They join the graph; `s` lists their net ids under <see cref="Key"/>.
    /// </summary>
    internal sealed class ProbeSphere
    {
        private const string Grid = "grid";
        public readonly string Key;
        private readonly Func<object, object[], IEnumerable<BaseEntity>> _walk;

        private ProbeSphere(string key, Func<object, object[], IEnumerable<BaseEntity>> walk)
        {
            (Key, _walk) = (key, walk);
        }

        public static ProbeSphere Bind(string[] spec)
        {
            if (spec.Length == 0) return null;
            if (spec[0] == Grid) return BindGrid(spec);
            var type = spec.Length == 2 ? TypeIndex.Find(spec[0]) : null;
            if (type == null || !typeof(BaseEntity).IsAssignableFrom(type)) throw new FormatException("probes: sphere wants [\"<entity type>\", \"<radius member>\"]");
            var radius = spec[1].Split('.');
            return new ProbeSphere($"Query.Server[{type.Name}]", (self, _) => InSphere(self, radius).Where(type.IsInstanceOfType));
        }

        public List<BaseEntity> Walk(object self, object[] args) => _walk(self, args).ToList();

        private static List<BaseEntity> InSphere(object self, string[] member)
        {
            var all = new List<BaseEntity>();
            if (self is BaseEntity e && ProbeValue.Walk(e, member, 0) is float radius)
                BaseEntity.Query.Server.GetInSphere(e.transform.position, radius, all, BaseEntity.Query.DistanceCheckType.None);
            return all;
        }

        private static ProbeSphere BindGrid(string[] spec)
        {
            var get = spec.Length >= 2 ? ProbeValue.Static(spec[1]) : null;
            var expand = 0f;
            if (get == null || spec.Length > 3 || spec.Length == 3 && !float.TryParse(spec[2], NumberStyles.Float, CultureInfo.InvariantCulture, out expand))
                throw new FormatException("probes: sphere wants [\"grid\", \"<static SparseGrid>\"] or, for a fn with a Bounds param, [\"grid\", \"<static>\", \"<expand>\"]");
            return new ProbeSphere(spec[1], (self, args) => InGrid(get(), self, args, spec.Length == 3 ? expand : (float?)null));
        }

        private static IEnumerable<BaseEntity> InGrid(object grid, object self, object[] args, float? expand)
        {
            var found = (IList)Activator.CreateInstance(typeof(List<>).MakeGenericType(grid.GetType().GetGenericArguments()));
            if (expand is float by)
            {
                var region = (Bounds)args.First(a => a is Bounds);
                region.Expand(by);
                AccessTools.Method(grid.GetType(), "GetInBounds").Invoke(grid, new object[] { region, found });
            }
            else if (self is Component c && (c as BaseEntity ?? ProbeLocate.Host(c)) is BaseEntity host)
                AccessTools.Method(grid.GetType(), "GetNeighboors").Invoke(grid, new object[] { host.transform.position, found });
            return found.Cast<Component>().Select(x => x as BaseEntity ?? ProbeLocate.Host(x)).Where(x => x);
        }

        /// The by-value `List` params a `sphere` probe's fn fills, by position: read after the call.
        public static (string, int)[] Filled(System.Reflection.MethodInfo m) =>
            m.GetParameters().Where(p => p.ParameterType.IsGenericType && p.ParameterType.GetGenericTypeDefinition() == typeof(List<>))
                .Select(p => (p.Name, p.Position)).ToArray();
    }
}
