using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// monumenttriggers.json: every <c>TriggerBase</c> of each placeable world prefab (autospawn monuments, tunnels,
    /// labs, substations…; not clutter/decor/resources/collectables), nested prefab instances included, as
    /// TriggerDump's records in prefab space (<c>$path</c>, <c>$layer</c>, <c>$position</c>/<c>$rotation</c>/
    /// <c>$lossyScale</c>, colliders), keyed by prefab path + prefabID; <c>$entity</c> names the entity prefab a trigger
    /// sits under (its own triggers are components.json's). WorldSetup unloads the monument bundles after generation, so
    /// FindPrefab fails for them (RadiationDump); selecting this dumper keeps them loaded (<see cref="Arm"/>), which
    /// also lets the run's other dumpers load monuments. <c>failed</c>: prefabs that still did not load.
    /// </summary>
    internal static class MonumentTriggerDump
    {
        private static readonly string[] Skip = { "/clutter/", "/collectable/", "/resource/", "/decor/" };
        private const string Autospawn = "assets/bundled/prefabs/autospawn/";

        public static bool Selected => Out.Only == null || Out.Only.Contains("monumenttriggers");

        /// <summary>Skips the post-generation bundle and asset-scene unloads (WorldSetup "Cleaning Up").</summary>
        public static void Arm(Harmony h)
        {
            foreach (var t in AccessTools.AllTypes())
            {
                if (t.IsAbstract || t.IsInterface) continue;
                var unload = AccessTools.DeclaredMethod(t, "UnloadBundles", new[] { typeof(string) });
                if (unload != null && unload.ReturnType == typeof(List<string>))
                    h.Patch(unload, prefix: new HarmonyMethod(typeof(MonumentTriggerDump), nameof(KeepBundles)));
                var scenes = AccessTools.DeclaredMethod(t, "UnloadAssetScenes");
                if (scenes != null && typeof(IEnumerator).IsAssignableFrom(scenes.ReturnType))
                    h.Patch(scenes, prefix: new HarmonyMethod(typeof(MonumentTriggerDump), nameof(KeepScenes)));
            }
        }

        private static bool KeepBundles(ref List<string> __result)
        {
            __result = new List<string>();
            return false;
        }

        private static bool KeepScenes(ref IEnumerator __result)
        {
            __result = Enumerable.Empty<object>().GetEnumerator();
            return false;
        }

        /// <summary>The placeable world prefabs' paths, sorted.</summary>
        public static SortedSet<string> WorldPrefabs()
        {
            var paths = new SortedSet<string>(StringComparer.Ordinal);
            foreach (var p in GameManifest.Current.prefabProperties)
                if (p.name.StartsWith(Autospawn, StringComparison.Ordinal) && Array.TrueForAll(Skip, s => !p.name.Contains(s)))
                    paths.Add(p.name);
            return paths;
        }

        /// <summary>Monument prefabs are large: drops the processed copy before the next one loads.</summary>
        public static void Drop(string path) =>
            ((PrefabPreProcess)AccessTools.Field(typeof(GameManager), "preProcessed").GetValue(GameManager.server)).Invalidate(path);

        public static void Triggers(Out o)
        {
            var ser = new Ser(maxDepth: 4, maxList: 128);
            var paths = WorldPrefabs();
            var prefabs = new List<object>();
            var failed = new List<object>();
            foreach (var path in paths)
            {
                var go = Game.Prefab(path);
                if (go == null)
                {
                    failed.Add(path);
                    continue;
                }
                var rootScale = ser.Value(go.transform.localScale);
                var triggers = new List<object>();
                foreach (var t in go.GetComponentsInChildren<TriggerBase>(true))
                {
                    var d = TriggerDump.Record(ser, go.transform, t);
                    var ent = t.GetComponentInParent<BaseEntity>(true);
                    d["$entity"] = ent != null ? ent.PrefabName : null;
                    triggers.Add(d);
                }
                Drop(path);
                if (triggers.Count == 0) continue;
                var rec = Out.Obj();
                rec["path"] = path;
                rec["prefabID"] = StringPool.Get(path);
                rec["$rootScale"] = rootScale;
                rec["triggers"] = triggers;
                prefabs.Add(rec);
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            tree["scanned"] = paths.Count;
            tree["failed"] = failed;
            o.Write("monumenttriggers.json", tree, prefabs.Count);
        }
    }
}
