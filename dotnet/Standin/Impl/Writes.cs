using System;
using Rsf.Standin;
using UnityEngine;

namespace Rsf.Standin
{
    public static partial class RsfWorld
    {
        /// (user id, item id, amount, skin, GiveItemReason): set by RsfHost, applied by the server after the call.
        public static Action<ulong, int, int, ulong, int> Give = (_, _, _, _, _) => { };
    }
}

// Proxy writes (position, flags, health) reach the server through RsfHost/WriteBack.cs's diff; these members
// only make the proxy hold what vanilla's would.
public partial class BasePlayer
{
    public void Teleport(Vector3 position) => transform.position = position;
    public void MovePosition(Vector3 newPos, bool forceUpdateTriggers = true) => transform.position = newPos;

    public override void GiveItem(Item item, GiveItemReason reason = GiveItemReason.Generic, GiveItemOptions options = GiveItemOptions.None)
    {
        if (item?.info == null) return;
        RsfWorld.Give(userID, item.info.itemid, item.amount, item.skin, (int)reason);
    }
}

public partial class PlayerInventory
{
    public bool GiveItem(Item item, ItemContainer container = null, GiveItemOptions options = GiveItemOptions.None) =>
        GiveItem(item, ItemMoveModifier.None, container, options);

    public bool GiveItem(Item item, ItemMoveModifier modifiers, ItemContainer container = null, GiveItemOptions options = GiveItemOptions.None)
    {
        if (item?.info == null || gameObject.GetComponent<BasePlayer>() is not { } p) return false;
        RsfWorld.Give(p.userID, item.info.itemid, item.amount, item.skin, 0);
        return true;
    }
}

public partial class Item
{
    static ulong rsfUids;

    // Vanilla takes the uid from Net.sv and runs the mods' OnItemCreated; a plugin's item only lives in the host.
    public void Initialize(ItemDefinition template)
    {
        uid = new ItemId(++rsfUids);
        // The fields, not the setters: those run OnChanged (ItemMods, the parent container).
        if (info?.condition != null) _condition = _maxCondition = info.condition.max;
    }
}

public partial class BaseCombatEntity
{
    // Vanilla clamps to MaxHealth() too; the server's setter does (combat::state::set_any_health).
    public float health { get => _health; set => _health = Math.Max(0f, value); }
    public void SetHealth(float hp) => health = hp;
}
