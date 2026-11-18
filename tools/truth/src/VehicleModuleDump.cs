using System;
using System.Collections.Generic;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// vehiclemodules.json: each spawned modular car's live collider state once its modules are
    /// added (ModuleEntityAdded run at once instead of next frame). Per car: prefab, and per entity
    /// (chassis, modules by socket) every Collider under it (inactive included) with its path,
    /// type, layer, isTrigger, enabled, activeInHierarchy and the inactive node above it; per
    /// module its conditionals' target paths and IsActive. Staged, not read by the server.
    /// </summary>
    internal static class VehicleModuleDump
    {
        private static readonly string[] Cars =
        {
            "assets/content/vehicles/modularcar/2module_car_spawned.entity.prefab",
            "assets/content/vehicles/modularcar/3module_car_spawned.entity.prefab",
            "assets/content/vehicles/modularcar/4module_car_spawned.entity.prefab",
        };

        private const int Spawns = 8;

        public static void Modules(Out o)
        {
            var added = AccessTools.Method(typeof(BaseModularVehicle), "ModuleEntityAdded");
            var conds = AccessTools.Field(typeof(BaseVehicleModule), "conditionals");
            var cars = new List<object>();
            foreach (var path in Cars)
                for (var n = 0; n < Spawns; n++)
                {
                    var car = GameManager.server.CreateEntity(path, new Vector3(0f, 900f, 0f), Quaternion.identity) as BaseModularVehicle;
                    if (car == null) continue;
                    car.Spawn();
                    var kids = new List<BaseVehicleModule>();
                    foreach (var c in car.children)
                        if (c is BaseVehicleModule m) kids.Add(m);
                    foreach (var m in kids) added.Invoke(car, new object[] { m });
                    var rec = Out.Obj();
                    rec["prefab"] = path;
                    rec["chassis"] = Colliders(car.transform, car);
                    var mods = new List<object>();
                    foreach (var m in car.AttachedModuleEntities)
                    {
                        var d = Out.Obj();
                        d["prefab"] = m.PrefabName;
                        d["socket"] = m.FirstSocketIndex;
                        d["colliders"] = Colliders(m.transform, m);
                        var cl = new List<object>();
                        foreach (var c in (List<Rust.Modular.ConditionalObject>)conds.GetValue(m))
                        {
                            var e = Out.Obj();
                            e["path"] = c.gameObject == null ? null : VehicleDump.Path(c.gameObject.transform, m.transform);
                            e["active"] = c.IsActive.HasValue ? (object)c.IsActive.Value : null;
                            cl.Add(e);
                        }
                        d["conditionals"] = cl;
                        mods.Add(d);
                    }
                    rec["modules"] = mods;
                    cars.Add(rec);
                    car.Kill();
                }
            o.Write("vehiclemodules.json", cars, cars.Count);
        }

        private static List<object> Colliders(Transform root, BaseEntity owner)
        {
            var r = new List<object>();
            foreach (var c in root.GetComponentsInChildren<Collider>(true))
            {
                if (c.gameObject.ToBaseEntity() != owner) continue;
                var d = Out.Obj();
                d["path"] = VehicleDump.Path(c.transform, root);
                d["type"] = c.GetType().Name;
                d["layer"] = c.gameObject.layer;
                d["isTrigger"] = c.isTrigger;
                d["enabled"] = c.enabled;
                d["activeInHierarchy"] = c.gameObject.activeInHierarchy;
                var off = c.transform;
                while (off != null && off != root.parent && off.gameObject.activeSelf) off = off.parent;
                d["inactiveAt"] = off == null || off == root.parent ? null : VehicleDump.Path(off, root);
                r.Add(d);
            }
            return r;
        }
    }
}
