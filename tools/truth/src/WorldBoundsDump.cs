using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// validbounds.&lt;size&gt;.&lt;seed&gt;.json: the scene's <c>ValidBounds.worldBounds</c> and
    /// <c>TutorialIsland.TutorialBoundsSize</c>, floats as bits.
    /// monumenttags.&lt;size&gt;.&lt;seed&gt;.json: <c>TerrainMeta.Path.Monuments</c> (list order, each
    /// MonumentInfo's transform.position, which FindClosest measures, and displayPhrase) and
    /// <c>PreventBuildingMonumentTag.All</c> in list order: position, autoFindMonument, the
    /// AttachedMonument field now (boot's GetAttachedMonument calls may already have filled it) and
    /// <c>FindClosest(Monuments, position)</c>, both as indexes into the monument list.
    /// </summary>
    internal static class WorldBoundsDump
    {
        internal static string Bits(float v) => ((uint)System.BitConverter.SingleToInt32Bits(v)).ToString("x8");

        internal static List<object> V(Vector3 v) => new List<object> { Bits(v.x), Bits(v.y), Bits(v.z) };

        internal static List<object> Q(Quaternion q) => new List<object> { Bits(q.x), Bits(q.y), Bits(q.z), Bits(q.w) };

        public static void ValidBoundsDump(Out o)
        {
            var vb = SingletonComponent<ValidBounds>.Instance;
            var tree = Out.Obj();
            tree["present"] = vb != null;
            if (vb != null)
            {
                tree["$path"] = VehicleDump.Path(vb.transform, null);
                tree["center"] = V(vb.worldBounds.center);
                tree["extents"] = V(vb.worldBounds.extents);
            }
            tree["tutorialBoundsSize"] = Bits(TutorialIsland.TutorialBoundsSize);
            o.Write($"validbounds.{World.Size}.{World.Seed}.json", tree, vb != null ? 1 : 0);
        }

        public static void MonumentTags(Out o)
        {
            // internal field
            var monuments = TerrainMeta.Path == null ? new List<MonumentInfo>()
                : (List<MonumentInfo>)HarmonyLib.AccessTools.Field(typeof(TerrainPath), "Monuments").GetValue(TerrainMeta.Path);
            var mons = new List<object>();
            foreach (var m in monuments)
            {
                var d = Out.Obj();
                // FindClosest skips Unity-null entries; keep the slot so indexes match the list
                d["alive"] = m != null;
                if (m != null)
                {
                    d["$root"] = m.transform.root.name;
                    d["$path"] = VehicleDump.Path(m.transform, null);
                    d["position"] = V(m.transform.position);
                    d["displayToken"] = m.displayPhrase?.token;
                    d["displayEnglish"] = m.displayPhrase?.english;
                }
                mons.Add(d);
            }
            var attached = HarmonyLib.AccessTools.Field(typeof(PreventBuildingMonumentTag), "AttachedMonument");
            var tags = new List<object>();
            foreach (var t in PreventBuildingMonumentTag.All)
            {
                if (t == null) continue;
                var d = Out.Obj();
                d["$path"] = VehicleDump.Path(t.transform, null);
                d["position"] = V(t.transform.position);
                d["autoFindMonument"] = t.autoFindMonument;
                var a = (MonumentInfo)attached.GetValue(t);
                d["attached"] = a != null ? (object)monuments.IndexOf(a) : null;
                var c = TerrainMeta.Path != null ? TerrainMeta.Path.FindClosest(monuments, t.transform.position) : null;
                d["closest"] = c != null ? (object)monuments.IndexOf(c) : null;
                tags.Add(d);
            }
            var tree = Out.Obj();
            tree["monuments"] = mons;
            tree["tags"] = tags;
            o.Write($"monumenttags.{World.Size}.{World.Seed}.json", tree, tags.Count);
        }
    }
}
