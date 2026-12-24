using System;
using System.Collections.Generic;
using HarmonyLib;
using UnityEngine;
using ActorShapes = Rsf.Tap.PxShapes;

namespace Rsf.Truth
{
    /// <summary>
    /// convexhulls.json (docs/truth/TRUTH-EXTRACTOR.md): `hulls` per convex MeshCollider mesh name on a modular car or the pedal trike,
    /// vanilla's cooked Gu::ConvexHullData read from the PxConvexMesh (PhysX 4.1.2 GuConvexMeshData.h) and
    /// the source mesh's vertices when readable; `cars`: chassis built with 2module_fuel_tank, each with Unity's
    /// Rigidbody mass frame, the actor's raw mass state and its shapes as tools/tap PxShapes.Record words. All f32
    /// as hex bits. rsf-physx `convex-cook` checks its cooker and the mass port against both.
    /// </summary>
    internal static class ConvexHullDump
    {
        private const string Dir = "assets/content/vehicles/modularcar/";

        private static readonly string[][] Cars =
        {
            new[] { "car_chassis_4module.entity.prefab", "vehicle.1mod.cockpit.with.engine", "vehicle.1mod.storage", "vehicle.2mod.fuel.tank" },
            new[] { "car_chassis_3module.entity.prefab", "vehicle.1mod.cockpit.with.engine", "vehicle.2mod.fuel.tank" },
            new[] { "car_chassis_4module.entity.prefab", "vehicle.1mod.cockpit", "vehicle.1mod.engine", "vehicle.2mod.fuel.tank" },
        };

        private static string X(uint u) => u.ToString("x8");

        private static string H(float v) => X((uint)BitConverter.SingleToInt32Bits(v));

        private static List<object> Words(long at, int n)
        {
            var l = new List<object>(n);
            for (int i = 0; i < n; i++) l.Add(X((uint)PxIds.U(at + 4 * i)));
            return l;
        }

        private static List<object> F(params float[] v) => new List<object>(Array.ConvertAll(v, x => (object)H(x)));

        public static void Hulls(Out o)
        {
            var added = AccessTools.Method(typeof(BaseModularVehicle), "ModuleEntityAdded");
            var hulls = Out.Obj();
            var cars = new List<object>();
            for (int k = 0; k < Cars.Length; k++)
            {
                var spec = Cars[k];
                var car = GameManager.server.CreateEntity(Dir + spec[0], new Vector3(30f * k, 900f, 0f), Quaternion.identity) as ModularCar;
                if (car == null) continue;
                car.Spawn();
                for (int i = 1; i < spec.Length; i++)
                {
                    var item = ItemManager.CreateByName(spec[i], 1, 0uL);
                    if (item != null && !car.TryAddModule(item)) item.Remove();
                }
                foreach (var c in car.children.ToArray())
                    if (c is BaseVehicleModule m) added.Invoke(car, new object[] { m });
                Physics.SyncTransforms();
                cars.Add(Car(car, hulls));
                car.Kill();
            }
            var trike = GameManager.server.CreateEntity("assets/content/vehicles/bikes/pedaltrike.prefab", new Vector3(30f * Cars.Length, 900f, 0f), Quaternion.identity);
            if (trike != null)
            {
                trike.Spawn();
                Physics.SyncTransforms();
                var rec = Out.Obj();
                Shapes(trike.GetComponent<Rigidbody>(), rec, hulls);
                trike.Kill();
            }
            var root = Out.Obj();
            root["hulls"] = hulls;
            root["cars"] = cars;
            o.Write("convexhulls.json", root, hulls.Count);
        }

