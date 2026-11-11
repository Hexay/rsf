using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// vending.json: every NPCVendingMachine prefab (`prefabs`: path → `vendingOrders`,
    /// `alternativeVendingOrders` names, `RefillTime`, `StartingStock`, `vmoManifest` order names
    /// and `canRefreshOrders` for InvisibleVendingMachine, `shopName`, prefab `flags`, the `Phrase`
    /// `translationToken`) and each NPCVendingOrder asset inlined (`orders`: name →
    /// `AllowedEras`, `orders[]` entries with their `randomDetails`). Items are `item:shortname` refs.
    /// </summary>
    internal static class VendingDump
    {
        public static void Vending(Out o)
        {
            var ser = new Ser(maxDepth: 5, maxList: 256);
            var prefabs = Out.Obj();
            var orders = Out.Obj();
            void Add(NPCVendingOrder vo)
            {
                if (vo != null && !orders.ContainsKey(vo.name)) orders[vo.name] = ser.Expand(vo);
            }
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var vm = go == null ? null : go.GetComponent<NPCVendingMachine>();
                if (vm == null) continue;
                var rec = Out.Obj();
                rec["prefabID"] = e.Value;
                rec["vendingOrders"] = vm.vendingOrders == null ? null : vm.vendingOrders.name;
                var alt = new List<object>();
                foreach (var a in vm.alternativeVendingOrders ?? new NPCVendingOrder[0])
                {
                    alt.Add(a == null ? null : a.name);
                    Add(a);
                }
                rec["alternativeVendingOrders"] = alt;
                rec["RefillTime"] = vm.RefillTime;
                rec["StartingStock"] = vm.StartingStock;
                rec["BypassDynamicPricing"] = vm.BypassDynamicPricing;
                rec["shopName"] = vm.shopName;
                rec["flags"] = (int)vm.flags;
                // Translate.Phrase lives in a DLL we don't reference (Ser.TryPhrase)
                var phrase = typeof(NPCVendingMachine).GetField("Phrase")?.GetValue(vm);
                rec["translationToken"] = phrase?.GetType().GetField("token")?.GetValue(phrase) as string;
                Add(vm.vendingOrders);
                var inv = vm as InvisibleVendingMachine;
                if (inv != null) rec["canRefreshOrders"] = inv.canRefreshOrders;
                if (inv != null && inv.vmoManifest != null)
                {
                    var man = new List<object>();
                    foreach (var m in inv.vmoManifest.orderList ??new NPCVendingOrder[0])
                    {
                        man.Add(m == null ? null : m.name);
                        Add(m);
                    }
                    rec["vmoManifest"] = man;
                }
                prefabs[e.Key] = rec;
            }
            var root = Out.Obj();
            root["prefabs"] = prefabs;
            root["orders"] = orders;
            o.Write("vending.json", root, prefabs.Count);
        }
    }
}
