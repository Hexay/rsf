using System.Collections.Generic;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// visgrid.json `grids`: every NetworkVisibilityGrid object (inactive too), sorted by `$path` (its
    /// hierarchy path), with its serialized fields (`fields`, Ser rules) and `$live` (it is
    /// Net.sv.visibility's provider, the one the server uses). Awake reads the fields as set in the
    /// scene, not the class defaults (e.g. switchTolerance 16, not 20); no code writes them.
    /// </summary>
    internal static class VisGridDump
    {
        public static void VisGrid(Out o)
        {
            var manager = Network.Net.sv?.visibility;
            var live = manager?.GetType().GetField("provider", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public)?.GetValue(manager);
            var ser = new Ser(maxDepth: 1);
            var list = new List<object>();
            foreach (var g in Object.FindObjectsByType<NetworkVisibilityGrid>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var path = g.transform.name;
                for (var t = g.transform.parent; t != null; t = t.parent) path = t.name + "/" + path;
                var rec = Out.Obj();
                rec["$path"] = path;
                rec["$live"] = ReferenceEquals(live, g);
                rec["$active"] = g.isActiveAndEnabled;
                rec["fields"] = ser.Fields(g);
                list.Add(rec);
            }
            list.Sort((a, b) => string.CompareOrdinal((string)((SortedDictionary<string, object>)a)["$path"], (string)((SortedDictionary<string, object>)b)["$path"]));
            var root = Out.Obj();
            root["grids"] = list;
            o.Write("visgrid.json", root, list.Count);
        }
    }
}
