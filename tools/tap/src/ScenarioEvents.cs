using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.dumpev`: the event world check's dump (docs/server/EVENTS.md) — one line per live event
    /// entity, by net id: `[rsf-tap] ev <netid> <type> <pos> <rot xyzw> <flags> <extra>` (floats as
    /// bits). Extra: a CargoPlane's `secondsToTake secondsTaken dropped dropPosition`, a SupplyDrop's
    /// `isLootable` and its items (`shortname:amount` by slot), a bot BasePlayer's health and lifestate,
    /// a CargoShip's state and its riders (ScenarioCargo), an F15's `movePosition altitude
    /// blockTurningFor turnSeconds isRetiring`, a GunTrap's or FlameTurret's (ScenarioTurrets).
    /// </summary>
    internal static class ScenarioEvents
    {
        private static readonly string[] Types =
        {
            "CargoPlane", "SupplyDrop", "SupplySignal", "PatrolHelicopter", "LockedByEntCrate", "HelicopterDebris", "FireBall",
            "BasePlayer", "TimedExplosive", "FlameExplosive", "BoxStorage", "CargoShip", "CH47HelicopterAIController",
            "HackableLockedCrate", "BradleyAPC", "ServerGib", "F15", "DieselEngine", "ExcavatorArm", "ExcavatorOutputPile",
            "HarborCraneContainerPickup", "CargoShipContainer", "GunTrap", "FlameTurret",
        };

        private static string Loot(StorageContainer c) =>
            string.Join(",", c.inventory?.itemList.OrderBy(i => i.position).Select(i => $"{i.info.shortname}:{i.amount}") ?? Enumerable.Empty<string>());

        // movedAmount currentTurnThrottle resourceMiningIndex pending amounts (bits, comma-joined)
        private static string Arm(ExcavatorArm a)
        {
            var pending = (ItemAmount[])AccessTools.Field(typeof(ExcavatorArm), "pendingResources").GetValue(a) ?? new ItemAmount[0];
            var idx = AccessTools.Field(typeof(ExcavatorArm), "resourceMiningIndex").GetValue(a);
            return $"{F(a, "movedAmount")} {F(a, "currentTurnThrottle")} {idx} {string.Join(",", pending.Select(p => $"0x{Bits(p.amount):x8}"))}";
        }

        private static uint Bits(float f) => BitConverter.ToUInt32(BitConverter.GetBytes(f), 0);

        private static string Hex(Vector3 v) => $"0x{Bits(v.x):x8} 0x{Bits(v.y):x8} 0x{Bits(v.z):x8}";

        private static string F(object o, string field) => $"0x{Bits((float)AccessTools.Field(o.GetType(), field).GetValue(o)):x8}";

        public static void Dump(ConsoleSystem.Arg arg)
        {
            var n = 0;
            var live = BaseNetworkable.serverEntities.OfType<BaseEntity>()
                .Where(e => !e.IsDestroyed && (Types.Contains(e.GetType().Name) || ScenarioCargo.IsShipChild(e) || ScenarioCh47.CarrierOf(e) != null))
                .OrderBy(e => e.net.ID.Value);
            foreach (var e in live)
            {
                if (ScenarioCargo.IsShipChild(e))
                {
                    Debug.Log($"[rsf-tap] ev {e.net.ID.Value} {e.GetType().Name} {ScenarioCargo.Line(e)}");
                    n++;
                    continue;
                }
                var carrier = ScenarioCh47.CarrierOf(e);
                if (carrier != null)
                {
                    Debug.Log($"[rsf-tap] ev {e.net.ID.Value} {e.GetType().Name} {ScenarioCh47.Line(e, carrier)}");
                    n++;
                    continue;
                }
                var r = e.transform.rotation;
                var extra = "";
                switch (e)
                {
                    case CargoPlane p:
                        var drop = (Vector3)AccessTools.Field(typeof(CargoPlane), "dropPosition").GetValue(p);
                        extra = $"{F(p, "secondsToTake")} {F(p, "secondsTaken")} {AccessTools.Field(typeof(CargoPlane), "dropped").GetValue(p)} {Hex(drop)}";
                        break;
                    case SupplyDrop d:
                        var items = d.inventory?.itemList.OrderBy(i => i.position).Select(i => $"{i.info.shortname}:{i.amount}") ?? Enumerable.Empty<string>();
                        extra = $"{d.isLootable} {string.Join(",", items)}";
                        break;
                    case PatrolHelicopter h:
                        extra = ScenarioHeli.Extra(h);
                        break;
                    case LockedByEntCrate c:
                        var loot = c.inventory?.itemList.OrderBy(i => i.position).Select(i => $"{i.info.shortname}:{i.amount}") ?? Enumerable.Empty<string>();
                        extra = string.Join(",", loot);
                        break;
                    case BasePlayer pl:
                        extra = $"0x{Bits(pl.health):x8} {(int)pl.lifestate}";
                        break;
                    case BoxStorage b:
                        extra = $"0x{Bits(b.health):x8}";
                        break;
                    case CH47HelicopterAIController ch:
                        extra = ScenarioCh47.Extra(ch);
                        break;
                    case HackableLockedCrate hc:
                        extra = ScenarioCh47.Crate(hc);
                        break;
                    case CargoShip s:
                        extra = ScenarioCargo.Extra(s);
                        break;
                    case BradleyAPC apc:
                        extra = ScenarioBradley.Extra(apc);
                        break;
                    case DieselEngine de:
                        extra = $"{F(de, "cachedFuelTime")} {Loot(de)}";
                        break;
                    case ExcavatorOutputPile pile:
                        extra = Loot(pile);
                        break;
                    case HarborCraneContainerPickup crane:
                        extra = ScenarioCargo.Crane(crane);
                        break;
                    case CargoShipContainer box:
                        extra = ScenarioCargo.Container(box);
                        break;
                    case GunTrap gt:
                        extra = ScenarioTurrets.GunTrap(gt);
                        break;
                    case FlameTurret ft:
                        extra = ScenarioTurrets.Flame(ft);
                        break;
                    case ExcavatorArm arm:
                        extra = Arm(arm);
                        break;
                    case F15 jet:
                        var move = (Vector3)AccessTools.Field(typeof(F15), "movePosition").GetValue(jet);
                        extra = $"{Hex(move)} 0x{Bits(jet.altitude):x8} {F(jet, "blockTurningFor")} {F(jet, "turnSeconds")} {AccessTools.Field(typeof(F15), "isRetiring").GetValue(jet)}";
                        break;
                }
                Debug.Log($"[rsf-tap] ev {e.net.ID.Value} {e.GetType().Name} {Hex(e.transform.position)} 0x{Bits(r.x):x8} 0x{Bits(r.y):x8} 0x{Bits(r.z):x8} 0x{Bits(r.w):x8} {(int)e.flags} {extra}");
                n++;
            }
            n += ScenarioPuzzle.Dump();
            n += ScenarioDeepSea.Dump();
            arg.ReplyWith($"rsf.dumpev {n}");
        }

        /// `rsf.dumptype <Type>`: `[rsf-tap] typed <netid> <prefabID> <pos> <rot xyzw> <localScale>`
        /// (bits) per live entity of exactly that type (population spawns such as DiveSite).
        public static void DumpType(ConsoleSystem.Arg arg)
        {
            var type = arg.GetString(0);
            var live = BaseNetworkable.serverEntities.OfType<BaseEntity>()
                .Where(e => !e.IsDestroyed && e.GetType().Name == type)
                .OrderBy(e => e.net.ID.Value).ToList();
            foreach (var e in live)
            {
                var r = e.transform.rotation;
                Debug.Log($"[rsf-tap] typed {e.net.ID.Value} {e.prefabID} {Hex(e.transform.position)} 0x{Bits(r.x):x8} 0x{Bits(r.y):x8} 0x{Bits(r.z):x8} 0x{Bits(r.w):x8} {Hex(e.transform.localScale)}");
            }
            arg.ReplyWith($"rsf.dumptype {live.Count}");
        }
    }
}
