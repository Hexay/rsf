using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;

namespace Rsf.Tap
{
    /// <summary>
    /// Methods whose IL calls a method matching a predicate: a byte scan for call/callvirt/newobj
    /// tokens (a stray match inside another operand only costs a no-op patch). Open generics skipped.
    /// </summary>
    internal static class IlScan
    {
        public static IEnumerable<MethodBase> Callers(Assembly asm, Func<MethodBase, bool> target, Func<Type, bool> skipType = null)
        {
            Type[] types;
            try { types = asm.GetTypes(); }
            catch (ReflectionTypeLoadException ex) { types = ex.Types.Where(t => t != null).ToArray(); }
            var hit = new Dictionary<int, bool>();
            const BindingFlags all = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
            foreach (var t in types)
            {
                if (t.ContainsGenericParameters || (skipType != null && skipType(t))) continue;
                IEnumerable<MethodBase> methods;
                try { methods = t.GetMethods(all).Cast<MethodBase>().Concat(t.GetConstructors(all)).ToArray(); }
                catch { continue; }
                foreach (var m in methods)
                {
                    if (m.IsAbstract || m.ContainsGenericParameters) continue;
                    byte[] il;
                    try { il = m.GetMethodBody()?.GetILAsByteArray(); }
                    catch { continue; }
                    if (il != null && References(m.Module, il, hit, target)) yield return m;
                }
            }
        }

        private static bool References(Module module, byte[] il, Dictionary<int, bool> hit, Func<MethodBase, bool> target)
        {
            for (var i = 0; i + 4 < il.Length; i++)
            {
                var op = il[i];
                if (op != 0x28 && op != 0x6F && op != 0x73) continue;
                var token = BitConverter.ToInt32(il, i + 1);
                var table = token >> 24;
                if (table != 0x0A && table != 0x06) continue;
                if (!hit.TryGetValue(token, out var yes))
                {
                    try { yes = target(module.ResolveMethod(token)); }
                    catch { yes = false; }
                    hit[token] = yes;
                }
                if (yes) return true;
            }
            return false;
        }
    }
}
