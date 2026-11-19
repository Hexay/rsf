/// Oxide's hook calls inside vanilla methods (Rust.opj), for the stand-in methods plugins call
/// themselves: the patched vanilla fires them there too.
public partial class Item
{
    /// Item.MaxStackable + Rust.opj's OnMaxStackable at its end (an `int` replaces the result).
    public int MaxStackable()
    {
        int num = info.stackable;
        if (parent != null && parent.maxStackSize > 0)
        {
            num = !parent.allowItemsToIncreaseToMaxStackSize ? UnityEngine.Mathf.Min(parent.maxStackSize, num) : UnityEngine.Mathf.Max(parent.maxStackSize, num);
        }
        return Oxide.Core.Interface.CallHook("OnMaxStackable", this) is int max ? max : num;
    }
}

/// ItemContainer.Insert / Remove + Rust.opj's OnItemAddedToContainer / OnItemRemovedFromContainer
/// before their `return true` (a plugin's own fills and clears; the server's moves fire theirs).
public partial class ItemContainer
{
    public bool Insert(global::Item item, global::BasePlayer sourcePlayer = default)
    {
        if (itemList.Contains(item) || IsFull()) return false;
        itemList.Add(item);
        item.parent = this;
        if (!FindPosition(item)) return false;
        MarkDirty();
        onItemAddedRemoved?.Invoke(item, true, sourcePlayer);
        if (item.HasOnCycle)
        {
            itemsWithOnCycle ??= Facepunch.Pool.Get<ListHashSet<Item>>();
            itemsWithOnCycle.Add(item);
        }
        parent?.parent?.onItemContentsChanged?.Invoke(item, true, sourcePlayer);
        Oxide.Core.Interface.CallHook("OnItemAddedToContainer", this, item);
        return true;
    }

    public bool Remove(global::Item item, global::BasePlayer sourcePlayer = default)
    {
        if (!itemList.Contains(item)) return false;
        onPreItemRemove?.Invoke(item, sourcePlayer);
        itemList.Remove(item);
        item.parent = null;
        onItemParentChanged?.Invoke(parent, item);
        onItemAddedRemoved?.Invoke(item, false, sourcePlayer);
        if (item.HasOnCycle)
        {
            itemsWithOnCycle.Remove(item);
            if (itemsWithOnCycle.IsEmpty()) Facepunch.Pool.FreeUnmanaged(ref itemsWithOnCycle);
        }
        parent?.parent?.onItemContentsChanged?.Invoke(item, false, sourcePlayer);
        MarkDirty();
        Oxide.Core.Interface.CallHook("OnItemRemovedFromContainer", this, item);
        return true;
    }
}
