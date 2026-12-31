using System;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// mapdoors.&lt;size&gt;.&lt;seed&gt;.json: every map entity with an Animator, its pose (local and world, bits) right after
    /// its map prefab was placed (<c>placed</c>) and when `SaveRestore.SpawnMapEntities` starts (<c>spawned</c>), with the
    /// frame of each, and the Animator's settings: what moves elevator, vent and bunker hatch doors in between.
    /// </summary>
    internal static class MapDoorDump
    {
        private static readonly List<(BaseEntity e, SortedDictionary<string, object> rec)> Seen = new List<(BaseEntity, SortedDictionary<string, object>)>();

        public static bool Selected => Out.Only != null && Out.Only.Contains("mapdoors");

        public static void Arm(Harmony h)
        {
            h.Patch(AccessTools.Method(typeof(World), nameof(World.TrackSpawnedPrefab)), postfix: new HarmonyMethod(typeof(MapDoorDump), nameof(Placed)));
            h.Patch(AccessTools.Method(typeof(SaveRestore), nameof(SaveRestore.SpawnMapEntities)), prefix: new HarmonyMethod(typeof(MapDoorDump), nameof(Spawning)));
        }

        // an exception here would end the world's generation
        private static void Placed(GameObject instance)
        {
            try { Record(instance); }
            catch (Exception ex) { Debug.LogError("[rsf-truth] mapdoors: " + ex); }
        }

        private static void Record(GameObject instance)
        {
            if (instance == null) return;
            foreach (var e in instance.GetComponentsInChildren<BaseEntity>(true))
            {
                var anims = e.GetComponentsInChildren<Animator>(true);
                if (anims.Length == 0) continue;
                var rec = Out.Obj();
                rec["prefab"] = e.PrefabName;
                rec["root"] = instance.name;
                rec["placed"] = Pose(e.transform);
                rec["animators"] = anims.Select(a => Animator(a, e.transform)).ToList<object>();
                Seen.Add((e, rec));
            }
        }

        private static void Spawning()
        {
            foreach (var (e, rec) in Seen)
                if (e != null) rec["spawned"] = Pose(e.transform);
        }

        public static void Doors(Out o)
        {
            var tree = Out.Obj();
            tree["doors"] = Seen.Select(s => s.rec).ToList<object>();
            o.Write($"mapdoors.{World.Size}.{World.Seed}.json", tree, Seen.Count);
        }

        private static SortedDictionary<string, object> Pose(Transform t)
        {
            var d = Out.Obj();
            d["frame"] = Time.frameCount;
            d["time"] = Time.time;
            d["position"] = TrainDump.V(t.position);
            d["rotation"] = ZiplineDump.Q(t.rotation);
            d["chain"] = TrainDump.Chain(t);
            return d;
        }

        private static object Animator(Animator a, Transform entity)
        {
            var d = Out.Obj();
            d["path"] = VehicleDump.Path(a.transform, entity);
            d["enabled"] = a.enabled;
            d["active"] = a.isActiveAndEnabled;
            d["initialized"] = a.isInitialized;
            d["applyRootMotion"] = a.applyRootMotion;
            d["hasRootMotion"] = a.hasRootMotion;
            d["updateMode"] = a.updateMode.ToString();
            d["cullingMode"] = a.cullingMode.ToString();
            var clips = a.runtimeAnimatorController == null ? Array.Empty<AnimationClip>() : a.runtimeAnimatorController.animationClips;
            d["controller"] = a.runtimeAnimatorController == null ? null : a.runtimeAnimatorController.name;
            d["clips"] = clips.Where(c => c != null).Select(c =>
            {
                var r = Out.Obj();
                r["name"] = c.name;
                r["length"] = TrainDump.Bits(c.length);
                r["hasRootCurves"] = c.hasRootCurves;
                r["hasMotionCurves"] = c.hasMotionCurves;
                r["hasGenericRootTransform"] = c.hasGenericRootTransform;
                return (object)r;
            }).ToList();
            return d;
        }
    }
}
