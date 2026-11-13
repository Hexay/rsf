using Rsf.Standin;

namespace RsfHost;

/// Storage entities' containers (`StorageContainer.inventory`, Standin/Impl/Containers.cs): read from the server
/// once per managed call that touches one, and after the call a changed container goes back whole
/// (Host.SetContainer; crates/rsf-server plugins/writes.rs `apply_set`).
static unsafe class ContainerSync
{
    sealed class State
    {
        public int Epoch = -1;
        public ulong NetId;
        public int Capacity;
        public ItemInfo[] Items = [];
    }

    static readonly Dictionary<StorageContainer, State> states = new(ReferenceEqualityComparer.Instance);

    public static void Sync(StorageContainer sc)
    {
        if (sc.net == null || !sc.isSpawned || sc.rsfDestroyed) return;
        if (!states.TryGetValue(sc, out var s)) states[sc] = s = new State();
        if (s.Epoch == NetGroups.Epoch) return;
        s.Epoch = NetGroups.Epoch;
        s.NetId = sc.net.ID.Value;
        if (Host.Container(s.NetId, out var capacity) is not { } items) return;
        (s.Capacity, s.Items) = (capacity, items);
        // Kept when unchanged, so a plugin's Item references stay the container's.
        if (sc._inventory is { } c && c.capacity == capacity && Current(c).SequenceEqual(items)) return;
        Rebuild(sc, capacity, items);
    }

    /// Containers whose items or capacity a plugin changed go to the server.
    public static void Flush()
    {
        foreach (var (sc, s) in states.ToList())
        {
            if (sc.rsfDestroyed) { states.Remove(sc); continue; }
            if (s.Epoch < 0 || sc._inventory is not { } c) continue;
            var now = Current(c);
            if (c.capacity == s.Capacity && now.SequenceEqual(s.Items)) continue;
            (s.Capacity, s.Items) = (c.capacity, now);
            Host.SetContainer(s.NetId, c.capacity, now);
        }
    }

    /// The live items: `Item.Remove` leaves a removed one in `itemList` (position -1) until DoRemoves.
    static ItemInfo[] Current(ItemContainer c) =>
        (c.itemList ?? []).Where(i => i.parent == c && i.position >= 0 && i.amount > 0 && i.removeTime <= 0 && i.info != null)
            .Select(i => new ItemInfo
            {
                Uid = i.uid.Value, Skin = i.skin, ItemId = i.info.itemid, Amount = i.amount, Slot = i.position,
                Condition = i.hasCondition ? i._condition : 0, MaxCondition = i.hasCondition ? i._maxCondition : 0,
                Held = i.heldEntity.uid.Value,
            }).ToArray();

    static void Rebuild(StorageContainer sc, int capacity, ItemInfo[] items)
    {
        var c = sc._inventory ??= new ItemContainer { entityOwner = sc, isServer = true, allowedContents = ItemContainer.ContentsType.Generic };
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
