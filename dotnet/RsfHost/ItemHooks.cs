using Oxide.Core;

namespace RsfHost;

/// Item hooks (crates/rsf-server/src/plugins/item_hooks.rs, action_hooks.rs fuel_consume): Value =
/// item uid, Value2 = container uid, I0 = which container (player main/belt/wear, -1 = storage).
static unsafe class ItemHooks
{
    public static readonly HashSet<string> Names =
        ["OnItemUse", "OnItemAddedToContainer", "OnItemRemovedFromContainer", "OnFuelConsume", "OnPlayerViolation"];

    public static object? Call(string hook, BaseNetworkable? target, HookAbi* a)
    {
        switch (hook)
        {
            // (player, type, amount, gameObject): no GameObject is passed.
            case "OnPlayerViolation":
                return Interface.CallHook(hook, target, (AntiHackType)a->I0, a->Px, null);
            // The returned int (if any) goes back in I0, I1 = 1.
            case "OnItemUse":
                var uid = a->Value;
                var used = Enumerable.Range(0, 3).Select(i => Find(Container(target, i), uid)).FirstOrDefault(i => i != null) ?? Built(a, null);
                if (used == null) return null;
                var r = Interface.CallHook(hook, used, a->I0);
                if (r is int n) (a->I0, a->I1) = (n, 1);
                return r;
            case "OnItemAddedToContainer" or "OnItemRemovedFromContainer":
                var c = Container(target, a->I0);
                var item = (hook == "OnItemAddedToContainer" ? Find(c, a->Value) : null) ?? Built(a, null);
                return c == null || item == null ? null : Interface.CallHook(hook, c, item, null);
            case "OnFuelConsume":
                var oven = target as BaseOven;
                var fuel = Find(oven?.inventory, a->Value) ?? Built(a, oven?.inventory);
                if (oven == null || fuel == null) return null;
                return Interface.CallHook(hook, oven, fuel, fuel.info.GetComponent<ItemModBurnable>());
        }
        return null;
    }

    /// A player's container `which` (main, belt, wear), or a storage entity's inventory.
    static ItemContainer? Container(BaseNetworkable? owner, int which) => owner switch
    {
        BasePlayer { inventory: { } inv } => which switch { 0 => inv.containerMain, 1 => inv.containerBelt, 2 => inv.containerWear, _ => null },
        StorageContainer sc => sc.inventory,
        _ => null,
    };

    static Item? Find(ItemContainer? c, ulong uid) => c?.itemList.FirstOrDefault(i => i.uid.Value == uid);

    /// The server's item as an `Item` with its uid (not in a container unless `parent`).
    static Item? Built(HookAbi* a, ItemContainer? parent)
    {
        if (a->Item == null) return null;
        // A used-up item is removed at amount 0, which Create refuses.
        var item = ItemManager.CreateByItemID(a->Item->ItemId, Math.Max(1, a->Item->Amount), a->Item->Skin);
        if (item == null) return null;
        item.amount = a->Item->Amount;
        item.uid = new ItemId(a->Value);
        item.parent = parent;
        return item;
    }
}
