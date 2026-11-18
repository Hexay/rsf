using Rsf.Standin;

namespace RsfHost;

/// Storage entities' containers (StorageContainer / ContainerIOEntity `inventory`, Standin/Impl/Containers.cs;
/// DroppedItemContainer's field at each proxy refresh): the server's LootInventory, read once per managed call
/// that touches one, and after the call a changed container goes back whole (Host.SetContainer;
/// crates/rsf-server plugins/writes.rs `apply_set`).
static unsafe class ContainerSync
{
    sealed class State
    {
        public int Epoch = -1;
        public ulong NetId;
        public int Capacity;
        public ItemInfo[] Items = [];
    }

    static readonly Dictionary<BaseEntity, State> states = new(ReferenceEqualityComparer.Instance);

    static ItemContainer? Get(BaseEntity e) => e switch
    {
        StorageContainer s => s._inventory,
        ContainerIOEntity io => io._inventory,
        DroppedItemContainer d => d.inventory,
        _ => null,
    };

    static void Set(BaseEntity e, ItemContainer c)
    {
        switch (e)
        {
            case StorageContainer s: s._inventory = c; break;
            case ContainerIOEntity io: io._inventory = c; break;
            case DroppedItemContainer d: d.inventory = c; break;
        }
    }

    public static void Sync(BaseEntity sc)
    {
        if (sc.net == null || !sc.isSpawned || sc.rsfDestroyed) return;
        if (sc is not (StorageContainer or ContainerIOEntity or DroppedItemContainer)) return;
        if (!states.TryGetValue(sc, out var s)) states[sc] = s = new State();
        if (s.Epoch == NetGroups.Epoch) return;
        s.Epoch = NetGroups.Epoch;
        s.NetId = sc.net.ID.Value;
        if (Host.Container(s.NetId, out var capacity) is not { } items) return;
        (s.Capacity, s.Items) = (capacity, items);
        // Kept when unchanged, so a plugin's Item references stay the container's.
        if (Get(sc) is { } c && c.capacity == capacity && Current(c).SequenceEqual(items)) return;
        Rebuild(sc, capacity, items);
    }

    /// Containers whose items or capacity a plugin changed go to the server.
    public static void Flush()
    {
        foreach (var (sc, s) in states.ToList())
        {
            if (sc.rsfDestroyed) { states.Remove(sc); continue; }
            Flush(sc, s);
        }
    }

    static void Flush(BaseEntity sc, State s)
    {
        if (s.Epoch < 0 || Get(sc) is not { } c) return;
        var now = Current(c);
        if (c.capacity == s.Capacity && now.SequenceEqual(s.Items)) return;
        (s.Capacity, s.Items) = (c.capacity, now);
        Host.SetContainer(s.NetId, c.capacity, now);
    }

    /// Around a server call that fills `sc` (LootContainer.SpawnLoot/PopulateLoot): its edits go first, and
    /// its next use reads the server's result.
    public static void BeforeServerFill(StorageContainer sc)
    {
        if (states.TryGetValue(sc, out var s)) Flush(sc, s);
    }

    public static void AfterServerFill(StorageContainer sc)
    {
        if (states.TryGetValue(sc, out var s)) s.Epoch = -1;
    }

    /// The live items: `Item.Remove` leaves a removed one in `itemList` (position -1) until DoRemoves.
    static ItemInfo[] Current(ItemContainer c) =>
        (c.itemList ?? []).Where(i => i.parent == c && i.position >= 0 && i.amount > 0 && i.removeTime <= 0 && i.info != null)
            .Select(i => new ItemInfo
            {
                Uid = i.uid.Value, Skin = i.skin, ItemId = i.info.itemid, Amount = i.amount, Slot = i.position,
                Condition = i.hasCondition ? i._condition : 0, MaxCondition = i.hasCondition ? i._maxCondition : 0,
                Held = i.heldEntity.uid.Value,
                BlueprintTarget = i.instanceData?.blueprintTarget ?? 0, DataInt = i.instanceData?.dataInt ?? 0,
            }).ToArray();

    static void Rebuild(BaseEntity sc, int capacity, ItemInfo[] items)
    {
        if (Get(sc) is not { } c)
            Set(sc, c = new ItemContainer { entityOwner = sc, isServer = true, allowedContents = ItemContainer.ContentsType.Generic });
        c.capacity = capacity;
        (c.itemList ??= new List<Item>()).Clear();
        foreach (var i in items)
            if (Make(i, c) is { } item) c.itemList.Add(item);
    }

    /// The server's item as a stand-in Item in `c` (no ItemMod callbacks run).
    public static Item? Make(in ItemInfo i, ItemContainer c)
    {
        var item = ItemManager.CreateByItemID(i.ItemId, i.Amount, i.Skin);
        if (item == null) return null;
        item.uid = new ItemId(i.Uid);
        item.position = i.Slot;
        item.parent = c;
        item.heldEntity.uid = new NetworkableId(i.Held);
        if (i.MaxCondition > 0) (item._condition, item._maxCondition) = (i.Condition, i.MaxCondition);
        if (i.BlueprintTarget != 0 || i.DataInt != 0)
        {
            item.blueprintTarget = i.BlueprintTarget;
            item.instanceData!.dataInt = i.DataInt;
        }
        return item;
    }
}

public static unsafe partial class Host
{
    /// A storage entity's items and capacity; null without a container.
    public static ItemInfo[]? Container(ulong netId, out int capacity)
    {
        capacity = -1;
        if (Api.Container == null) return null;
        var buf = new ItemInfo[32];
        while (true)
        {
            int cap;
            nuint n;
            fixed (ItemInfo* p = buf) n = Api.Container(netId, &cap, p, (nuint)buf.Length);
            capacity = cap;
            if (cap < 0) return null;
            if ((int)n <= buf.Length) return buf[..(int)n];
            buf = new ItemInfo[(int)n];
        }
    }

    public static void SetContainer(ulong netId, int capacity, ItemInfo[] items)
    {
        if (Api.SetContainer == null) return;
        fixed (ItemInfo* p = items) Api.SetContainer(netId, capacity, p, (nuint)items.Length);
    }
}
