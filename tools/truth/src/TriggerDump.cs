using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// The other triggers of components.json: every <c>TriggerBase</c> on an entity prefab that ParentDump
    /// (TriggerParent), VehicleDump (TriggerHurtNotChild) and ComponentDump (a Workbench's TriggerWorkbench box) don't
    /// already write, as theirs: fields, prefab path,
    /// active/enabled, <c>TriggerBase.interestLayers</c> and colliders in prefab space (e.g. a constructable's
    /// PlayerDetectionTrigger, ConstructableEntity.CanRepair).
    /// </summary>
    internal static class TriggerDump
    {
        public static void Add(Ser ser, GameObject go, List<object> comps)
        {
            foreach (var t in go.GetComponentsInChildren<TriggerBase>(true))
            {
                if (t is TriggerParent || t is TriggerHurtNotChild || (t is TriggerWorkbench && go.GetComponent<Workbench>() != null)) continue;
                comps.Add(Record(ser, go.transform, t));
            }
        }

        /// <summary>One trigger's record: fields, state, interestLayers, layer, transform and colliders in <paramref name="root"/>'s space.</summary>
        public static SortedDictionary<string, object> Record(Ser ser, Transform root, TriggerBase t)
        {
            var d = ser.Expand(t);
            d["$path"] = VehicleDump.Path(t.transform, root);
            d["$active"] = t.gameObject.activeInHierarchy;
            d["$inactiveSelf"] = VehicleDump.InactiveSelf(t.transform, root);
            d["$enabled"] = t.enabled;
            d["$interestLayers"] = t.InterestLayers.value;
            d["$layer"] = t.gameObject.layer;
            d["$position"] = ser.Value(root.InverseTransformPoint(t.transform.position));
            d["$rotation"] = ser.Value(Quaternion.Inverse(root.rotation) * t.transform.rotation);
            d["$lossyScale"] = ser.Value(t.transform.lossyScale);
            var cols = new List<object>();
            foreach (var c in t.GetComponents<Collider>()) cols.Add(VehicleDump.Collider(ser, root, c));
            d["$colliders"] = cols;
            return d;
        }
    }
}
