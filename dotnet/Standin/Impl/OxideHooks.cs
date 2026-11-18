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
