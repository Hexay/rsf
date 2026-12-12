using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// RSF_MOVEORDER_OUT: which order one transform sync re-inserts dirty static colliders into
    /// Unity's BVHPruner (research/physics/query-order.md § MoveProxy batch). Each case builds a
    /// hierarchy far from the map with two identical, coincident BoxColliders X and Y, creates them
    /// in a chosen order, syncs, moves them by the same offset (through a shared parent or each
    /// transform in a chosen order), syncs again and writes X's and Y's child slots under their
    /// common parent: the one re-inserted last is child2 (b2 InsertLeaf).
    /// </summary>
    internal static class MoveOrderOracle
    {
        public static bool Armed => !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("RSF_MOVEORDER_OUT"));

        /// name; parent of X ("A" = under the first child of the root, "R" = the root); of Y; which
        /// collider is created first; how the move happens ("root", "xy" = X's transform then Y's, "yx").
        private static readonly (string, string, string, string, string)[] Cases =
        {
            ("dfs-x-created-first", "A", "R", "x", "root"),
            ("dfs-y-created-first", "A", "R", "y", "root"),
            ("siblings-x-created-first", "R", "R", "x", "root"),
            ("siblings-y-created-first", "R", "R", "y", "root"),
            ("own-xy", "R", "R", "x", "xy"),
            ("own-yx", "R", "R", "x", "yx"),
            ("own-yx-y-created-first", "R", "R", "y", "yx"),
        };

        public static void Run()
        {
            var output = Environment.GetEnvironmentVariable("RSF_MOVEORDER_OUT");
            var sb = new StringBuilder();
            var at = new Vector3(-3000f, 900f, -3000f);
            foreach (var (name, xParent, yParent, first, move) in Cases)
            {
                at += new Vector3(50f, 0f, 0f);
                sb.Append(name).Append(' ').Append(Case(at, xParent, yParent, first, move)).Append('\n');
            }
            File.WriteAllText(output, sb.ToString());
            File.WriteAllText(output + ".done", Cases.Length.ToString());
            Debug.Log($"[rsf-truth] move order oracle answered {Cases.Length} cases");
        }

        private static string Case(Vector3 at, string xParent, string yParent, string first, string move)
        {
            var root = new GameObject("rsf-moveorder");
            root.transform.position = at;
            // The root's first child: X under it is earlier in a depth-first walk than Y on the root.
            var a = new GameObject("A");
            a.transform.SetParent(root.transform, false);
            var xGo = new GameObject("X");
            var yGo = new GameObject("Y");
            xGo.transform.SetParent(xParent == "A" ? a.transform : root.transform, false);
            yGo.transform.SetParent(yParent == "A" ? a.transform : root.transform, false);
            BoxCollider x, y;
            if (first == "x") { x = xGo.AddComponent<BoxCollider>(); y = yGo.AddComponent<BoxCollider>(); }
            else { y = yGo.AddComponent<BoxCollider>(); x = xGo.AddComponent<BoxCollider>(); }
            Physics.SyncTransforms();
            var before = Slots(x, y);
            var step = new Vector3(0f, 0f, 7f);
            if (move == "root") root.transform.position += step;
            else if (move == "xy") { xGo.transform.position += step; yGo.transform.position += step; }
            else { yGo.transform.position += step; xGo.transform.position += step; }
            Physics.SyncTransforms();
            var after = Slots(x, y);
            UnityEngine.Object.DestroyImmediate(root);
            Physics.SyncTransforms();
            return "before " + before + " after " + after;
        }

        /// `x<slot> y<slot>` when X and Y are siblings, else `x<leaf>/<parent> y<leaf>/<parent>`.
        private static string Slots(Collider x, Collider y)
        {
            if (!PxPruner.Snapshot(new StringBuilder(), out var nodes, out var leaves)) return "-";
            int lx = -1, ly = -1;
            foreach (var kv in leaves)
            {
                if (kv.Value == x) lx = kv.Key;
                if (kv.Value == y) ly = kv.Key;
            }
            if (lx < 0 || ly < 0) return "missing";
            var px = nodes[lx].Parent;
            if (px != nodes[ly].Parent) return $"x{lx}/{px} y{ly}/{nodes[ly].Parent}";
            var p = nodes[px];
            return $"x{(p.C1 == lx ? 1 : 2)} y{(p.C1 == ly ? 1 : 2)}";
        }
    }
}
