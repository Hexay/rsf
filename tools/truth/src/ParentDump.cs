using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// The parenting triggers of components.json: every <c>TriggerParent</c> (and subclass:
    /// Enclosed, DelayedExit, Elevator) on an entity prefab, with its fields, colliders and
    /// <c>TriggerBase.interestLayers</c>, in prefab space (TriggerParent.OnEntityEnter / ShouldParent).
    /// </summary>
    internal static class ParentDump
    {
        public static void Add(Ser ser, GameObject go, List<object> comps)
        {
            foreach (var t in go.GetComponentsInChildren<TriggerParent>(true))
            {
                var d = ser.Expand(t);
                d["$path"] = VehicleDump.Path(t.transform, go.transform);
                d["$active"] = t.gameObject.activeInHierarchy;
                d["$enabled"] = t.enabled;
                d["$interestLayers"] = t.InterestLayers.value;
                d["$associatedMountable"] = t.associatedMountable != null ? VehicleDump.Path(t.associatedMountable.transform, go.transform) : null;
                var cols = new List<object>();
                foreach (var c in t.GetComponents<Collider>()) cols.Add(VehicleDump.Collider(ser, go.transform, c));
                d["$colliders"] = cols;
                comps.Add(d);
            }
        }
    }
}
