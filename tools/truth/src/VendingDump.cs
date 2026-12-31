using System.Collections.Generic;
using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// vending.json: the server's `era`; every NPCVendingMachine prefab (`prefabs`: path → `type`,
    /// `vendingOrders`, `alternativeVendingOrders` (= `alternatives`) names, `RefillTime` (=
    /// `refillTime`), `StartingStock` (= `startingStock`), `BypassDynamicPricing`, `vmoManifest` order
    /// names in index order and `canRefreshOrders` for InvisibleVendingMachine, `shopName`, prefab
    /// `flags`, the `Phrase` `translationToken`) and each NPCVendingOrder asset (`orders`: name → the
    /// asset expanded (`AllowedEras`, `orders[]` with `randomDetails`; items as `item:shortname`
    /// refs) plus `eras` and `entries` with shortnames).
    /// </summary>
    internal static class VendingDump
    {
        public static void Vending(Out o)
        {
            var ser = new Ser(maxDepth: 5, maxList: 256);
            var prefabs = Out.Obj();
            var orders = Out.Obj();
            void Add(NPCVendingOrder v)
            {
                if (v == null || orders.ContainsKey(v.name)) return;
                var rec = ser.Expand(v);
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
                rec["vendingOrders"] = vm.vendingOrders == null ? null : vm.vendingOrders.name;
                var alt = (vm.alternativeVendingOrders ?? new NPCVendingOrder[0]).Select(v => v == null ? null : v.name).ToList();
                rec["alternativeVendingOrders"] = alt;
                rec["alternatives"] = alt;
                rec["RefillTime"] = vm.RefillTime;
                rec["refillTime"] = vm.RefillTime;
                rec["StartingStock"] = vm.StartingStock;
                rec["startingStock"] = vm.StartingStock;
                rec["BypassDynamicPricing"] = vm.BypassDynamicPricing;
                rec["shopName"] = vm.shopName;
                rec["flags"] = (int)vm.flags;
                rec["translationToken"] = Token(vm);
                Add(vm.vendingOrders);
                foreach (var v in vm.alternativeVendingOrders ?? new NPCVendingOrder[0]) Add(v);
                if (vm is InvisibleVendingMachine inv)
                {
                    rec["canRefreshOrders"] = inv.canRefreshOrders;
                    var list = inv.vmoManifest == null ? new NPCVendingOrder[0] : inv.vmoManifest.orderList ?? new NPCVendingOrder[0];
                    rec["vmoManifest"] = list.Select(v => v == null ? null : v.name).ToList();
                    foreach (var v in list) Add(v);
                }
                prefabs[e.Key] = rec;
            }
            var root = Out.Obj();
            root["era"] = ConVar.Server.Era.ToString();
            root["prefabs"] = prefabs;
            root["orders"] = orders;
            o.Write("vending.json", root, prefabs.Count);
        }

        /// `Phrase.token`. Translate.Phrase lives in a DLL we don't reference (Ser.TryPhrase).
        internal static string Token(NPCVendingMachine vm)
        {
            var phrase = typeof(NPCVendingMachine).GetField("Phrase")?.GetValue(vm);
            return phrase?.GetType().GetField("token")?.GetValue(phrase) as string;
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
