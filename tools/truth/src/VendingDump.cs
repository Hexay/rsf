using System.Collections.Generic;
using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// vending.json: every NPCVendingMachine prefab (`prefabs`: path → RefillTime, StartingStock,
    /// its default `vendingOrders` and `alternativeVendingOrders` names, an InvisibleVendingMachine's
    /// `canRefreshOrders` and `vmoManifest` names in index order) and each NPCVendingOrder
    /// (`orders`: name → AllowedEras and its entries); the server's `era`.
    /// </summary>
    internal static class VendingDump
    {
        public static void Vending(Out o)
        {
            var prefabs = Out.Obj();
            var orders = Out.Obj();
            void Add(NPCVendingOrder v)
            {
                if (v == null || orders.ContainsKey(v.name)) return;
                var rec = Out.Obj();
                rec["eras"] = (v.AllowedEras ?? new Rust.Era[0]).Select(e => e.ToString()).ToList();
                rec["entries"] = (v.orders ?? new NPCVendingOrder.Entry[0]).Select(Entry).ToList();
                orders[v.name] = rec;
            }
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var vm = go == null ? null : go.GetComponent<NPCVendingMachine>();
                if (vm == null) continue;
                var rec = Out.Obj();
                rec["prefabID"] = e.Value;
                rec["type"] = vm.GetType().Name;
                rec["refillTime"] = vm.RefillTime;
                rec["startingStock"] = vm.StartingStock;
                rec["vendingOrders"] = vm.vendingOrders == null ? null : vm.vendingOrders.name;
                rec["alternatives"] = (vm.alternativeVendingOrders ?? new NPCVendingOrder[0]).Select(v => v == null ? null : v.name).ToList();
                Add(vm.vendingOrders);
                foreach (var v in vm.alternativeVendingOrders ?? new NPCVendingOrder[0]) Add(v);
                if (vm is InvisibleVendingMachine inv)
                {
                    rec["canRefreshOrders"] = inv.canRefreshOrders;
                    var list = inv.vmoManifest == null ? new NPCVendingOrder[0] : inv.vmoManifest.orderList;
                    rec["vmoManifest"] = list.Select(v => v == null ? null : v.name).ToList();
                    foreach (var v in list) Add(v);
                }
                prefabs[e.Key] = rec;
            }
            var tree = Out.Obj();
            tree["era"] = ConVar.Server.Era.ToString();
            tree["prefabs"] = prefabs;
            tree["orders"] = orders;
            o.Write("vending.json", tree, prefabs.Count);
        }

        private static SortedDictionary<string, object> Entry(NPCVendingOrder.Entry x)
        {
            var r = Out.Obj();
            r["sellItem"] = x.sellItem == null ? null : x.sellItem.shortname;
            r["sellItemAmount"] = x.sellItemAmount;
            r["sellItemAsBP"] = x.sellItemAsBP;
            r["currencyItem"] = x.currencyItem == null ? null : x.currencyItem.shortname;
            r["currencyAmount"] = x.currencyAmount;
            r["currencyAsBP"] = x.currencyAsBP;
            r["maxStock"] = x.maxStock;
            r["refillAmount"] = x.refillAmount;
            r["refillDelay"] = x.refillDelay;
            var d = x.randomDetails;
            r["random"] = new SortedDictionary<string, object>
            {
                ["useRandom"] = d.useRandom, ["weight"] = d.weight, ["minPrice"] = d.minPrice, ["maxPrice"] = d.maxPrice,
                ["veryLowPriceChance"] = d.veryLowPriceChance, ["veryLowPriceMin"] = d.veryLowPriceMin, ["veryLowPriceMax"] = d.veryLowPriceMax,
            };
            return r;
        }
    }
}
