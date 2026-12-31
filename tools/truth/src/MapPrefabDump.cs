using System;
using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// mapprefabs.json: what `SaveRestore.FindMapEntities` finds in each map prefab, before it is placed. Per prefab
    /// path (lowercase) <c>entities</c>, every nested BaseEntity in GetComponentsInChildren order with MapSpawnDump's
    /// instance fields, wires by index into this list, <c>chain</c> as TrainDump, <c>destroyers</c> (the RandomDestroy /
    /// DestroyIfInMonumentNoBuildZone on it or above, innermost first) and <c>above</c> (component types on its
    /// ancestors); <c>spawners</c>, the SceneToPrefabSpawners. <c>failed</c>: map prefabs that don't load. Dump on a
    /// generated world: a cached .map loads only its own asset scenes.
    /// </summary>
    internal static class MapPrefabDump
    {
        private const string Autospawn = "/autospawn/";

        /// <summary>Needs MonumentTriggerDump.Arm: map prefabs' bundles are unloaded once the world stands.</summary>
        public static bool Selected => Out.Only == null || Out.Only.Contains("mapprefabs");

        /// <summary>Every autospawn prefab and those of this map, sorted.</summary>
        internal static SortedSet<string> Paths()
        {
            var paths = new SortedSet<string>(StringComparer.Ordinal);
            foreach (var p in GameManifest.Current.prefabProperties)
                if (p.name.Contains(Autospawn)) paths.Add(p.name);
            foreach (var p in World.Serialization.world.prefabs) paths.Add(StringPool.Get(p.id));
            return paths;
        }

        public static void Prefabs(Out o)
        {
            var root = Out.Obj();
            var failed = new List<object>();
            int n = 0;
            foreach (var path in Paths())
            {
                var go = Game.Prefab(path);
                if (go == null)
                {
                    failed.Add(path);
                    continue;
                }
                var entities = go.GetComponentsInChildren<BaseEntity>(true);
                var spawners = go.GetComponentsInChildren<SceneToPrefabSpawner>(true);
                if (entities.Length > 0 || spawners.Length > 0)
                {
                    var rec = Out.Obj();
                    rec["entities"] = entities.Select(e => Entity(e, entities, go.transform)).ToList<object>();
                    if (spawners.Length > 0) rec["spawners"] = spawners.Select(s => Spawner(s, go.transform)).ToList<object>();
                    root[path.ToLowerInvariant()] = rec;
                    n += entities.Length;
                }
                MonumentTriggerDump.Drop(path);
            }
            var file = Out.Obj();
            file["prefabs"] = root;
            file["failed"] = failed;
            o.Write("mapprefabs.json", file, n);
        }

        private static SortedDictionary<string, object> Entity(BaseEntity e, BaseEntity[] all, Transform root)
        {
            var rec = Placed(e.transform, root);
            rec["prefab"] = e.PrefabName;
            rec["prefabID"] = e.prefabID;
            rec["type"] = e.GetType().Name;
            rec["name"] = e.gameObject.name;
            rec["kept"] = !e.enableSaving && e.GetComponent<DisableSave>() != null;
            rec["flags"] = (int)e.flags;
            if (e.skinID != 0) rec["skin"] = e.skinID;
            var tp = e.transform == root ? null : e.transform.parent;
            var above = tp != null ? tp.GetComponentInParent<BaseEntity>(true) : null;
            if (above != null) rec["parent"] = Array.IndexOf(all, above);
            if (e is CardReader card) rec["accessLevel"] = card.accessLevel;
            if (e is ApartmentRoom room) rec["roomNumber"] = room.RoomNumber;
            if (e is NPCVendingMachine vm) MapSpawnDump.Shop(vm, rec);
            if (e is IOEntity io)
            {
                if (MapSpawnDump.SceneSlots(io) is { } slots) rec["ioSlots"] = slots;
                var ins = Wires(io.inputs, all);
                var outs = Wires(io.outputs, all);
                if (ins.Count > 0) rec["ioInputs"] = ins;
                if (outs.Count > 0) rec["ioOutputs"] = outs;
            }
            return rec;
        }

        private static SortedDictionary<string, object> Spawner(SceneToPrefabSpawner s, Transform root)
        {
            var rec = Placed(s.transform, root);
            rec["entities"] = s.EntitiesToSpawn.Select(i =>
            {
                var r = Out.Obj();
                r["prefab"] = i.PrefabName;
                r["position"] = TrainDump.V(i.Position);
                r["rotation"] = ZiplineDump.Q(i.Rotation);
                r["roomNumber"] = i.ApartmentRoomNumber;
                return (object)r;
            }).ToList();
            return rec;
        }

        internal static SortedDictionary<string, object> Placed(Transform t, Transform root)
        {
            var rec = Out.Obj();
            rec["active"] = ZiplineDump.ActiveBelow(t, root);
            rec["chain"] = TrainDump.Chain(t);
            var destroyers = new List<object>();
            var above = new SortedSet<string>(StringComparer.Ordinal);
            for (var up = t; up != null; up = up.parent)
            {
                foreach (var c in up.GetComponents<MonoBehaviour>())
                {
                    if (c == null) continue;
                    if (up != t) above.Add(c.GetType().Name);
                    if (!(c is RandomDestroy) && !(c is DestroyIfInMonumentNoBuildZone)) continue;
                    var d = Out.Obj();
                    d["enabled"] = c.enabled;
                    d["chain"] = TrainDump.Chain(up);
                    if (c is RandomDestroy r)
                    {
                        d["seed"] = r.Seed;
                        d["probability"] = TrainDump.Bits(r.Probability);
                    }
                    destroyers.Add(d);
                }
            }
            if (destroyers.Count > 0) rec["destroyers"] = destroyers;
            if (above.Count > 0) rec["above"] = above.ToList();
            return rec;
        }

        /// <summary>Connected slots: {slot, to (index in the prefab's entities, -1 outside it), toSlot}.</summary>
        private static List<object> Wires(IOEntity.IOSlot[] slots, BaseEntity[] all)
        {
            var list = new List<object>();
            for (int i = 0; i < (slots?.Length ?? 0); i++)
            {
                var to = slots[i].connectedTo?.Get(true);
                if (to == null) continue;
                var w = Out.Obj();
                w["slot"] = i;
                w["to"] = Array.IndexOf(all, to);
                w["toSlot"] = slots[i].connectedToSlot;
                list.Add(w);
            }
            return list;
        }
    }
}
