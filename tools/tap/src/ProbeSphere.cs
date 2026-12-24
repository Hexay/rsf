using System;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// A vector probe's `sphere` (docs/net/PROBES.md § Vectors): the entities of a type in the grid cells
    /// `Query.Server.GetInSphere` walks round `this`, in the grid's own order and before its distance check.
    /// They join the graph; `s` lists their net ids under `Query.Server[Type]`.
    /// </summary>
    internal sealed class ProbeSphere
    {
        public readonly string Key;
        private readonly Type _type;
        private readonly string[] _radius;

        private ProbeSphere(Type type, string[] radius)
        {
            (_type, _radius) = (type, radius);
            Key = $"Query.Server[{type.Name}]";
        }

        public static ProbeSphere Bind(string[] spec)
        {
            if (spec.Length == 0) return null;
            var type = spec.Length == 2 ? TypeIndex.Find(spec[0]) : null;
            if (type == null || !typeof(BaseEntity).IsAssignableFrom(type)) throw new FormatException("probes: sphere wants [\"<entity type>\", \"<radius member>\"]");
            return new ProbeSphere(type, spec[1].Split('.'));
        }

        public List<BaseEntity> Walk(object self)
        {
            var all = new List<BaseEntity>();
            if (self is BaseEntity e && ProbeValue.Walk(e, _radius, 0) is float radius)
                BaseEntity.Query.Server.GetInSphere(e.transform.position, radius, all, BaseEntity.Query.DistanceCheckType.None);
            return all.Where(_type.IsInstanceOfType).ToList();
        }

        /// The by-value `List` params a `sphere` probe's fn fills, by position: read after the call.
        public static (string, int)[] Filled(System.Reflection.MethodInfo m) =>
            m.GetParameters().Where(p => p.ParameterType.IsGenericType && p.ParameterType.GetGenericTypeDefinition() == typeof(List<>))
                .Select(p => (p.Name, p.Position)).ToArray();
    }
}
