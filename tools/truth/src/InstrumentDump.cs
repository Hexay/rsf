using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// instruments.json: per entity prefab (path, <c>prefabID</c>) with an <c>InstrumentKeyController</c>, each one
    /// (GetComponentsInChildren order) with its <c>Bindings</c> asset name and <c>NotePlayedStatName</c>, and the
    /// path of the controller the entity's <c>InstrumentTool</c>/<c>StaticInstrument.KeyController</c> names.
    /// </summary>
    internal static class InstrumentDump
    {
        public static void Prefabs(Out o)
        {
            var prefabs = Out.Obj();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null) continue;
                var list = new List<object>();
                foreach (var k in go.GetComponentsInChildren<InstrumentKeyController>(true))
                {
                    var r = Out.Obj();
                    r["$path"] = Path(go.transform, k.transform);
                    r["bindings"] = k.Bindings != null ? k.Bindings.name : null;
                    r["notePlayedStatName"] = k.Bindings != null ? k.Bindings.NotePlayedStatName : null;
                    list.Add(r);
                }
                if (list.Count == 0) continue;
                var tool = go.GetComponent<InstrumentTool>();
                var stat = go.GetComponent<StaticInstrument>();
                var kc = tool != null ? tool.KeyController : stat != null ? stat.KeyController : null;
                var entry = Out.Obj();
                entry["prefabID"] = e.Value;
                entry["keyController"] = kc != null ? Path(go.transform, kc.transform) : null;
                entry["controllers"] = list;
                prefabs[e.Key] = entry;
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            o.Write("instruments.json", tree, prefabs.Count);
        }

        private static string Path(Transform root, Transform t)
        {
            var parts = new List<string>();
            for (; t != null && t != root; t = t.parent) parts.Add(t.name);
            parts.Reverse();
            return string.Join("/", parts);
        }
    }
}
