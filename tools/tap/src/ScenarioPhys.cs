using System;
using System.Linq;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Physics probes for comparing collider placement with ours (docs/server/VEHICLES.md):
    /// `rsf.dumpcolliders <netid>` — every collider under the entity and its children, one
    /// `[rsf-tap] col` line each (owner, path, type, layer, active, trigger, world centre / rotation /
    /// half-size bits); `rsf.overlapbox cx cy cz qx qy qz qw hx hy hz` — `Physics.OverlapBox` over all
    /// layers ignoring triggers, one `[rsf-tap] ovl` line per hit; `rsf.insidemesh x y z` —
    /// `AntiHack.IsInsideMesh` at the point; `rsf.insidebuild dx dy dz ox oy oz player` —
    /// `TestIsBuildingInsideSomething` for that deploy point and ray origin (vector probes record them);
    /// `rsf.noclipat` — `AntiHack.TestNoClipping` and its recheck casts on a path near an entity;
    /// `rsf.flowdirs x0 z0 step` — `WaterFlowMap.GetFlowDirections` on a 16×16 grid (ProbeValue.MaxItems points).
    /// </summary>
    internal static class ScenarioPhys
    {
        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("dumpcolliders", "<netid|tag>", DumpColliders));
            add(cmd("overlapbox", "<cx> <cy> <cz> <qx> <qy> <qz> <qw> <hx> <hy> <hz>", OverlapBox));
            add(cmd("insidemesh", "<x> <y> <z>", InsideMesh));
            add(cmd("insidebuild", "<dx> <dy> <dz> <ox> <oy> <oz> <player>", InsideBuild));
            add(cmd("noclipat", "<player> <ref> <ox> <oy> <oz> <nx> <ny> <nz>", NoClipAt));
            add(cmd("dumpnodes", "<tag> [path under the entity]", DumpNodes));
            add(cmd("flowdirs", "<x0> <z0> <step>", FlowDirs));
        }

        private static void FlowDirs(ConsoleSystem.Arg arg)
        {
            const int side = 16;
            var (x0, z0, step) = (arg.GetFloat(0), arg.GetFloat(1), arg.GetFloat(2));
            using var points = new Unity.Collections.NativeArray<Vector3>(side * side, Unity.Collections.Allocator.Temp);
            var grid = points;
            for (var i = 0; i < grid.Length; i++) grid[i] = new Vector3(x0 + i % side * step, 0f, z0 + i / side * step);
            // by reflection: the tap doesn't reference Unity.Mathematics (float3)
            var map = TerrainMeta.WaterFlowMap;
            var all = map.GetType().GetMethod("GetFlowDirections");
            using var dirs = (IDisposable)all.Invoke(map, new object[] { grid, Unity.Collections.Allocator.Temp });
            var rivers = (System.Collections.ICollection)HarmonyLib.AccessTools.Field(typeof(TerrainPath), "Rivers").GetValue(TerrainMeta.Path);
            arg.ReplyWith($"rsf.flowdirs {grid.Length}, {rivers.Count} rivers");
        }

        /// Every transform under `path` (default the root): world pos/rot, local pos/rot; a MagnetCrane's
        /// arm states and animator floats first.
        private static void DumpNodes(ConsoleSystem.Arg arg)
        {
            var e = Scenario.Find(arg.GetString(0));
            var root = e == null ? null : arg.GetString(1) == "" ? e.transform : e.transform.Find(arg.GetString(1));
            if (root == null) { arg.ReplyWith("rsf.dumpnodes: no entity or path"); return; }
            if (e is MagnetCrane mc)
            {
                float F(string f) => (float)HarmonyLib.AccessTools.Field(typeof(MagnetCrane), f).GetValue(mc);
                // the Animator by reflection: the tap doesn't reference UnityEngine.AnimationModule
                var an = HarmonyLib.AccessTools.Field(typeof(MagnetCrane), "animator").GetValue(mc);
                var get = an.GetType().GetMethod("GetFloat", new[] { typeof(string) });
                string A(string p) => ((float)get.Invoke(an, new object[] { p })).ToString("R");
                Debug.Log($"[rsf-tap] crane {e.net.ID.Value} extension {F("extensionArmState"):R} raise {F("raiseArmState"):R} yaw {F("yawState"):R} anim Arm_01 {A("Arm_01")} Arm_02 {A("Arm_02")} Yaw {A("Yaw")}");
            }
            var n = 0;
            foreach (var t in root.GetComponentsInChildren<Transform>(true))
            {
                Debug.Log($"[rsf-tap] node {Path(t, e.transform)} pos {V(t.position)} rot {Q(t.rotation)} lpos {V(t.localPosition)} lrot {Q(t.localRotation)} lscale {V(t.localScale)}");
                n++;
            }
            arg.ReplyWith($"rsf.dumpnodes {n}");
        }

        private static string Hit(bool hit, RaycastHit h, Transform root) =>
            hit ? $"{(h.collider.ToBaseEntity()?.net?.ID.Value ?? 0)} {Path(h.collider.transform, root)} {h.collider.gameObject.layer} d {h.distance:R} p {V(h.point)}" : "none";

        /// `AntiHack.TestNoClipping(player, old, new, NoClipRadius(noclip_margin), noclip_backtracking)` (the
        /// tick path's default: vehicle layers recheck), old/new feet in `ref`'s local frame plus NoClipOffset; logs its overlaps
        /// and both recheck casts (`[rsf-tap] noclip …`).
        private static void NoClipAt(ConsoleSystem.Arg arg)
        {
            if (!(Scenario.Find(arg.GetString(0)) is BasePlayer ply) || !(Scenario.Find(arg.GetString(1)) is BaseEntity re))
            {
                arg.ReplyWith("rsf.noclipat: no player or ref");
                return;
            }
            var f = Enumerable.Range(2, 6).Select(i => arg.GetFloat(i)).ToArray();
            var old = re.transform.TransformPoint(new Vector3(f[0], f[1], f[2])) + BasePlayer.NoClipOffset();
            var nw = re.transform.TransformPoint(new Vector3(f[3], f[4], f[5])) + BasePlayer.NoClipOffset();
            var radius = BasePlayer.NoClipRadius(ConVar.AntiHack.noclip_margin);
            var back = ConVar.AntiHack.noclip_backtracking;
            const int mask = 1503731969;
            foreach (var c in Physics.OverlapCapsule(old, nw, radius, mask, QueryTriggerInteraction.Ignore))
                Debug.Log($"[rsf-tap] noclip ovl {(c.ToBaseEntity()?.net?.ID.Value ?? 0)} {Path(c.transform, re.transform)} {c.gameObject.layer} {Shape(c)}");
            var dir = (nw - old).normalized;
            var from = old - dir * back;
            var len = (nw - from).magnitude;
            var ray = new Ray(from, dir);
            var rh = Physics.Raycast(ray, out var r, len + radius, mask, QueryTriggerInteraction.Ignore);
            var sh = Physics.SphereCast(ray, radius, out var s, len, mask, QueryTriggerInteraction.Ignore);
            var ret = AntiHack.TestNoClipping(ply, old, nw, radius, back, out var col);
            Debug.Log($"[rsf-tap] noclip {V(old)} -> {V(nw)} r {radius:R} ret {ret} col {(col != null ? Path(col.transform, re.transform) + " " + col.gameObject.layer : "-")} ray {Hit(rh, r, re.transform)} sphere {Hit(sh, s, re.transform)}");
            arg.ReplyWith($"rsf.noclipat {ret}");
        }

        private static string B(float f) => $"{BitConverter.ToUInt32(BitConverter.GetBytes(f), 0):x8}";
        private static string V(Vector3 v) => $"{v.x:R},{v.y:R},{v.z:R}[{B(v.x)},{B(v.y)},{B(v.z)}]";
        private static string Q(Quaternion q) => $"{q.x:R},{q.y:R},{q.z:R},{q.w:R}";

        private static string Path(Transform t, Transform root)
        {
            var s = t.name;
            for (var p = t.parent; p != null && t != root; p = p.parent)
            {
                if (p == root) break;
                s = p.name + "/" + s;
            }
            return s;
        }

        private static string Shape(Collider c)
        {
            var t = c.transform;
            switch (c)
            {
                case BoxCollider b:
                    return $"box c {V(t.TransformPoint(b.center))} r {Q(t.rotation)} h {V(Vector3.Scale(b.size, t.lossyScale) * 0.5f)}";
                case SphereCollider s:
                    return $"sphere c {V(t.TransformPoint(s.center))} r {s.radius:R} s {V(t.lossyScale)}";
                case CapsuleCollider k:
                    return $"capsule c {V(t.TransformPoint(k.center))} r {Q(t.rotation)} rad {k.radius:R} h {k.height:R} dir {k.direction}";
                default:
                    return $"{c.GetType().Name} bounds {V(c.bounds.center)} ext {V(c.bounds.extents)}";
            }
        }

        private static void Dump(BaseEntity e, ref int n)
        {
            Debug.Log($"[rsf-tap] ent {e.net.ID.Value} {e.ShortPrefabName} pos {V(e.transform.position)} rot {Q(e.transform.rotation)} parent {(e.parentEntity.Get(true)?.net?.ID.Value ?? 0)}");
            foreach (var c in e.GetComponentsInChildren<Collider>(true))
            {
                var active = c.enabled && c.gameObject.activeInHierarchy;
                Debug.Log($"[rsf-tap] col {e.net.ID.Value} {Path(c.transform, e.transform)} {c.gameObject.layer} {(active ? 1 : 0)} {(c.isTrigger ? 1 : 0)} rb {(c.attachedRigidbody != null ? c.attachedRigidbody.name : "-")} {Shape(c)}");
                n++;
            }
            foreach (var k in e.children.ToList())
                Dump(k, ref n);
        }

        private static void DumpColliders(ConsoleSystem.Arg arg)
        {
            var e = Scenario.Find(arg.GetString(0)) ?? BaseNetworkable.serverEntities.Find(new NetworkableId(arg.GetULong(0))) as BaseEntity;
            var n = 0;
            if (e != null) Dump(e, ref n);
            arg.ReplyWith($"rsf.dumpcolliders {n}");
        }

        private static void OverlapBox(ConsoleSystem.Arg arg)
        {
            var f = Enumerable.Range(0, 10).Select(i => arg.GetFloat(i)).ToArray();
            var hits = Physics.OverlapBox(new Vector3(f[0], f[1], f[2]), new Vector3(f[7], f[8], f[9]), new Quaternion(f[3], f[4], f[5], f[6]), -1, QueryTriggerInteraction.Ignore);
            foreach (var c in hits)
            {
                var owner = c.ToBaseEntity();
                Debug.Log($"[rsf-tap] ovl {(owner?.net?.ID.Value ?? 0)} {owner?.ShortPrefabName ?? "-"} {c.name} {c.gameObject.layer} {Shape(c)}");
            }
            arg.ReplyWith($"rsf.overlapbox {hits.Length}");
        }

        private static void InsideMesh(ConsoleSystem.Arg arg)
        {
            var at = new Vector3(arg.GetFloat(0), arg.GetFloat(1), arg.GetFloat(2));
            arg.ReplyWith($"rsf.insidemesh {AntiHack.IsInsideMesh(at)}");
        }

        private static void InsideBuild(ConsoleSystem.Arg arg)
        {
            var f = Enumerable.Range(0, 6).Select(i => arg.GetFloat(i)).ToArray();
            // the player: a refusal logs against it (LogToConsoleBatched)
            var target = new Construction.Target { ray = new Ray(new Vector3(f[3], f[4], f[5]), Vector3.up), player = Scenario.Find(arg.GetString(6)) as BasePlayer };
            arg.ReplyWith($"rsf.insidebuild {AntiHack.TestIsBuildingInsideSomething(target, new Vector3(f[0], f[1], f[2]))}");
        }
    }
}
