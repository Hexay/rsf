using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// bones.json: each entity prefab's <c>Model</c> bones (BaseEntity.FindBone → Model.FindBone →
    /// BoneDictionary), in prefab-root space: <c>boneNames</c>/<c>boneTransforms</c> in order (the
    /// dictionary keeps a name's first), the model transform (an unknown name's fallback) and
    /// <c>rootBone</c> (an empty name's), and a bone's <c>ReparentToTargetBone.TargetBone</c>
    /// (SetParent's redirect).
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
                var bones = new List<object>();
                var names = model.boneNames ?? new string[0];
                var transforms = model.boneTransforms ?? new Transform[0];
                for (var i = 0; i < names.Length && i < transforms.Length; i++)
                {
                    if (transforms[i] == null || string.IsNullOrEmpty(names[i])) continue;
                    var b = Pose(ser, root, transforms[i]);
                    b["name"] = names[i];
                    b["hash"] = StringPool.Get(names[i]);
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

        private static SortedDictionary<string, object> Pose(Ser ser, Transform root, Transform t)
        {
            var d = Out.Obj();
            d["position"] = ser.Value(root.InverseTransformPoint(t.position));
            d["rotation"] = ser.Value(Quaternion.Inverse(root.rotation) * t.rotation);
            return d;
        }
    }
}
