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

        /// `ent`: the networkable `this`, or for Gen2 AI parts (FSM states, transitions, components) their owner.
        public static BaseNetworkable OwnerOf(object o)
        {
            switch (o)
            {
                case BaseNetworkable n: return n;
                case Rust.Ai.Gen2.FSMStateBase s: return s.Owner;
                case Rust.Ai.Gen2.FSMTransitionBase t: return t.Owner;
                case UnityEngine.Component c when c.GetType().Namespace == "Rust.Ai.Gen2": return c.GetComponent<BaseNetworkable>();
                default: return null;
            }
        }
    }
}
