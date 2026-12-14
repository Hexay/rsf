using System;
using System.Collections.Generic;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>AccessTools.TypeByName's answers from one walk of the loaded types; its own walks them per lookup (~35 ms).</summary>
    internal static class TypeIndex
    {
        private static Dictionary<string, Type> _full, _short;

        public static Type Find(string name)
        {
            if (_full == null) Build();
            if (_full.TryGetValue(name, out var t) || _short.TryGetValue(name, out t)) return t;
            return Type.GetType(name, false);
        }

        private static void Build()
        {
            var full = new Dictionary<string, Type>();
            var brief = new Dictionary<string, Type>();
            foreach (var t in AccessTools.AllTypes())
            {
                if (t.FullName != null && !full.ContainsKey(t.FullName)) full[t.FullName] = t;
                if (!brief.ContainsKey(t.Name)) brief[t.Name] = t;
            }
            (_full, _short) = (full, brief);
        }
    }
}
