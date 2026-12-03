using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Events;

namespace Rsf.Truth
{
    /// <summary>
    /// components.json <c>EntityFlag_Toggle</c> records: fields (flag, flagCheck, notFlag, runServerside, the
    /// UnityEvents' persistent calls), <c>$path</c>, <c>$inactiveSelf</c>, and per event the calls' targets as
    /// prefab paths (<c>$onFlagEnabled</c> / <c>$onFlagDisabled</c>: <c>{path, type, method, mode, callState,
    /// bool, int, float, string}</c> in call order; the fields name targets only by <c>Type:name</c> and cut the
    /// arguments at the serializer's depth).
    /// </summary>
    internal static class FlagToggleDump
    {
        public static void Add(Ser ser, GameObject go, List<object> comps)
        {
            foreach (var t in go.GetComponentsInChildren<EntityFlag_Toggle>(true))
            {
                var d = ser.Expand(t);
                d["$path"] = VehicleDump.Path(t.transform, go.transform);
                d["$inactiveSelf"] = VehicleDump.InactiveSelf(t.transform, go.transform);
                d["$enabled"] = t.enabled;
                d["$onFlagEnabled"] = Calls(go.transform, t, "onFlagEnabled");
                d["$onFlagDisabled"] = Calls(go.transform, t, "onFlagDisabled");
                comps.Add(d);
            }
        }

        private static List<object> Calls(Transform root, EntityFlag_Toggle t, string field)
        {
            var list = new List<object>();
            var f = typeof(EntityFlag_Toggle).GetField(field, System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
            if (!(f?.GetValue(t) is UnityEventBase e)) return list;
            var calls = Get(Get(e, "m_PersistentCalls"), "m_Calls") as System.Collections.IList;
            for (var i = 0; i < e.GetPersistentEventCount(); i++)
            {
                var target = e.GetPersistentTarget(i);
                var tr = target is Component c ? c.transform : target is GameObject g ? g.transform : null;
                var call = calls != null && i < calls.Count ? calls[i] : null;
                var args = Get(call, "m_Arguments");
                list.Add(new SortedDictionary<string, object>(System.StringComparer.Ordinal)
                {
                    ["path"] = tr != null && tr.IsChildOf(root) ? VehicleDump.Path(tr, root) : null,
                    ["type"] = target != null ? target.GetType().Name : null,
                    ["method"] = e.GetPersistentMethodName(i),
                    ["mode"] = Get(call, "m_Mode")?.ToString(),
                    ["callState"] = Get(call, "m_CallState")?.ToString(),
                    ["bool"] = Get(args, "m_BoolArgument"),
                    ["int"] = Get(args, "m_IntArgument"),
                    ["float"] = Get(args, "m_FloatArgument"),
                    ["string"] = Get(args, "m_StringArgument"),
                });
            }
            return list;
        }

        // private fields of a base class (UnityEventBase.m_PersistentCalls) only show on that type
        private static object Get(object o, string field)
        {
            for (var t = o?.GetType(); t != null; t = t.BaseType)
            {
                var f = t.GetField(field, System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.DeclaredOnly);
                if (f != null) return f.GetValue(o);
            }
            return null;
        }
    }
}
