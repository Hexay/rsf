using System.Collections.Generic;

namespace Rsf.Truth
{
    internal static class ItemLootDump
    {
        /// <summary>
        /// itemloot.json: what items.json only names of the ItemModUnwrap family and ItemModSwap: the
        /// ownership phrase's token and, for an unwrap, <c>revealList</c> with its LootSpawn tree inlined
        /// as in loot.json.
        /// </summary>
        public static void ItemLoot(Out o)
        {
            var ser = new Ser(maxDepth: 40, maxList: 1024, typeof(LootSpawn));
            var list = new List<object>();
            foreach (var def in ItemManager.itemList)
            {
                var unwrap = def.GetComponent<ItemModUnwrap>();
                var swap = def.GetComponent<ItemModSwap>();
                if (unwrap == null && swap == null) continue;
                var d = Out.Obj();
                d["item"] = def.shortname;
                if (unwrap != null)
                {
                    d["unwrapToken"] = unwrap.OwnershipPhrase?.token;
                    d["revealList"] = unwrap.revealList != null ? ser.Value(unwrap.revealList) : null;
                }
                if (swap != null) d["swapToken"] = swap.OwnershipPhrase?.token;
                list.Add(d);
            }
            o.Write("itemloot.json", list, list.Count);
        }
    }
}