        private static SortedDictionary<string, object> Car(ModularCar car, SortedDictionary<string, object> hulls)
        {
            var rb = car.GetComponent<Rigidbody>();
            var rec = Out.Obj();
            rec["prefab"] = car.PrefabName;
            var mods = new List<object>();
            foreach (var m in car.AttachedModuleEntities) mods.Add(new List<object> { m.FirstSocketIndex, m.PrefabName });
            rec["modules"] = mods;
            // the Unity reads first: they flush the pending automatic mass distribution the raw words then hold
            rec["mass"] = H(rb.mass);
            rec["centerOfMass"] = F(rb.centerOfMass.x, rb.centerOfMass.y, rb.centerOfMass.z);
            rec["inertiaTensor"] = F(rb.inertiaTensor.x, rb.inertiaTensor.y, rb.inertiaTensor.z);
            var q = rb.inertiaTensorRotation;
            rec["inertiaTensorRotation"] = F(q.x, q.y, q.z, q.w);
            var actor = PxIds.Actor(rb);
            if (actor == 0) { rec["error"] = "no actor"; return rec; }
            // Sc::BodyCore body2World, inverse inertia + mass, the stored body2Actor (tools/tap CarShapesTap.Raw)
            rec["b2w"] = Words(actor + 0x140, 7);
            rec["inv"] = Words(actor + 0x100, 4);
            rec["cm"] = Words(actor + 0xb0, 7);
            Shapes(rb, rec, hulls);
            return rec;
        }

        /// The body's shapes into `rec`, the cooked hulls among them into `hulls`.
        private static void Shapes(Rigidbody rb, SortedDictionary<string, object> rec, SortedDictionary<string, object> hulls)
        {
            var actor = PxIds.Actor(rb);
            if (actor == 0) return;
            var cols = new Dictionary<long, Collider>();
            foreach (var c in rb.GetComponentsInChildren<Collider>(true)) cols[PxIds.Native(c)] = c;
            var shapes = new List<object>();
            foreach (var s in ActorShapes.List(actor))
            {
                var w = ActorShapes.Record(s);
                shapes.Add(new List<object>(Array.ConvertAll(w, x => (object)H(x))));
                var geom = ActorShapes.Sret(s, 0x50, ActorShapes.GeomWords);
                if (geom[0] != 4 || !cols.TryGetValue(PxIds.P(s + 16), out var col) || !(col is MeshCollider mc) || mc.sharedMesh == null) continue;
                if (!hulls.ContainsKey(mc.sharedMesh.name)) hulls[mc.sharedMesh.name] = Hull(ActorShapes.ConvexMesh(geom), mc.sharedMesh, w);
            }
            rec["shapes"] = shapes;
        }

        /// Gu::ConvexHullData at mesh +0x20: mAABB (CenterExtents), mCenterOfMass, mNbEdges (u16, bit 15 = GRB data),
        /// mNbHullVertices, mNbPolygons, mPolygons, mBigConvexRawData, mInternal (radius, extents); the polygons are
        /// followed by the vertices, facesByEdges8, facesByVertices8, [verticesByEdges16], vertexData8.
        private static SortedDictionary<string, object> Hull(long mesh, Mesh src, float[] record)
        {
            var h = Out.Obj();
            var word = (uint)PxIds.U(mesh + 0x44);
            int edges = (int)(word & 0x7fff), nv = (int)(word >> 16 & 0xff), np = (int)(word >> 24 & 0xff);
            var polys = PxIds.P(mesh + 0x48);
            var verts = ActorShapes.HullVertices(mesh);
            h["aabb"] = Words(mesh + 0x20, 6);
            h["com"] = Words(mesh + 0x38, 3);
            h["nbEdges"] = word & 0xffff;
            h["internal"] = Words(mesh + 0x58, 4);
            h["vertices"] = Words(verts, 3 * nv);
            var pl = new List<object>();
            var nIndex = 0;
            for (int i = 0; i < np; i++)
            {
                var p = Words(polys + 20 * i, 5);
                nIndex += (int)((uint)PxIds.U(polys + 20 * i + 16) >> 16 & 0xff);
                pl.Add(p);
            }
            h["polygons"] = pl;
            var data8 = verts + 12 * nv + 2 * edges + 3 * nv + ((word & 0x8000) != 0 ? 4 * edges : 0);
            h["index"] = new List<object>(Array.ConvertAll(PxIds.Bytes(data8, nIndex), b => (object)(int)b));
            // getMassInformation, as PxShapes.Record words 23..35: unit-density mass, inertia (columns), centre of mass
            var mass = new List<object>();
            for (int i = 23; i < 36; i++) mass.Add(H(record[i]));
            h["massInfo"] = mass;
            if (src.isReadable)
            {
                var sv = new List<object>();
                foreach (var v in src.vertices) { sv.Add(H(v.x)); sv.Add(H(v.y)); sv.Add(H(v.z)); }
                h["source"] = sv;
            }
            return h;
        }
    }
}
