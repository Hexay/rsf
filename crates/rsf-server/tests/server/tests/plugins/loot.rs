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

        string vanilla;

        // BetterLoot's vanilla path: a prefab's LootSpawn tree runs on the stand-in.
        [ConsoleCommand("rsf.lootvanilla")]
        void Vanilla(ConsoleSystem.Arg arg) { vanilla = arg.GetString(0) == "off" ? null : arg.GetString(0); arg.ReplyWith("ok"); }

        string spawned = "";
        [ConsoleCommand("rsf.lootspawned")]
        void Spawned(ConsoleSystem.Arg arg) => arg.ReplyWith(spawned);

        object OnLootSpawn(LootContainer container)
        {
            if (vanilla != null)
            {
                var def = GameManager.server.FindPrefab(vanilla)?.GetComponent<LootContainer>()?.lootDefinition;
                if (def == null) return null;
                if (container.inventory == null) container.CreateInventory(true);
                container.inventory.Clear();
                // The synthetic barrel's capacity is 0; BetterLoot sets its own too.
                container.inventory.capacity = 12;
                def.SpawnIntoContainer(container.inventory);
                spawned = string.Join(",", container.inventory.itemList.Where(i => i.position >= 0).Select(i => i.info.itemid + ":" + i.amount));
                return true;
            }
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

        int added;
        void OnItemAddedToContainer(ItemContainer c, Item i) { if (fill) added++; }
        [ConsoleCommand("rsf.lootadded")]
        void Added(ConsoleSystem.Arg arg) { arg.ReplyWith(added.ToString()); added = 0; }

        bool probe;
        string seen = "";
        [ConsoleCommand("rsf.lootprobe")]
        void Probe(ConsoleSystem.Arg arg) { probe = arg.GetString(0) == "on"; arg.ReplyWith(seen); seen = ""; }

        object OnContainerDropItems(ItemContainer container)
        {
            if (!probe) return null;
            seen += "drop " + container.itemList.Count + " " + (container.entityOwner is LootContainer) + ";";
            ItemManager.CreateByName("scrap", 5).MoveToContainer(container);
            return true;
        }

        // ItemRetriever / CustomVendingSetup: extra items in the main container's snapshot.
        object OnInventoryNetworkUpdate(PlayerInventory inv, ItemContainer container, ProtoBuf.UpdateItemContainer update,
            PlayerInventory.Type type, PlayerInventory.NetworkInventoryMode mode)
        {
            if (!probe) return null;
            seen += "net " + type + " " + mode + " " + (container == inv.containerMain) + ";";
            if (mode == PlayerInventory.NetworkInventoryMode.EveryoneButLocal) return true;
            update.container[0].contents.Add(new ProtoBuf.Item { itemid = -151838493, amount = 9, slot = 23 });
            return null;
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
    assert_eq!(run(h, "rsf.lootadded").as_deref(), Some("2"), "the plugin's own inserts fire OnItemAddedToContainer");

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
    vanilla_tree(h);
    drop_and_net(h);
}

/// OnContainerDropItems' `true` keeps the dying barrel's items for DoServerDestroy, the plugin's
/// scrap with them; OnInventoryNetworkUpdate's added item is in the bytes sent, and its non-null
/// return (EveryoneButLocal) sends nothing.
fn drop_and_net(h: &mut Harness) {
    use rsf_proto::Message;
    use rsf_proto::generated::protobuf::{ItemContainer as ProtoContainer, UpdateItemContainer};
    assert_eq!(run(h, "rsf.lootprobe on").as_deref(), Some(""));
    let id = super::barrel(h, 62.0);
    let e = entity(h, id).unwrap();
    let w = h.sim.world_mut();
    let wood = crate::entity::inventory::create_item(w, "wood").unwrap();
    let c = &mut w.get_mut::<LootInventory>(e).unwrap().0;
    c.items.clear();
    assert!(c.insert(wood).is_ok());
    crate::loot::on_died(w, e, None);
    assert_eq!(contents(h, id).0.iter().map(|i| i.0).collect::<Vec<_>>(), [WOOD, SCRAP], "skipped: the items stay, edited");

    let p = super::super::damage_fixture::player(h, 1);
    let update = UpdateItemContainer { r#type: 0, container: vec![ProtoContainer { slots: 24, ..Default::default() }] };
    let mut bytes = update.to_bytes().unwrap();
    let w = h.sim.world_mut();
    assert!(!crate::plugins::player_hooks::inventory_network_update(w, p, 0, 0, &mut bytes), "null: sent");
    let sent = UpdateItemContainer::decode(&bytes, rsf_proto::Limits::NONE).unwrap();
    let items: Vec<_> = sent.container[0].contents.iter().map(|i| (i.itemid, i.amount, i.slot)).collect();
    assert_eq!(items, [(WOOD, 9, 23)], "the plugin's item goes out");
    let before = update.to_bytes().unwrap();
    let mut others = before.clone();
    assert!(crate::plugins::player_hooks::inventory_network_update(w, p, 2, 2, &mut others), "non-null: not sent");
    assert_eq!(others, before, "a skipped send's bytes are untouched");
    let seen = run(h, "rsf.lootprobe off").unwrap_or_default();
    assert_eq!(seen, "drop 1 True;net Main LocalPlayer True;net Wear EveryoneButLocal False;");
}

/// `LootSpawn.SpawnIntoContainer` (vanilla on the stand-in) in OnLootSpawn: its items are the server's.
fn vanilla_tree(h: &mut Harness) {
    let cmd = "rsf.lootvanilla assets/bundled/prefabs/radtown/loot_barrel_1.prefab";
    assert_eq!(run(h, cmd).as_deref(), Some("ok"));
    // The fixture defines a few items: the real ones for this check.
    use crate::truth::ItemDefinitions;
    let real = crate::truth::load(&super::repo().join("out/truth/26139947")).unwrap().items;
    let fixture = std::mem::replace(&mut *h.sim.world_mut().resource_mut::<ItemDefinitions>(), real);
    let mut kept = 0;
    for n in 0..4 {
        let id = super::barrel(h, 54.0 + 2.0 * n as f32);
        let spawned = run(h, "rsf.lootspawned").unwrap_or_default();
        assert!(!spawned.is_empty(), "loot_barrel_1's tree spawned nothing");
        let want: Vec<(i32, i32)> = spawned
            .split(',')
            .map(|s| s.split_once(':').map(|(i, a)| (i.parse().unwrap(), a.parse().unwrap())).unwrap())
            .collect();
        let got: Vec<(i32, i32)> = contents(h, id).0.iter().map(|&(i, a, _)| (i, a)).collect();
        assert_eq!(got, want, "the server's container holds the tree's items ({spawned})");
        kept += got.len();
    }
    assert!(kept > 0);
    *h.sim.world_mut().resource_mut::<ItemDefinitions>() = fixture;
    assert_eq!(run(h, "rsf.lootvanilla off").as_deref(), Some("ok"));
}
