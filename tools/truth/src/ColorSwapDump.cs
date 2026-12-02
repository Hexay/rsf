using System.Collections.Generic;

namespace Rsf.Truth
{
    /// <summary>
    /// colorswap.json: <c>EntityColorSwapLookup.instance</c>'s serialized lists in order. `datasets`:
    /// identifier, clientConVar and each colorDataEntries entry's name phrase; `entities`: each
    /// entityEntries row's prefab, prefabID (BaseEntityRef.Get) and dataset identifier, `resolved`
    /// = what entityColorDataLookup keys it under (false: invalid ref, no entity or unknown dataset).
    /// </summary>
    internal static class ColorSwapDump
    {
        public static void ColorSwap(Out o)
        {
            var lookup = EntityColorSwapLookup.instance;
            var tree = Out.Obj();
            tree["present"] = lookup != null;
            if (lookup == null)
            {
                o.Write("colorswap.json", tree, 0);
                return;
            }
            var sets = (EntityColorSwapLookup.ColorDataset[])HarmonyLib.AccessTools.Field(typeof(EntityColorSwapLookup), "colorDatasets").GetValue(lookup);
            var rows = (EntityColorSwapLookup.EntityColorData[])HarmonyLib.AccessTools.Field(typeof(EntityColorSwapLookup), "entityEntries").GetValue(lookup);
            var datasets = new List<object>();
            foreach (var s in sets)
            {
                var entries = new List<object>();
                foreach (var c in s.colorDataEntries)
                {
                    var e = Out.Obj();
                    e["nameToken"] = c.colorNamePhrase?.token;
                    e["nameEnglish"] = c.colorNamePhrase?.english;
                    entries.Add(e);
                }
                var d = Out.Obj();
                d["identifier"] = s.identifier;
                d["clientConVar"] = s.clientConVar;
                d["entries"] = entries;
                datasets.Add(d);
            }
            var entities = new List<object>();
            foreach (var r in rows)
            {
                var d = Out.Obj();
                d["dataset"] = r.colorDatasetIdentifier;
                var valid = r.entityPrefab != null && r.entityPrefab.isValid;
                d["prefab"] = valid ? r.entityPrefab.resourcePath : null;
                var ent = valid ? r.entityPrefab.Get() : null;
                d["prefabID"] = ent != null ? (object)ent.prefabID : null;
                d["resolved"] = ent != null && lookup.TryGetColorDataset(r.colorDatasetIdentifier, out _);
                entities.Add(d);
            }
            tree["datasets"] = datasets;
            tree["entities"] = entities;
            o.Write("colorswap.json", tree, entities.Count);
        }
    }
}
