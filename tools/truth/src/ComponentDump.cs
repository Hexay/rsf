using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// components.json: the gameplay components an entity prefab carries besides its BaseEntity —
    /// ResourceDispenser (gather contents), Spawnable (spawn population membership), NPCNetworking and the
    /// DecorComponent PrefabAttributes (spawn-time scale/rotation/offset), RandomItemDispenser, every TriggerBase
    /// (ParentDump, VehicleDump, TriggerDump). An allowlist: other component types are not written.
    /// </summary>
    internal static class ComponentDump
    {
        // NPCNetworking: its SaveComponent writes npcTargetState into the entity's network snapshots.
        private static readonly Type[] Wanted = { typeof(ResourceDispenser), typeof(Spawnable), typeof(NPCNetworking) };

        public static void Components(Out o)
        {
            var ser = new Ser(maxDepth: 4, maxList: 128);
            var list = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null) continue;
                var comps = new List<object>();
                // BaseEntity.Components' order (the tap locates a component as `_components.<i>`)
                var entityComps = new List<EntityComponentBase>(go.GetComponentsInChildren<EntityComponentBase>(true));
                foreach (var t in Wanted)
                foreach (var c in go.GetComponentsInChildren(t, true))
                {
                    var d = ser.Expand(c);
                    d["$path"] = PathOf(c.transform, go.transform);
                    if (c is EntityComponentBase ec) d["$componentIndex"] = entityComps.IndexOf(ec);
                    comps.Add(d);
                }
                Attributes<DecorComponent>(ser, e.Value, comps);
                Attributes<TreeMarkerData>(ser, e.Value, comps);
                Attributes<StagedDestructionEntityInfo>(ser, e.Value, comps);
                Attributes<RandomItemDispenser>(ser, e.Value, comps);
                var ent = go.GetComponent<BaseEntity>();
                // OreResourceEntity's hotspot test reads the bonus prefab's SphereCollider radius.
                if (ent is OreHotSpot)
                    foreach (var s in go.GetComponentsInChildren<SphereCollider>(true))
                        comps.Add(new SortedDictionary<string, object>(StringComparer.Ordinal)
                        {
                            ["$type"] = "SphereCollider", ["radius"] = s.radius, ["isTrigger"] = s.isTrigger,
                            ["center"] = ser.Value(s.center), ["$path"] = PathOf(s.transform, go.transform),
                        });
                // BasePlayer.currentCraftLevel: the players inside a bench's TriggerWorkbench box, in prefab space.
                var tw = ent is Workbench ? go.GetComponentInChildren<TriggerWorkbench>(true) : null;
                var box = tw != null ? tw.GetComponent<BoxCollider>() : null;
                if (box != null)
                    comps.Add(new SortedDictionary<string, object>(StringComparer.Ordinal)
                    {
                        ["$type"] = "TriggerWorkbench", ["size"] = ser.Value(box.size),
                        ["center"] = ser.Value(go.transform.InverseTransformPoint(box.transform.TransformPoint(box.center))),
                        ["rotation"] = ser.Value(Quaternion.Inverse(go.transform.rotation) * box.transform.rotation),
                        ["$path"] = PathOf(box.transform, go.transform),
                    });
                // Pruner membership (dynamic iff under a Rigidbody): see research/physics/query-order.md.
                foreach (var rb in go.GetComponentsInChildren<Rigidbody>(true))
                    comps.Add(new SortedDictionary<string, object>(StringComparer.Ordinal)
                    {
                        ["$type"] = "Rigidbody", ["$path"] = PathOf(rb.transform, go.transform),
                        ["isKinematic"] = rb.isKinematic, ["detectCollisions"] = rb.detectCollisions,
                        ["$active"] = rb.gameObject.activeInHierarchy,
                        ["mass"] = WorldBoundsDump.Bits(rb.mass), ["drag"] = WorldBoundsDump.Bits(rb.drag),
                        ["angularDrag"] = WorldBoundsDump.Bits(rb.angularDrag), ["useGravity"] = rb.useGravity,
                        ["interpolation"] = rb.interpolation.ToString(), ["collisionDetectionMode"] = rb.collisionDetectionMode.ToString(),
                        ["constraints"] = (int)rb.constraints, ["maxAngularVelocity"] = WorldBoundsDump.Bits(rb.maxAngularVelocity),
                        ["centerOfMass"] = WorldBoundsDump.V(rb.centerOfMass), ["automaticCenterOfMass"] = rb.automaticCenterOfMass,
                        ["inertiaTensor"] = WorldBoundsDump.V(rb.inertiaTensor), ["automaticInertiaTensor"] = rb.automaticInertiaTensor,
                        ["solverIterations"] = rb.solverIterations, ["solverVelocityIterations"] = rb.solverVelocityIterations,
                        ["sleepThreshold"] = WorldBoundsDump.Bits(rb.sleepThreshold),
                    });
                VehicleDump.Add(ser, go, ent, comps);
                ParentDump.Add(ser, go, comps);
                TriggerDump.Add(ser, go, comps);
                FlagToggleDump.Add(ser, go, comps);
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                // prefab-space poses are root-local, lossyScales include it: see TRUTH-EXTRACTOR § components.json
                rec["$rootScale"] = ser.Value(go.transform.localScale);
                // BaseEntity.bounds is declared on BaseEntity, so entities.json leaves it out.
                rec["bounds"] = ent != null ? ser.Value(ent.bounds) : null;
                // BaseEntity.GetImpactEffect's default: the entity's own impact particle (trees).
                rec["impactEffect"] = ent != null && ent.impactEffect != null && ent.impactEffect.isValid ? ent.impactEffect.resourcePath : null;
                // Reflection: EntityNetworkRange lives in Facepunch.Network, which the mod does not reference.
                rec["networkRange"] = ent != null ? HarmonyLib.AccessTools.Field(typeof(BaseNetworkable), "networkRange")?.GetValue(ent)?.ToString() : null;
                // UpdateNetworkGroup's GetGlobalNetworkGroup(globalNetworkBehavior), when the prefab sets globalBroadcast.
                if (ent != null && ent.globalBroadcast) rec["globalBroadcast"] = ent.globalNetworkBehavior.ToString();
                // BaseNetworkable/BaseEntity's own serialized fields the vector bench sets (entities.json starts below BaseEntity).
                if (ent != null)
                {
                    rec["globalNetworkBehavior"] = (int)ent.globalNetworkBehavior;
                    rec["globalBuildingBlock"] = ent.globalBuildingBlock;
                    rec["HasBrain"] = ent.HasBrain;
                }
                // BaseEntity.ServerInit's position tick (ToggleNetworkPositionTick): virtual, so read per prefab.
                if (ent != null && ent.syncPosition)
                {
                    rec["syncPosition"] = true;
                    rec["positionTickRate"] = (float)HarmonyLib.AccessTools.Property(ent.GetType(), "PositionTickRate").GetValue(ent);
                    rec["positionTickFixedTime"] = (bool)HarmonyLib.AccessTools.Property(ent.GetType(), "PositionTickFixedTime").GetValue(ent);
                }
                rec["components"] = comps;
                list.Add(rec);
            }
            var config = ResourceGatherItemConfig.instance;
            var tree = Out.Obj();
            tree["prefabs"] = list;
            tree["resourceGatherItemConfig"] = config != null ? ser.Fields(config) : null;
            o.Write("components.json", tree, list.Count);
        }

        private static void Attributes<T>(Ser ser, uint prefabID, List<object> into) where T : PrefabAttribute
        {
            foreach (var a in PrefabAttribute.server.FindAll<T>(prefabID) ?? new T[0]) into.Add(ser.Expand(a));
        }

        private static string PathOf(Transform t, Transform root)
        {
            var parts = new List<string>();
            for (; t != null && t != root; t = t.parent) parts.Add(t.name);
            parts.Reverse();
            return string.Join("/", parts);
        }
    }
}
