using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// Rigid-body oracle for the PhysX spike (research/physx-spike.md). RSF_DROP_IN: one case per line,
    /// `name body ground px py pz qx qy qz qw vx vy vz wx wy wz steps` (decimal, or `#` + f32 bits in hex). body =
    /// `item:<shortname>` (Item.Drop, the real DroppedItem), `entity:<prefab>` (CreateEntity + Spawn,
    /// velocity only if nonzero) or `raw-box:hx,hy,hz[:CollisionDetectionMode]` (a bare Rigidbody +
    /// BoxCollider, Unity defaults, ContinuousSpeculative unless named). ground = `flat` or
    /// `tilt<deg>` (a static 40×1×40 BoxCollider at y 600, tilted about z; `@x,y,z` moves it there),
    /// `world@x,z`: the real world, the position relative to where a down ray at (x, z) hits
    /// (DropWorld.cs), `at@x,z`: the same with the position absolute, or
    /// `prefab:<path|>,<qx,qy,qz,qw,scale as hex f32>`: the flat box plus that entity spawned on
    /// its top (DropWorld.SpawnProp, the body placed by DropWorld.Above). Writes to RSF_DROP_OUT the global physics
    /// settings, then per case the body/collider setup and the pose after every Physics.Simulate
    /// (fixedDeltaTime, simulation in Script mode). Floats are f32 bits in hex.
    /// </summary>
    internal static class DropOracle
    {
        private static readonly Vector3 GroundCentre = new Vector3(0f, 600f, 0f);

        public static bool Armed => !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("RSF_DROP_IN"));

        public static void Run()
        {
            var output = Environment.GetEnvironmentVariable("RSF_DROP_OUT");
            var lines = File.ReadAllLines(Environment.GetEnvironmentVariable("RSF_DROP_IN"))
                .Where(l => l.Trim().Length > 0 && !l.StartsWith("#")).ToArray();
            var sb = new StringBuilder();
            Settings(sb);
            if (PxIds.On) { PxIds.Census(sb); PxIds.Trackers(sb); PxIds.Line(sb, "census-pool"); }
            var mode = Physics.simulationMode;
            Physics.simulationMode = SimulationMode.Script;
            try
            {
                string[] Words(string l) => l.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
                for (int i = 0; i < lines.Length; i++)
                {
                    if (lines[i].StartsWith("+")) continue;
                    var extras = lines.Skip(i + 1).TakeWhile(l => l.StartsWith("+")).Select(l => DropPile.Parse(Words(l))).ToList();
                    try { Case(sb, Words(lines[i]), extras); }
                    catch (Exception ex) { Debug.LogError("[rsf-truth] drop case failed: " + lines[i] + ": " + ex); }
                }
            }
            finally { Physics.simulationMode = mode; }
            File.WriteAllText(output, sb.ToString());
            File.WriteAllText(output + ".done", lines.Length.ToString());
            Debug.Log($"[rsf-truth] drop oracle answered {lines.Length} cases");
        }

        private static void Settings(StringBuilder sb)
        {
            foreach (var p in typeof(Physics).GetProperties(BindingFlags.Static | BindingFlags.Public))
            {
                if (p.GetIndexParameters().Length > 0) continue;
                string v;
                try { v = Text(p.GetValue(null)); }
                catch (Exception ex) { v = "!" + ex.GetType().Name; }
                sb.Append("setting Physics.").Append(p.Name).Append(' ').Append(v).Append('\n');
            }
            sb.Append("setting Time.fixedDeltaTime ").Append(Text(Time.fixedDeltaTime)).Append('\n');
            sb.Append("setting Time.maximumDeltaTime ").Append(Text(Time.maximumDeltaTime)).Append('\n');
            for (int layer = 0; layer < 32; layer++)
            {
                uint mask = 0;
                for (int other = 0; other < 32; other++)
                    if (!Physics.GetIgnoreLayerCollision(layer, other)) mask |= 1u << other;
                sb.Append("setting collides ").Append(layer).Append(' ').Append(mask.ToString("x8")).Append('\n');
            }
        }

        private static string Text(object v)
        {
            if (v is float f) return H(f) + "(" + f.ToString("R") + ")";
            if (v is Vector3 x) return H(x.x) + "," + H(x.y) + "," + H(x.z);
            return (v?.ToString() ?? "null").Replace(' ', '_');
        }

        private static void Case(StringBuilder sb, string[] t, System.Collections.Generic.List<DropPile.Extra> extras)
        {
            float F(int i) => DropPile.F(t[i]);
            var pos = new Vector3(F(3), F(4), F(5));
            var rot = new Quaternion(F(6), F(7), F(8), F(9));
            var vel = new Vector3(F(10), F(11), F(12));
            var ang = new Vector3(F(13), F(14), F(15));
            int steps = int.Parse(t[16]);

            GameObject ground = null;
            BoxCollider gbox = null;
            RaycastHit surface = default;
            var gkind = t[2].Split('@')[0];
            var gat = t[2].Contains('@') ? t[2].Substring(t[2].IndexOf('@') + 1).Split(',') : new string[0];
            float[] Floats(string[] s) => s.Select(x => float.Parse(x, System.Globalization.CultureInfo.InvariantCulture)).ToArray();
            if (gkind == "world" || gkind == "auto" || gkind == "at")
            {
                var xz = Floats(gat.Take(2).ToArray());
                if (gkind == "auto") xz = DropWorld.NearestEntity(xz[0], xz[1], gat.Length > 2 ? gat[2] : "/autospawn/");
                if (!Physics.Raycast(new Vector3(xz[0], 1000f, xz[1]), Vector3.down, out surface, 2000f, ~0, QueryTriggerInteraction.Ignore))
                    throw new Exception("no surface under " + t[2]);
                if (gkind != "at") pos += surface.point;
            }
            else
            {
                var g = gat.Length == 3 && !gkind.StartsWith("prefab:") ? Floats(gat) : null;
                var centre = g != null ? new Vector3(g[0], g[1], g[2]) : GroundCentre;
                ground = new GameObject("rsf-drop-ground");
                ground.transform.SetPositionAndRotation(centre,
                    gkind.StartsWith("tilt") ? Quaternion.Euler(0f, 0f, float.Parse(gkind.Substring(4))) : Quaternion.identity);
                gbox = ground.AddComponent<BoxCollider>();
                gbox.size = new Vector3(40f, 1f, 40f);
            }
            BaseEntity prop = null;
            if (t[2].StartsWith("prefab:"))
            {
                prop = DropWorld.SpawnProp(t[2].Substring(7), GroundCentre + new Vector3(0f, 0.5f, 0f));
                Physics.SyncTransforms();
                pos = DropWorld.Above(prop, pos);
            }

            var pre = new StringBuilder();
            DropPile.SpawnDue(pre, extras, -1);
            PxIds.Line(pre, "pool-pre 0");
            var rb = DropPile.Spawn(t[1], pos, rot, vel, ang, out var entity, out var body);
            Physics.SyncTransforms();

            sb.Append("case ").Append(t[0]).Append(' ').Append(t[1]).Append(' ').Append(t[2]).Append(' ')
              .Append(entity != null ? entity.PrefabName.Replace(' ', '_') : "raw").Append('\n');
            sb.Append(pre);
            PxIds.Line(sb, "ids 0", rb);
            if (ground != null)
            {
                sb.Append("ground"); V(sb, ground.transform.position); Q(sb, ground.transform.rotation); V(sb, gbox.size * 0.5f);
                Mat(sb, gbox); F4(sb, gbox.contactOffset); sb.Append(' ').Append(ground.layer).Append('\n');
            }
            else DropWorld.Surface(sb, surface);
            sb.Append("body"); BodyFields(sb, rb);
            foreach (var c in body.GetComponentsInChildren<Collider>(true)) Col(sb, rb.transform, c);
            sb.Append('s'); State(sb, 0, rb);
            var path = new Bounds(rb.position, Vector3.zero);
            DropContacts.Begin(rb);
            for (int k = 1; k <= steps; k++)
            {
                var due = extras.Any(x => x.At == k - 1);
                if (due) PxCores.Cores(sb, "pre " + (k - 1), rb, extras);
                DropPile.SpawnDue(sb, extras, k - 1);
                if (due) PxCores.Cores(sb, "sync " + (k - 1), rb, extras);
                DropContacts.TrackAll(extras);
                Physics.Simulate(Time.fixedDeltaTime);
                PxIds.Line(sb, "px " + k);
                PxCores.Cores(sb, "step " + k, rb, extras);
                if (k <= 40) PxCores.Active(sb, k.ToString());
                sb.Append('s'); State(sb, k, rb);
                DropPile.States(sb, extras, k);
                DropContacts.Flush(sb, k);
                path.Encapsulate(rb.position);
                DropPile.Encapsulate(ref path, extras);
            }
            DropContacts.End();
            DropPile.Kill(extras, false);
            if (ground == null) DropWorld.Near(sb, path);
            DropPile.Kill(extras, true);
            if (prop != null)
            {
                foreach (var c in prop.GetComponentsInChildren<Collider>())
                    if (c.enabled && !c.isTrigger) { Col(sb, null, c, "ncol " + SceneDump.Owner(c)); DropWorld.Rb(sb, c); }
                prop.Kill();
            }
            if (entity != null) entity.Kill();
            else UnityEngine.Object.DestroyImmediate(body);
            if (ground != null) UnityEngine.Object.DestroyImmediate(ground);
            Physics.SyncTransforms();
        }

        /// The `body` line's fields (newline included).
        internal static void BodyFields(StringBuilder sb, Rigidbody rb)
        {
            F4(sb, rb.mass); V(sb, rb.inertiaTensor); Q(sb, rb.inertiaTensorRotation); V(sb, rb.centerOfMass);
            F4(sb, rb.linearDamping); F4(sb, rb.angularDamping); F4(sb, rb.sleepThreshold); F4(sb, rb.maxAngularVelocity);
            F4(sb, rb.maxDepenetrationVelocity);
            sb.Append(' ').Append(rb.solverIterations).Append(' ').Append(rb.solverVelocityIterations)
              .Append(' ').Append(rb.collisionDetectionMode).Append(' ').Append(rb.interpolation)
              .Append(' ').Append(rb.isKinematic ? 1 : 0).Append(' ').Append(rb.useGravity ? 1 : 0)
              .Append(' ').Append(rb.gameObject.layer).Append(' ').Append(rb.constraints);
            V(sb, rb.worldCenterOfMass); sb.Append('\n');
        }

        /// One collider, posed relative to `frame` (null: world), as `col` or, with `tag`, that line tag.
        internal static void Col(StringBuilder sb, Transform frame, Collider c, string tag = "col", bool verts = true)
        {
            sb.Append(tag).Append(' ').Append(c.GetType().Name).Append(' ').Append(c.isTrigger ? 1 : 0)
              .Append(' ').Append(c.enabled && c.gameObject.activeInHierarchy ? 1 : 0).Append(' ').Append(c.gameObject.layer);
            if (frame == null) { V(sb, c.transform.position); Q(sb, c.transform.rotation); }
            else { V(sb, frame.InverseTransformPoint(c.transform.position)); Q(sb, Quaternion.Inverse(frame.rotation) * c.transform.rotation); }
            V(sb, c.transform.lossyScale); F4(sb, c.contactOffset); Mat(sb, c);
            V(sb, c.bounds.min); V(sb, c.bounds.max);
            switch (c)
            {
                case BoxCollider b: V(sb, b.center); V(sb, b.size); break;
                case SphereCollider s: V(sb, s.center); F4(sb, s.radius); break;
                case CapsuleCollider k: V(sb, k.center); F4(sb, k.radius); F4(sb, k.height); sb.Append(' ').Append(k.direction); break;
                case MeshCollider m:
                    var mesh = m.sharedMesh;
                    sb.Append(' ').Append(m.convex ? 1 : 0).Append(' ').Append((int)m.cookingOptions)
                      .Append(' ').Append(mesh == null ? "null" : mesh.name.Length == 0 ? "-" : mesh.name.Replace(' ', '_'));
                    if (!verts) sb.Append(" skipped ").Append(mesh != null ? mesh.vertexCount : 0);
                    else if (mesh != null && mesh.isReadable && mesh.vertexCount <= 1 << 20)
                    {
                        var vs = mesh.vertices;
                        var tris = mesh.triangles;
                        sb.Append(' ').Append(vs.Length);
                        foreach (var v in vs) V(sb, v);
                        sb.Append(' ').Append(tris.Length / 3);
                        foreach (var i in tris) sb.Append(' ').Append(i);
                    }
                    else sb.Append(" unreadable ").Append(mesh != null ? mesh.vertexCount : 0);
                    break;
            }
            sb.Append('\n');
        }

        /// A state line's fields after its tag: step, pose, velocities, sleeping (newline included).
        internal static void State(StringBuilder sb, int k, Rigidbody rb)
        {
            sb.Append(' ').Append(k); V(sb, rb.position); Q(sb, rb.rotation); V(sb, rb.linearVelocity); V(sb, rb.angularVelocity);
            sb.Append(' ').Append(rb.IsSleeping() ? 1 : 0).Append('\n');
        }

        private static void Mat(StringBuilder sb, Collider c)
        {
            var m = c.sharedMaterial;
            if (m == null) { sb.Append(" def"); return; }
            sb.Append(" mat"); F4(sb, m.staticFriction); F4(sb, m.dynamicFriction); F4(sb, m.bounciness);
            sb.Append(' ').Append((int)m.frictionCombine).Append(' ').Append((int)m.bounceCombine);
        }

        internal static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");
        internal static void F4(StringBuilder sb, float v) => sb.Append(' ').Append(H(v));
        internal static void V(StringBuilder sb, Vector3 v) { F4(sb, v.x); F4(sb, v.y); F4(sb, v.z); }
        internal static void Q(StringBuilder sb, Quaternion q) { F4(sb, q.x); F4(sb, q.y); F4(sb, q.z); F4(sb, q.w); }
    }
}
