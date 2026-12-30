using System;
using System.Collections.Generic;
using HarmonyLib;
using Rust.Modular;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// vehiclemodules.json (docs/server/VEHICLES.md § Module conditionals): `modules` per module
    /// prefab its `visualGroup`, sockets taken and live `conditionals` (BaseVehicleModule
    /// RefreshConditional's settings, and every Collider under the conditional's GameObject:
    /// type, layer, isTrigger, module-space centre as f32 bits; a CamperSeatConfig's `seatConfig`
    /// chains), a camper's `sleepingBagPoints`; `chassis` per car prefab, admin ones too, its
    /// sockets' (location, wheel); `cars`: spawned cars (ModuleEntityAdded run at once) with each
    /// module's socket and conditional `IsActive`, the check of a port.
    /// </summary>
    internal static class VehicleModuleDump
    {
        private static readonly string[] Cars =
        {
            "assets/content/vehicles/modularcar/2module_car_spawned.entity.prefab",
            "assets/content/vehicles/modularcar/3module_car_spawned.entity.prefab",
            "assets/content/vehicles/modularcar/4module_car_spawned.entity.prefab",
        };

        private const int Spawns = 12;

        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        public static void Modules(Out o)
        {
            var added = AccessTools.Method(typeof(BaseModularVehicle), "ModuleEntityAdded");
            var conds = AccessTools.Field(typeof(BaseVehicleModule), "conditionals");
            var sockets = AccessTools.Field(typeof(BaseModularVehicle), "moduleSockets");
            var defs = Out.Obj();
            var chassis = Out.Obj();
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
                    if (!chassis.ContainsKey(path))
                    {
                        var sl = new List<object>();
                        foreach (var s in (List<ModularVehicleSocket>)sockets.GetValue(car))
                            sl.Add(new List<object> { (int)s.LocationType, (int)s.WheelType, V(car.transform.InverseTransformPoint(s.WorldPosition)) });
                        chassis[path] = sl;
                    }
                    var rec = Out.Obj();
                    rec["prefab"] = path;
                    var mods = new List<object>();
                    foreach (var m in car.AttachedModuleEntities)
                    {
                        var list = (List<ConditionalObject>)conds.GetValue(m);
                        if (!defs.ContainsKey(m.PrefabName)) defs[m.PrefabName] = Def(m, list);
                        var d = Out.Obj();
                        d["prefab"] = m.PrefabName;
                        d["socket"] = m.FirstSocketIndex;
                        d["health"] = H(m.healthFraction);
                        var act = new List<object>();
                        foreach (var c in list) act.Add(c.IsActive.HasValue ? (object)c.IsActive.Value : null);
                        d["active"] = act;
                        mods.Add(d);
                    }
                    rec["modules"] = mods;
                    rec["lockable"] = car.IsLockable;
                    cars.Add(rec);
                    car.Kill();
                }
            // modules no preset spawns (2module_fuel_tank): their def from a lone spawn, settings and paths being per prefab
            foreach (var path in GameManifest.Current.entities)
            {
                var p = path.ToLowerInvariant();
                if (!p.StartsWith("assets/content/vehicles/modularcar/module_entities/") || defs.ContainsKey(p)) continue;
                var m = GameManager.server.CreateEntity(path, new Vector3(0f, 900f, 0f), Quaternion.identity) as BaseVehicleModule;
                if (m == null) continue;
                m.Spawn();
                defs[m.PrefabName] = Def(m, (List<ConditionalObject>)conds.GetValue(m));
                m.Kill();
            }
            // every other car: the bare chassis and the admin prefabs (car_2mod_01)
            foreach (var entity in GameManifest.Current.entities)
            {
                var path = entity.ToLowerInvariant();
                if (!path.StartsWith("assets/content/vehicles/modularcar/") || chassis.ContainsKey(path)) continue;
                if (Game.Prefab(path)?.GetComponent<BaseModularVehicle>() == null) continue;
                var car = GameManager.server.CreateEntity(path, new Vector3(0f, 900f, 0f), Quaternion.identity) as BaseModularVehicle;
                if (car == null) continue;
                car.Spawn();
                var sl = new List<object>();
                foreach (var s in (List<ModularVehicleSocket>)sockets.GetValue(car))
                    sl.Add(new List<object> { (int)s.LocationType, (int)s.WheelType, V(car.transform.InverseTransformPoint(s.WorldPosition)) });
                chassis[path] = sl;
                car.Kill();
            }
            // SpawnPreassignedModules' presets: per car, per configurationOptions entry, socket i's module prefab (null = none)
            var presets = Out.Obj();
            var settings = AccessTools.Field(typeof(ModularCar), "spawnSettings");
            foreach (var path in Cars)
            {
                var car = Game.Prefab(path)?.GetComponent<ModularCar>();
                var options = car != null ? (settings.GetValue(car) as ModularCar.SpawnSettings)?.configurationOptions : null;
                if (options == null) continue;
                var list = new List<object>();
                foreach (var cfg in options)
                {
                    var socks = new List<object>();
                    foreach (var m in cfg.socketItemDefs) socks.Add(m != null ? m.entityPrefab.resourcePath : null);
                    list.Add(socks);
                }
                presets[path] = list;
            }
            var root = Out.Obj();
            root["presets"] = presets;
            root["modules"] = defs;
            root["chassis"] = chassis;
            root["cars"] = cars;
            o.Write("vehiclemodules.json", root, defs.Count);
        }

        private static SortedDictionary<string, object> Def(BaseVehicleModule m, List<ConditionalObject> list)
        {
            var d = Out.Obj();
            d["visualGroup"] = (int)m.visualGroup;
            d["sockets"] = m.GetNumSocketsTaken();
            var cl = new List<object>();
            foreach (var c in list)
            {
                var e = Out.Obj();
                e["path"] = c.gameObject == null ? null : VehicleDump.Path(c.gameObject.transform, m.transform);
                e["restrictOnHealth"] = c.restrictOnHealth;
                e["healthMin"] = H(c.healthRestrictionMin);
                e["healthMax"] = H(c.healthRestrictionMax);
                e["restrictOnAdjacent"] = c.restrictOnAdjacent;
                e["adjacentRestriction"] = (int)c.adjacentRestriction;
                e["adjacentMatch"] = (int)c.adjacentMatch;
                e["restrictOnLockable"] = c.restrictOnLockable;
                e["lockableRestriction"] = c.lockableRestriction;
                var ss = new List<object>();
                foreach (var s in c.socketSettings)
                    ss.Add(new List<object> { s.restrictOnLocation, (int)s.locationRestriction, s.restrictOnWheel, (int)s.wheelRestriction });
                e["socketSettings"] = ss;
                var cols = new List<object>();
                if (c.gameObject != null)
                    foreach (var col in c.gameObject.GetComponentsInChildren<Collider>(true))
                    {
                        var k = Out.Obj();
                        k["path"] = VehicleDump.Path(col.transform, m.transform);
                        k["type"] = col.GetType().Name;
                        k["layer"] = col.gameObject.layer;
                        k["isTrigger"] = col.isTrigger;
                        // a disabled collider's bounds are empty: its local centre instead
                        var local = col is BoxCollider b ? b.center : col is SphereCollider s ? s.center : col is CapsuleCollider p ? p.center
                            : col is MeshCollider mc && mc.sharedMesh != null ? mc.sharedMesh.bounds.center : Vector3.zero;
                        k["center"] = V(m.transform.InverseTransformPoint(col.transform.TransformPoint(local)));
                        cols.Add(k);
                    }
                e["colliders"] = cols;
                if (c.gameObject != null && c.gameObject.TryGetComponent<CamperSeatConfig>(out var seat)) e["seatConfig"] = SeatConfig(seat, m.transform);
                cl.Add(e);
            }
            d["conditionals"] = cl;
            if (m is VehicleModuleCamper camper)
            {
                var beds = new List<object>();
                foreach (var t in camper.SleepingBagPoints ?? new Transform[0]) beds.Add(t == null ? null : HeliDump.ChainOf(t, m.transform));
                d["sleepingBagPoints"] = beds;
            }
            Usables(m, d);
            return d;
        }

        /// <summary>What RPC_Use reaches: `sliding` (VehicleModuleSlidingComponent, its parts' positions) and `buttons`.</summary>
        private static void Usables(BaseVehicleModule m, SortedDictionary<string, object> d)
        {
            var sliding = new List<object>();
            foreach (var s in (VehicleModuleSlidingComponent[])AccessTools.Field(typeof(BaseVehicleModule), "slidingComponents").GetValue(m) ?? new VehicleModuleSlidingComponent[0])
            {
                var e = Out.Obj();
                e["collider"] = s.interactionColliderName;
                e["flag"] = (int)s.flag_SliderOpen;
                e["moveTime"] = H(s.moveTime);
                var parts = new List<object>();
                foreach (var p in s.slidingParts)
                {
                    var k = Out.Obj();
                    k["path"] = p.transform == null ? null : VehicleDump.Path(p.transform, m.transform);
                    k["open"] = V(p.openPosition);
                    k["closed"] = V(p.closedPosition);
                    k["colliders"] = p.transform == null ? 0 : p.transform.GetComponentsInChildren<Collider>(true).Length;
                    parts.Add(k);
                }
                e["parts"] = parts;
                sliding.Add(e);
            }
            var buttons = new List<object>();
            foreach (var b in (VehicleModuleButtonComponent[])AccessTools.Field(typeof(BaseVehicleModule), "buttonComponents").GetValue(m) ?? new VehicleModuleButtonComponent[0])
            {
                // the server's loop ends at a null
                if (b == null) break;
                var e = Out.Obj();
                e["collider"] = b.interactionColliderName;
                e["type"] = b.GetType().Name;
                buttons.Add(e);
            }
            d["sliding"] = sliding;
            d["buttons"] = buttons;
        }

        /// <summary>VehicleModuleCamper.PostConditionalRefresh's targets, each as its local pose chain below the module.</summary>
        private static SortedDictionary<string, object> SeatConfig(CamperSeatConfig s, Transform module)
        {
            var d = Out.Obj();
            var seats = new List<object>();
            foreach (var t in s.SeatPositions ?? new Transform[0]) seats.Add(t == null ? null : HeliDump.ChainOf(t, module));
            d["seats"] = seats;
            d["stove"] = s.StovePosition == null ? null : HeliDump.ChainOf(s.StovePosition, module);
            d["storage"] = s.StoragePosition == null ? null : HeliDump.ChainOf(s.StoragePosition, module);
            return d;
        }
    }
}
