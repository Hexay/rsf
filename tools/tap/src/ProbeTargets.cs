using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;

namespace Rsf.Tap
{
    /// What a probe binds to and whom its records name.
    internal static class ProbeTargets
    {
        /// Every subclass's declared override of `methods` (same name and parameters), as `Sub.Method`.
        public static IEnumerable<(string, MethodInfo)> Overrides(Type type, List<MethodInfo> methods)
        {
            Type[] all;
            try { all = type.Assembly.GetTypes(); }
            catch (ReflectionTypeLoadException ex) { all = ex.Types.Where(t => t != null).ToArray(); }
            foreach (var sub in all.Where(t => t.IsSubclassOf(type)))
                foreach (var m in methods)
                {
                    var ps = m.GetParameters().Select(p => p.ParameterType).ToArray();
                    var o = sub.GetMethod(m.Name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly, null, ps, null);
                    if (o != null && !o.IsAbstract) yield return (sub.FullName + "." + m.Name, o);
                }
        }

        /// `ent`: the networkable `this`, or for Gen2 AI parts (FSM states, transitions, components) and
        /// any `EntityComponent&lt;T&gt;` (NPCNetworking) their owner. Vector probes fall back to any other
        /// component's host (`ProbeLocate.Host`).
        public static BaseNetworkable OwnerOf(object o)
        {
            switch (o)
            {
                case BaseNetworkable n: return n;
                case Rust.Ai.Gen2.FSMStateBase s: return s.Owner;
                case Rust.Ai.Gen2.FSMTransitionBase t: return t.Owner;
                case UnityEngine.Component c when c.GetType().Namespace == "Rust.Ai.Gen2": return c.GetComponent<BaseNetworkable>();
                case BaseAIBrain b: return b.GetBaseEntity();
                case BaseNavigator n: return n.BaseEntity;
                case BaseAIBrain.BasicAIState s: return s.brain != null ? s.brain.GetBaseEntity() : null;
                case BaseAIEvent e: return e.Owner;
                case AIEvents ev: return OwnerOfEvents(ev);
                case AIBrainSenses se: return SensesOwner.GetValue(se) as BaseNetworkable;
                case EntityComponentBase ec: return BaseEntityOf(ec);
                default: return null;
            }
        }

        /// `EntityComponent<T>.baseEntity` without its lazy cache write (`UpdateBaseEntity`:
        /// `gameObject.ToBaseEntity() as T`); a bare EntityComponentBase has none (`GetBaseEntity` = null).
        private static BaseEntity BaseEntityOf(EntityComponentBase ec)
        {
            var t = HostType(ec.GetType());
            if (t == null || !ec || !ec.gameObject) return null;
            var e = UnityEngine.GameObjectEx.ToBaseEntity(ec.gameObject);
            return e != null && t.IsInstanceOfType(e) ? e : null;
        }

        private static readonly Dictionary<Type, Type> HostTypes = new Dictionary<Type, Type>();

        /// The `T` of the type's `EntityComponent<T>` base, else null.
        private static Type HostType(Type type)
        {
            if (HostTypes.TryGetValue(type, out var t)) return t;
            for (var b = type; b != null && t == null; b = b.BaseType)
                if (b.IsGenericType && b.GetGenericTypeDefinition() == typeof(EntityComponent<>)) t = b.GetGenericArguments()[0];
            return HostTypes[type] = t;
        }

        private static readonly FieldInfo SensesOwner = typeof(AIBrainSenses).GetField("owner", BindingFlags.Instance | BindingFlags.NonPublic);

        /// Entity slot 4 holds the owner (`AIEvents.Init`).
        private static BaseNetworkable OwnerOfEvents(AIEvents ev) => ev.Memory.Entity.Get(4);
    }
}
