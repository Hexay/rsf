using System;
using System.Collections;
using System.Collections.Generic;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// cranes.json: the harbor container cranes (docs/server/EVENTS.md § Cargo ship). `crane`: the
    /// pickup crane prefab's fields (HeliDump.Fields) and transform chains; `container`: the
    /// CargoShipContainer prefab's `bounds` and variant count; `destinations`: the cargo ship
    /// prefab's CargoShipContainerDestination chains with their layout (-1 outside every layout).
    /// World-dependent (run on the world the check uses): `live`, each
    /// `HarborCraneContainerPickup.AllCranes` entry after ServerInit in list order (pose,
    /// ServerTowerGrab, `startForward`, `Stacks` in Vis.Components order). Floats as hex bits.
    /// </summary>
    internal static class CraneDump
    {
        private const string CranePath = "assets/content/structures/harbor/cranes/harbor_crane_dynamic_pickup.prefab";
        private const string ShipPath = "assets/content/vehicles/boats/cargoship/cargoshiptest.prefab";

        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        private static List<object> Q(Quaternion q) => new List<object> { H(q.x), H(q.y), H(q.z), H(q.w) };

        public static void Cranes(Out o)
        {
            var root = Out.Obj();
            var go = Game.Prefab(CranePath);
            var crane = go == null ? null : go.GetComponent<HarborCraneContainerPickup>();
            if (crane != null)
            {
                var transforms = Out.Obj();
                var rec = HeliDump.Fields(crane, go.transform, transforms);
                rec["$base"] = HeliDump.Fields(new BaseFields(crane), go.transform, transforms);
                root["crane"] = rec;
                root["transforms"] = transforms;
                root["container"] = Container(crane.ContainerPrefab.resourcePath);
            }
            root["destinations"] = Destinations();
            root["live"] = Live();
            o.Write("cranes.json", root, crane == null ? 0 : 1);
        }

        /// HarborCrane's own transforms (Fields reads one type's fields).
        private sealed class BaseFields
        {
            public Transform CraneGrab, ArmRoot, ArmSupportLower, ArmSupportUpper;

            public BaseFields(HarborCrane c)
            {
                CraneGrab = c.CraneGrab;
                ArmRoot = c.ArmRoot;
                ArmSupportLower = c.ArmSupportLower;
                ArmSupportUpper = c.ArmSupportUpper;
            }
        }

        private static SortedDictionary<string, object> Container(string path)
        {
            var r = Out.Obj();
            var ent = Game.Prefab(path)?.GetComponent<CargoShipContainer>();
            r["path"] = path;
            if (ent == null) return r;
            r["boundsCenter"] = V(ent.bounds.center);
            r["boundsSize"] = V(ent.bounds.size);
            r["variants"] = ent.DressingVariants?.Length ?? 0;
            return r;
        }

        private static List<object> Destinations()
        {
            var r = new List<object>();
            var go = Game.Prefab(ShipPath);
            var ship = go == null ? null : go.GetComponent<CargoShip>();
            if (ship == null) return r;
            foreach (var d in go.GetComponentsInChildren<CargoShipContainerDestination>(true))
            {
                var rec = Out.Obj();
                rec["$chain"] = HeliDump.ChainOf(d.transform, go.transform);
                rec["$activeSelf"] = d.gameObject.activeSelf;
                int layout = -1;
                for (int i = 0; i < (ship.layouts?.Length ?? 0); i++)
                    if (ship.layouts[i] != null && d.transform.IsChildOf(ship.layouts[i].transform)) layout = i;
                rec["$layout"] = layout;
                r.Add(rec);
            }
            return r;
        }

        private static List<object> Live()
        {
            var r = new List<object>();
            var t = typeof(HarborCraneContainerPickup);
            foreach (var c in HarborCraneContainerPickup.AllCranes)
            {
                if (c == null || c.isClient) continue;
                var rec = Out.Obj();
                rec["netId"] = c.net?.ID.Value ?? 0;
                rec["prefabID"] = c.prefabID;
                rec["position"] = V(c.transform.position);
                rec["rotation"] = Q(c.transform.rotation);
                rec["startForward"] = V((Vector3)AccessTools.Field(t, "startForward").GetValue(c));
                rec["towerGrabLocal"] = V(c.ServerTowerGrab.localPosition);
                rec["towerGrab"] = V(c.ServerTowerGrab.position);
                rec["craneGrab"] = c.CraneGrab == null ? null : V(c.CraneGrab.position);
                var stacks = new List<object>();
                foreach (var s in (IList)AccessTools.Field(t, "Stacks").GetValue(c))
                {
                    var st = s.GetType();
                    var root = (Transform)AccessTools.Field(st, "RootPoint").GetValue(s);
                    var sr = Out.Obj();
                    sr["position"] = V(root.position);
                    sr["rotation"] = Q(root.rotation);
                    sr["maxStackSize"] = (int)AccessTools.Field(st, "MaxStackSize").GetValue(s);
                    stacks.Add(sr);
                }
                rec["stacks"] = stacks;
                r.Add(rec);
            }
            return r;
        }
    }
}
