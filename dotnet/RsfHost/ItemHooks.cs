using Oxide.Core;

namespace RsfHost;

/// Item hooks (crates/rsf-server/src/plugins/item_hooks.rs, action_hooks.rs fuel_consume): Value =
/// item uid, Value2 = container uid, I0 = which container (player main/belt/wear, -1 = storage).
static unsafe class ItemHooks
{
    public static readonly HashSet<string> Names =
        ["OnItemUse", "CanAcceptItem", "OnItemAddedToContainer", "OnItemRemovedFromContainer", "OnFuelConsume", "OnPlayerViolation",
         "CanWearItem", "CanEquipItem", "OnLoseCondition", "CanStackItem", "OnFindBurnable", "OnItemSplit", "OnMaxStackable", "OnContainerDropItems"];

    public static object? Call(string hook, BaseNetworkable? target, BaseEntity? by, HookAbi* a)
    {
        switch (hook)
        {
            // (container, item, targetPos, player): I1 = targetPos; a CanAcceptResult goes back in I0, I2 = 1.
            case "CanAcceptItem":
                var into = Container(target, a->I0);
                var moving = Find(into, a->Value)
                    ?? Enumerable.Range(0, 3).Select(i => Find(Container(by, i), a->Value)).FirstOrDefault(i => i != null)
                    ?? Built(a, null);
                if (into == null || moving == null) return null;
                var accept = Interface.CallHook(hook, into, moving, a->I1, by as BasePlayer);
                if (accept is ItemContainer.CanAcceptResult res) (a->I0, a->I2) = ((int)res, 1);
                return accept;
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
            // (inventory, item, targetSlot, player): I1 = targetSlot.
            case "CanWearItem" or "CanEquipItem":
                var worn = Owned(target, a->Value) ?? Built(a, null);
                var wearer = target as BasePlayer;
                return worn == null || wearer == null ? null : Interface.CallHook(hook, wearer.inventory, worn, a->I1, wearer);
            // (item, ref amount): Px = amount, written back. Oxide's IOnLoseCondition applies the rest itself; the server does here.
            case "OnLoseCondition":
                var lost = Owned(target, a->Value) ?? Built(a, null);
                if (lost == null) return null;
                object?[] args = [lost, a->Px];
                var lr = Interface.CallHook(hook, args);
                if (args[1] is float f) a->Px = f;
                return lr;
            // (item, targetItem): Value/Value2 = their uids, Items = both (a loose one is built).
            case "CanStackItem":
                if (a->ItemsLen < 2) return null;
                var stack = Owned(target, a->Value) ?? Loose(a->Items[0], a->Value);
                var onto = Owned(target, a->Value2) ?? Loose(a->Items[1], a->Value2);
                return stack == null || onto == null ? null : Interface.CallHook(hook, stack, onto);
            case "OnItemAddedToContainer" or "OnItemRemovedFromContainer":
                var c = Container(target, a->I0);
                var item = (hook == "OnItemAddedToContainer" ? Find(c, a->Value) : null) ?? Built(a, null);
                return c == null || item == null ? null : Interface.CallHook(hook, c, item, null);
            case "OnFuelConsume":
                var oven = target as BaseOven;
                var fuel = Find(oven?.inventory, a->Value) ?? Built(a, oven?.inventory);
                if (oven == null || fuel == null) return null;
                return Interface.CallHook(hook, oven, fuel, fuel.info.GetComponent<ItemModBurnable>());
            // (item, split_Amount): I0 = the amount, Items = [source, out]. Only an Item answers: Items = [the
            // source after, it], I1 = 1; I2 = 1 with its condition and max in Px, Py.
            case "OnItemSplit":
                if (a->ItemsLen < 2) return null;
                var src = Owned(target, a->Value) ?? Loose(a->Items[0], a->Value);
                if (src == null) return null;
                if (Interface.CallHook(hook, src, a->I0) is not Item part) return null;
                a->Items[0].Amount = src.amount;
                a->Items[1] = new HookItem { ItemId = part.info.itemid, Amount = part.amount, Skin = part.skin };
                a->I1 = 1;
                if (part.hasCondition) (a->Px, a->Py, a->I2) = (part._condition, part._maxCondition, 1);
                return part;
            // (item): Value2 = its container's uid (0: none), I1 = the computed max. An int answers: I0, I2 = 1.
            case "OnMaxStackable":
                var stacked = Owned(target, a->Value) ?? Built(a, null);
                if (stacked == null) return null;
                if (Interface.CallHook(hook, stacked) is not int max) return null;
                (a->I0, a->I2) = (max, 1);
                return max;
            // (container): the storage entity's inventory, every item still in it.
            case "OnContainerDropItems":
                var dropping = Container(target, -1);
                return dropping == null ? null : Interface.CallHook(hook, dropping);
            // ExitWhenValidType: only an Item answers; its uid goes back.
            case "OnFindBurnable":
                if (Interface.CallHook(hook, target as BaseOven) is not Item burn) return null;
                a->Value = burn.uid.Value;
                return burn;
        }
        return null;
    }

    /// A player's container `which` (main, belt, wear), or a storage entity's inventory.
    static ItemContainer? Container(BaseNetworkable? owner, int which) => owner switch
    {
        BasePlayer { inventory: { } inv } => which switch { 0 => inv.containerMain, 1 => inv.containerBelt, 2 => inv.containerWear, _ => null },
        StorageContainer sc => sc.inventory,
        ContainerIOEntity io => io.inventory,
        DroppedItemContainer d => d.inventory,
        LootableCorpse { containers: { } cs } => which >= 0 && which < cs.Length ? cs[which] : null,
        _ => null,
    };

    static Item? Find(ItemContainer? c, ulong uid) => c?.itemList.FirstOrDefault(i => i.uid.Value == uid);

    /// Item `uid` in any of `owner`'s containers.
    static Item? Owned(BaseNetworkable? owner, ulong uid) =>
        Enumerable.Range(0, 3).Select(i => Find(Container(owner, i), uid)).FirstOrDefault(i => i != null);

    /// The server's item `h` as an `Item` with uid `uid`, in no container.
    static Item? Loose(HookItem h, ulong uid)
    {
        // A used-up item is removed at amount 0, which Create refuses.
        var item = ItemManager.CreateByItemID(h.ItemId, Math.Max(1, h.Amount), h.Skin);
        if (item == null) return null;
        item.amount = h.Amount;
        item.uid = new ItemId(uid);
        return item;
    }

    /// The server's item as an `Item` with its uid (not in a container unless `parent`).
    static Item? Built(HookAbi* a, ItemContainer? parent)
    {
        if (a->Item == null) return null;
        var item = Loose(*a->Item, a->Value);
        if (item != null) item.parent = parent;
        return item;
    }
}
