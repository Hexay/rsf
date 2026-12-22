using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// The vehicle parts of components.json, in prefab space: a mountable's <c>mountAnchor</c> and
    /// <c>dismountPositions</c> (BaseMountable.MountPlayer / GetDismountPosition), a ground vehicle's
    /// <c>waterloggedPoint</c>, a submarine's <c>torpedoFiringPoint</c>, a turret gun's <c>MuzzlePoint</c>, and every <c>TriggerHurtNotChild</c> (siege weapons, vehicles) with its
    /// collider.
    /// </summary>
    internal static class VehicleDump
    {
        private static readonly System.Reflection.FieldInfo WaterloggedPoint = HarmonyLib.AccessTools.Field(typeof(GroundVehicle), "waterloggedPoint");
        private static readonly System.Reflection.FieldInfo TorpedoFiringPoint = HarmonyLib.AccessTools.Field(typeof(BaseSubmarine), "torpedoFiringPoint");

        public static void Add(Ser ser, GameObject go, BaseEntity ent, List<object> comps)
        {
            if (ent is BaseMountable m)
            {
                var d = Obj("MountPoints");
                d["mountAnchor"] = m.mountAnchor != null ? Pose(ser, go.transform, m.mountAnchor) : null;
                d["eyePositionOverride"] = m.eyePositionOverride != null ? Pose(ser, go.transform, m.eyePositionOverride) : null;
                d["eyeCenterOverride"] = m.eyeCenterOverride != null ? Pose(ser, go.transform, m.eyeCenterOverride) : null;
                var dis = new List<object>();
                foreach (var t in m.dismountPositions ?? new Transform[0])
                    dis.Add(t != null ? ser.Value(go.transform.InverseTransformPoint(t.position)) : null);
                d["dismountPositions"] = dis;
                if (ent is MotorRowboat boat)
                {
                    var still = new List<object>();
                    foreach (var t in boat.stationaryDismounts ?? new Transform[0])
                        still.Add(t != null ? ser.Value(go.transform.InverseTransformPoint(t.position)) : null);
                    d["stationaryDismounts"] = still;
                }
                comps.Add(d);
            }
            if (ent is BallistaGun gun) BallistaDump.Add(ser, go, gun, comps);
            // VehicleEngineController.IsWaterlogged tests this point (GroundVehicle.waterloggedPoint).
            if (ent is GroundVehicle gv && WaterloggedPoint.GetValue(gv) is Transform wp && wp != null)
            {
                var d = Obj("Waterlogged");
                d["position"] = ser.Value(go.transform.InverseTransformPoint(wp.position));
                d["$path"] = Path(wp, go.transform);
                comps.Add(d);
            }
            // BaseSubmarine.SteeringAndFiring launches from torpedoFiringPoint.position / .forward.
            if (ent is BaseSubmarine sub && TorpedoFiringPoint.GetValue(sub) is Transform tp && tp != null)
            {
                var d = Pose(ser, go.transform, tp);
                d["$type"] = "TorpedoFiringPoint";
                comps.Add(d);
            }
            // AttackHelicopterRockets.TryFireRocket / AttackHelicopter.LaunchFlare / AttackHelicopterTurret aim.
            if (ent is AttackHelicopterRockets) Poses(ser, go, ent, comps, "AttackHeliRocketMuzzles", "rocketMuzzlePositions");
            if (ent is AttackHelicopter) Poses(ser, go, ent, comps, "AttackHeliFlarePoints", "leftFlareLaunchPos", "rightFlareLaunchPos");
            if (ent is AttackHelicopterTurret) Poses(ser, go, ent, comps, "AttackHeliTurretNodes", "turretSocket", "turretHorizontal", "turretVertical");
            // AutoTurret.TryAddWeaponToTurret aligns a turret gun by its MuzzleTransform (muzzleYOffset).
            if (ent is BaseProjectile bp && bp.IsUsableByTurret) Poses(ser, go, ent, comps, "TurretMuzzle", "MuzzlePoint");
            // HotAirBalloon.UpdateIsGrounded / MLRS aim chain / BatteringRam.ScanEntities / Catapult fire / siege explosive.
            if (ent is HotAirBalloon) Poses(ser, go, ent, comps, "BalloonNodes", "groundSample", "engineHeight", "buoyancyPoint");
            if (ent is MLRS) Poses(ser, go, ent, comps, "MLRSNodes", "hRotator", "vRotator", "firingPoint");
            if (ent is BatteringRam) Poses(ser, go, ent, comps, "RamNodes", "damagePoint");
            if (ent is Catapult) Poses(ser, go, ent, comps, "CatapultNodes", "muzzle");
            if (ent is DeployableSiegeExplosive) Poses(ser, go, ent, comps, "SiegeExplosiveNodes", "ExplosionSpawnPoint");
            if (ent is HotAirBalloonEquipment eq && eq.healthThresholdToggle != null) Thresholds(eq.healthThresholdToggle, comps);
            foreach (var h in go.GetComponentsInChildren<TriggerHurtNotChild>(true))
            {
                var d = ser.Expand(h);
                d["$path"] = Path(h.transform, go.transform);
                d["$active"] = h.gameObject.activeInHierarchy;
                d["$inactiveSelf"] = InactiveSelf(h.transform, go.transform);
                d["$enabled"] = h.enabled;
                d["$interestLayers"] = h.InterestLayers.value;
                var cols = new List<object>();
                foreach (var c in h.GetComponents<Collider>()) cols.Add(Collider(ser, go.transform, c));
                d["$colliders"] = cols;
                comps.Add(d);
            }
        }

        /// Names of the nodes from `t` up to (not including) `root` whose own `activeSelf` is off.
        internal static List<object> InactiveSelf(Transform t, Transform root)
        {
            var off = new List<object>();
            for (var x = t; x != null && x != root; x = x.parent)
                if (!x.gameObject.activeSelf) off.Add(x.name);
            return off;
        }

        /// Transform fields (single or array) as prefab-space poses plus their local TRS, in field order.
        private static void Poses(Ser ser, GameObject go, BaseEntity ent, List<object> comps, string type, params string[] fields)
        {
            var d = Obj(type);
            foreach (var name in fields)
            {
                var v = HarmonyLib.AccessTools.Field(ent.GetType(), name)?.GetValue(ent);
                var ts = v is Transform[] arr ? arr : v is Transform one ? new[] { one } : new Transform[0];
                var list = new List<object>();
                foreach (var tr in ts)
                {
                    if (tr == null) { list.Add(null); continue; }
                    var p = Pose(ser, go.transform, tr);
                    p["localPosition"] = ser.Value(tr.localPosition);
                    p["localRotation"] = ser.Value(tr.localRotation);
                    p["localScale"] = ser.Value(tr.localScale);
                    list.Add(p);
                }
                d[name] = list;
            }
            comps.Add(d);
        }

        /// HealthThresholdToggle.entries (private): HotAirBalloonEquipment's DetachedPanelsSync mask.
        private static void Thresholds(HealthThresholdToggle t, List<object> comps)
        {
            var d = Obj("HealthThresholds");
            var list = new List<object>();
            if (HarmonyLib.AccessTools.Field(typeof(HealthThresholdToggle), "entries")?.GetValue(t) is HealthThresholdToggle.ThresholdEntry[] es)
                foreach (var e in es)
                    list.Add(new SortedDictionary<string, object>(StringComparer.Ordinal)
                    {
                        ["disableAtHealthFraction"] = e.disableAtHealthFraction,
                        ["side"] = e.side.ToString(),
                    });
            d["entries"] = list;
            comps.Add(d);
        }

        private static SortedDictionary<string, object> Obj(string type) =>
            new SortedDictionary<string, object>(StringComparer.Ordinal) { ["$type"] = type };

        private static SortedDictionary<string, object> Pose(Ser ser, Transform root, Transform t) =>
            new SortedDictionary<string, object>(StringComparer.Ordinal)
            {
                ["position"] = ser.Value(root.InverseTransformPoint(t.position)),
                ["rotation"] = ser.Value(Quaternion.Inverse(root.rotation) * t.rotation),
                ["$path"] = Path(t, root),
            };

        internal static SortedDictionary<string, object> Collider(Ser ser, Transform root, Collider c)
        {
            var d = Obj(c.GetType().Name);
            d["isTrigger"] = c.isTrigger;
            d["enabled"] = c.enabled;
            d["rotation"] = ser.Value(Quaternion.Inverse(root.rotation) * c.transform.rotation);
            d["lossyScale"] = ser.Value(c.transform.lossyScale);
            switch (c)
            {
                case BoxCollider b:
                    d["center"] = ser.Value(root.InverseTransformPoint(b.transform.TransformPoint(b.center)));
                    d["size"] = ser.Value(b.size);
                    break;
                case SphereCollider s:
                    d["center"] = ser.Value(root.InverseTransformPoint(s.transform.TransformPoint(s.center)));
                    d["radius"] = s.radius;
                    break;
                case CapsuleCollider k:
                    d["center"] = ser.Value(root.InverseTransformPoint(k.transform.TransformPoint(k.center)));
                    d["radius"] = k.radius;
                    d["height"] = k.height;
                    d["direction"] = k.direction;
                    break;
                default:
                    d["boundsCenter"] = ser.Value(root.InverseTransformPoint(c.bounds.center));
                    d["boundsSize"] = ser.Value(c.bounds.size);
                    // Gotcha: an inactive prefab's collider has empty bounds; its mesh still has them
                    if (c is MeshCollider m && m.sharedMesh != null)
                    {
                        d["meshCenter"] = ser.Value(root.InverseTransformPoint(m.transform.TransformPoint(m.sharedMesh.bounds.center)));
                        d["meshSize"] = ser.Value(m.sharedMesh.bounds.size);
                    }
                    break;
            }
            return d;
        }

        internal static string Path(Transform t, Transform root)
        {
            var parts = new List<string>();
            for (; t != null && t != root; t = t.parent) parts.Add(t.name);
            parts.Reverse();
            return string.Join("/", parts);
        }
    }
}
