using System;
using System.IO;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// Every active collider of the running world to RSF_SCENE_OUT, one `scene` line each: the owning
    /// entity's prefab (`-` for none), the GameObject's hierarchy path, then DropOracle.Col's world
    /// fields. Mesh vertices only for runtime meshes (path meshes: roads, rails, rivers), which no
    /// bundle holds. Feeds the static-scene bake and the diff of our statics against vanilla's
    /// (research/physx-spike.md).
    /// </summary>
    internal static class SceneDump
    {
        public static bool Armed => !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("RSF_SCENE_OUT"));

        public static void Run()
        {
            var output = Environment.GetEnvironmentVariable("RSF_SCENE_OUT");
            var sb = new StringBuilder();
            Physics.SyncTransforms();
            int n = 0, meshes = 0;
            foreach (var c in UnityEngine.Object.FindObjectsByType<Collider>(FindObjectsSortMode.None))
            {
                bool runtime = c is MeshCollider m && Runtime(m);
                meshes += runtime ? 1 : 0;
                DropOracle.Col(sb, null, c, "scene " + Owner(c) + " " + Path(c.transform), runtime);
                n++;
            }
            File.WriteAllText(output, sb.ToString());
            File.WriteAllText(output + ".done", n.ToString());
            Debug.Log($"[rsf-truth] scene dump: {n} colliders, {meshes} runtime meshes");
        }

        /// A mesh made at runtime: generated path meshes are unnamed or sit on a `* Mesh` object.
        private static bool Runtime(MeshCollider m)
        {
            var mesh = m.sharedMesh;
            if (mesh == null) return false;
            var go = m.gameObject.name;
            return mesh.name.Length == 0 || go == "Road Mesh" || go == "Rail Mesh" || go == "River Mesh";
        }

        /// The owning entity's prefab with its pose, or `-`; spaces become `|`.
        internal static string Owner(Collider c)
        {
            var e = c.GetComponentInParent<BaseEntity>();
            if (e == null) return "-";
            var sb = new StringBuilder(e.PrefabName.Replace(' ', '|'));
            DropOracle.V(sb, e.transform.position); DropOracle.Q(sb, e.transform.rotation); DropOracle.V(sb, e.transform.localScale);
            return sb.ToString().Replace(' ', ',');
        }

        private static string Path(Transform t)
        {
            var s = t.name;
            for (var p = t.parent; p != null; p = p.parent) s = p.name + "/" + s;
            return s.Replace(' ', '_');
        }
    }
}
