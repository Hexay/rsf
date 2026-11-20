using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// bones.json: each entity prefab's <c>Model</c> bones (BaseEntity.FindBone → Model.FindBone →
    /// BoneDictionary), in prefab-root space: <c>boneNames</c>/<c>boneTransforms</c> in order (the
    /// dictionary keeps a name's first), the model transform (an unknown name's fallback) and
    /// <c>rootBone</c> (an empty name's), and a bone's <c>ReparentToTargetBone.TargetBone</c>
    /// (SetParent's redirect). Per bone also its non-trigger colliders (DoorPoseDump keys:
    /// <c>FindBoneID(collider.transform)</c> = the bone) and, on a Door, whether it sits under a
    /// closed / busy collider root (deactivated with it: ReparentDisabledExplosives).
    /// </summary>
    internal static class BoneDump
    {
        public static void Bones(Out o)
        {
            var ser = new Ser(maxDepth: 1, maxList: 4);
            var prefabs = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var model = go == null ? null : go.GetComponent<BaseEntity>() is { } be && be.model != null ? be.model : go.GetComponentInChildren<Model>(true);
                if (model == null) continue;
                var root = go.transform;
                var door = go.GetComponent<Door>();
                var bones = new List<object>();
                var names = model.boneNames ?? new string[0];
                var transforms = model.boneTransforms ?? new Transform[0];
                for (var i = 0; i < names.Length && i < transforms.Length; i++)
                {
                    if (transforms[i] == null || string.IsNullOrEmpty(names[i])) continue;
                    var b = Pose(ser, root, transforms[i]);
                    b["name"] = names[i];
                    b["hash"] = StringPool.Get(names[i]);
                    b["parentBone"] = NearestBone(transforms[i], transforms);
                    var tp = transforms[i].parent;
                    b["parent"] = tp != null ? tp.name : null;
                    var lp = Out.Obj();
                    lp["position"] = ser.Value(transforms[i].localPosition);
                    lp["rotation"] = ser.Value(transforms[i].localRotation);
                    lp["scale"] = ser.Value(transforms[i].localScale);
                    b["local"] = lp;
                    // FindBoneID(collider.transform) names this bone for these (the bake's part keys)
                    var cs = new List<object>();
                    foreach (var c in transforms[i].GetComponents<Collider>())
                        if (!c.isTrigger) cs.Add(DoorPoseDump.Collider(root, c));
                    if (cs.Count > 0) b["colliders"] = cs;
                    if (door != null)
                    {
                        b["closedRoot"] = Under(transforms[i], door.ClosedColliderRoots);
                        b["busyRoot"] = Under(transforms[i], door.BusyColliderRoots);
                    }
                    if (transforms[i].TryGetComponent<ReparentToTargetBone>(out var r) && r.TargetBone != null)
                    {
                        b["target"] = r.TargetBone.name;
                        b["targetHash"] = StringPool.Get(r.TargetBone.name);
                        b["targetPose"] = Pose(ser, root, r.TargetBone);
                    }
                    bones.Add(b);
                }
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                rec["model"] = Pose(ser, root, model.transform);
                rec["rootBone"] = model.rootBone != null ? Pose(ser, root, model.rootBone) : null;
                rec["bones"] = bones;
                prefabs.Add(rec);
            }
            o.Write("bones.json", prefabs, prefabs.Count);
        }

        /// The nearest ancestor that is itself a bone (null: none), so a scripted bone's local
        /// rotation (a SAM's yaw/pitch) can be re-posed down the chain.
        private static string NearestBone(Transform t, Transform[] bones)
        {
            for (var p = t.parent; p != null; p = p.parent)
                if (System.Array.IndexOf(bones, p) >= 0) return p.name;
            return null;
        }

        private static bool Under(Transform t, GameObject[] roots)
        {
            if (roots == null) return false;
            foreach (var r in roots)
                if (r != null && t.IsChildOf(r.transform)) return true;
            return false;
        }

        private static SortedDictionary<string, object> Pose(Ser ser, Transform root, Transform t)
        {
            var d = Out.Obj();
            d["position"] = ser.Value(root.InverseTransformPoint(t.position));
            d["rotation"] = ser.Value(Quaternion.Inverse(root.rotation) * t.rotation);
            return d;
        }
    }
}
