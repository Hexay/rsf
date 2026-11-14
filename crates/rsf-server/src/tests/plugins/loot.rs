//! A BetterLoot-style fill in OnLootSpawn (clear, capacity, own items, `true`) reaches the server's
//! container at spawn and at a refresh; a LootMultiplier-style edit outside a hook goes back too.

use super::super::harness::Harness;
use super::{entity, run};
use crate::loot::LootInventory;

pub(super) const LOOT: &str = r#"
using System.Linq;

namespace Oxide.Plugins
{
    [Info("RsfLoot", "rsf", "1.0.0")]
    class RsfLoot : RustPlugin
    {
        bool fill;
        int fills;

        object OnLootSpawn(LootContainer container)
        {
            if (!fill) return null;
            if (container.inventory == null) container.CreateInventory(true);
            var inv = container.inventory;
            inv.capacity = 12;
            inv.Clear();
            fills++;
            ItemManager.CreateByName("scrap", 7 + fills).MoveToContainer(inv);
            ItemManager.CreateByName("wood", 300, 42UL).MoveToContainer(inv);
            inv.MarkDirty();
            return true;
        }

        StorageContainer Find(ConsoleSystem.Arg arg) =>
            BaseNetworkable.serverEntities.Find(new NetworkableId(ulong.Parse(arg.GetString(0)))) as StorageContainer;

        [ConsoleCommand("rsf.lootfill")]
        void Fill(ConsoleSystem.Arg arg) { fill = arg.GetString(0) == "on"; arg.ReplyWith("ok"); }

        [ConsoleCommand("rsf.lootitems")]
        void Items(ConsoleSystem.Arg arg) =>
            arg.ReplyWith(string.Join(",", Find(arg).inventory.itemList.Select(i => i.info.shortname + "x" + i.amount)));

        [ConsoleCommand("rsf.lootdouble")]
        void Double(ConsoleSystem.Arg arg)
        {
            foreach (var item in Find(arg).inventory.itemList) item.amount *= 2;
            arg.ReplyWith("ok");
        }

        // SimpleLoot's OnLootSpawn: clear, PopulateLoot, read what it put in.
        [ConsoleCommand("rsf.lootcall")]
        void Call(ConsoleSystem.Arg arg)
        {
            var c = (LootContainer)Find(arg);
            if (arg.GetString(1) == "spawn") c.SpawnLoot();
            else { c.inventory.Clear(); c.PopulateLoot(); }
            arg.ReplyWith(c.inventory.itemList.Count.ToString());
        }
    }
}
"#;

/// (shortname id, amount, skin) of the server's container, and its capacity.
fn contents(h: &Harness, id: u64) -> (Vec<(i32, i32, u64)>, i32, Vec<u64>) {
    let c = &h.sim.world().get::<LootInventory>(entity(h, id).unwrap()).unwrap().0;
    (c.items.iter().map(|i| (i.itemid, i.amount, i.skin)).collect(), c.capacity, c.items.iter().map(|i| i.uid).collect())
}

const SCRAP: i32 = -932201673;
const WOOD: i32 = -151838493;

pub(super) fn fill(h: &mut Harness) {
    assert_eq!(run(h, "rsf.lootfill on").as_deref(), Some("ok"));
    let id = super::barrel(h, 50.0);
    assert_eq!(contents(h, id).0, [(SCRAP, 8, 0), (WOOD, 300, 42)], "the plugin's fill at ServerInit");
    assert_eq!(contents(h, id).1, 12);

    let e = entity(h, id).unwrap();
    crate::loot::refresh::spawn_loot(h.sim.world_mut(), e);
    assert_eq!(contents(h, id).0, [(SCRAP, 9, 0), (WOOD, 300, 42)], "the plugin's fill at a refresh");
    assert_eq!(run(h, &format!("rsf.lootitems {id}")).as_deref(), Some("scrapx9,woodx300"), "the proxy reads the server's");

    let uids = contents(h, id).2;
    assert_eq!(run(h, &format!("rsf.lootdouble {id}")).as_deref(), Some("ok"));
    h.advance(std::time::Duration::from_millis(50));
    assert_eq!(contents(h, id).0, [(SCRAP, 18, 0), (WOOD, 600, 42)], "an edit outside a hook");
    assert_eq!(contents(h, id).2, uids, "edited items keep their uids");
    assert_eq!(run(h, "rsf.lootfill off").as_deref(), Some("ok"));

    // A plugin's own PopulateLoot / SpawnLoot run at once; the proxy reads the result in the call.
    // The harness's barrel has no table: a scrap-only one.
    let table = crate::truth::loot::LootTable { scrap_amount: 4, ..Default::default() };
    let w = h.sim.world_mut();
    w.get_resource_or_insert_with(crate::truth::loot::LootTables::default).0.insert(crate::testing::synthetic::BARREL, table);
    for how in ["populate", "spawn"] {
        let n = run(h, &format!("rsf.lootcall {id} {how}")).unwrap_or_default();
        h.advance(std::time::Duration::from_millis(50));
        assert_eq!(contents(h, id).0, [(SCRAP, 4, 0)], "{how}: cleared, then the table's scrap");
        assert_eq!(n, "1", "{how}: the proxy saw the fill");
    }
    h.sim.world_mut().resource_mut::<crate::truth::loot::LootTables>().0.remove(&crate::testing::synthetic::BARREL);
}
