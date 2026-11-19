using Oxide.Core;

namespace RsfHost;

/// Player action hooks (crates/rsf-server/src/plugins/player_hooks.rs says which slot holds what).
static unsafe class PlayerHooks
{
    public static readonly HashSet<string> Names =
    [
        "OnPlayerLootEnd", "OnPlayerInput", "OnPlayerVoice", "CanUseLockedEntity", "OnItemAction", "OnLootSpawn",
        "OnItemCraft", "OnItemCraftFinished", "CanCraft", "OnItemDeployed", "OnGrowableGather", "OnPlayerRespawn",
        "OnItemCraftCancelled", "OnPlayerTick", "OnInventoryNetworkUpdate", "OnPlayerColliderEnable",
    ];

    /// (inventory, container, updateItemContainer, type, mode): I0 = type, I1 = mode. A plugin's edit of the proto
    /// goes back in Bytes (room: Value2 bytes); an unchanged one stays the server's bytes.
    static object? InventoryUpdate(BasePlayer? player, HookAbi* a)
    {
        var inv = player?.inventory;
        if (inv == null) return null;
        var update = ProtoBuf.UpdateItemContainer.Deserialize(new ReadOnlySpan<byte>(a->Bytes, (int)a->BytesLen).ToArray());
        var before = update.ToProtoBytes();
        var container = a->I0 switch { 0 => inv.containerMain, 1 => inv.containerBelt, 2 => inv.containerWear, _ => null };
        var r = Interface.CallHook("OnInventoryNetworkUpdate", inv, container, update, (PlayerInventory.Type)a->I0, (PlayerInventory.NetworkInventoryMode)a->I1);
        var after = update.ToProtoBytes();
        if (r == null && !after.AsSpan().SequenceEqual(before) && after.Length <= (int)a->Value2)
        {
            after.CopyTo(new Span<byte>(a->Bytes, after.Length));
            a->BytesLen = (nuint)after.Length;
        }
        return r;
    }

    public static object? Call(string hook, BaseNetworkable? target, BaseEntity? by, HookAbi* a)
    {
        var player = target as BasePlayer;
        switch (hook)
        {
            case "OnPlayerLootEnd":
                return player?.inventory?.loot is { } loot ? Interface.CallHook(hook, loot) : null;
            case "OnPlayerInput":
                if (player == null) return null;
                var input = player.serverInput ??= new InputState();
                (input.current ??= new InputMessage()).buttons = a->I0;
                (input.previous ??= new InputMessage()).buttons = a->I1;
                input.current.aimAngles = new UnityEngine.Vector3(a->Px, a->Py, a->Pz);
                return Interface.CallHook(hook, player, input);
            case "OnPlayerTick":
                return Interface.CallHook(hook, player, PlayerTick.Deserialize(new ReadOnlySpan<byte>(a->Bytes, (int)a->BytesLen).ToArray()), a->Flag != 0);
            case "OnInventoryNetworkUpdate":
                return InventoryUpdate(player, a);
            case "OnPlayerVoice":
                var data = new ReadOnlySpan<byte>(a->Bytes, (int)a->BytesLen).ToArray();
                return Interface.CallHook(hook, player, data);
            // (player, lock): the server passes the player as `other`.
            case "CanUseLockedEntity":
                return Interface.CallHook(hook, by, target);
            case "OnPlayerColliderEnable":
                return player == null ? null : Interface.CallHook(hook, player, player.playerCollider);
            case "OnItemAction":
                return OwnItem(player, a->Value) is { } item ? Interface.CallHook(hook, item, a->Text.ToString(), player) : null;
            // Flag 1: LootFill.DelayFill, the entity's LootFill component.
            case "OnLootSpawn":
                if (a->Flag != 1) return Interface.CallHook(hook, target);
                if (target is not BaseEntity filled) return null;
                var fill = filled.gameObject.GetComponent<LootFill>() ?? filled.gameObject.AddComponent<LootFill>();
                fill.StorageContainer = by as StorageContainer;
                return Interface.CallHook(hook, fill);
            // (deployer, entity deployed onto, deployed entity).
            case "OnItemDeployed":
                return Interface.CallHook(hook, target, by, a->Third == null ? null : Entities.Of(*a->Third));
            // (growable, player, eat).
            case "OnGrowableGather":
                return Interface.CallHook(hook, target, by, a->I0 != 0);
            // SleepingBag.SpawnPlayer: (player, bag), a returned bag's net id goes back in Value.
            // BasePlayer.Respawn: a returned SpawnPoint goes back in position and I0 (yaw's float bits).
            case "OnPlayerRespawn" when by is SleepingBag bag:
                if (Interface.CallHook(hook, player, bag) is not SleepingBag other) return null;
                a->Value = other.net?.ID.Value ?? 0;
                return other;
            case "OnPlayerRespawn":
                var at = new BasePlayer.SpawnPoint
                {
                    pos = new UnityEngine.Vector3(a->Px, a->Py, a->Pz),
                    rot = UnityEngine.Quaternion.Euler(0, BitConverter.Int32BitsToSingle(a->I0), 0),
                };
                if (Interface.CallHook(hook, player, at) is not BasePlayer.SpawnPoint sp) return null;
                (a->Px, a->Py, a->Pz, a->I0) = (sp.pos.x, sp.pos.y, sp.pos.z, BitConverter.SingleToInt32Bits(sp.rot.eulerAngles.y));
                return sp;
            // Flag 2: PlayerBlueprints.CanCraft (blueprints, item definition, skin); else ItemCrafter.CanCraft.
            case "CanCraft" when a->Flag == 2:
                return ItemManager.FindItemDefinition(a->I0) is { } def ? Interface.CallHook(hook, Blueprints(player), def, a->I1) : null;
            case "CanCraft":
                return Blueprint(a->I0) is { } bp ? Interface.CallHook(hook, Crafter(player), bp, a->I1, a->Flag != 0) : null;
            case "OnItemCraft":
                return Task(player, a) is { } task ? Interface.CallHook(hook, task, player, null) : null;
            case "OnItemCraftCancelled":
                return Task(player, a) is { } cancelled ? Interface.CallHook(hook, cancelled, Crafter(player)) : null;
            case "OnItemCraftFinished":
                if (Task(player, a) is not { } done || a->Item == null) return null;
                var made = ItemManager.CreateByItemID(a->Item->ItemId, a->Item->Amount, a->Item->Skin);
                if (made == null) return null;
                made.uid = new ItemId(a->Value);
                return Interface.CallHook(hook, done, made, Crafter(player));
        }
        return null;
    }

    internal static Item? OwnItem(BasePlayer? p, ulong uid)
    {
        var inv = p?.inventory;
        return new[] { inv?.containerMain, inv?.containerBelt, inv?.containerWear }
            .SelectMany(c => c?.itemList ?? new List<Item>()).FirstOrDefault(i => i.uid.Value == uid);
    }

    static ItemBlueprint? Blueprint(int itemId) =>
        ItemManager.bpList?.FirstOrDefault(b => b.targetItem != null && b.targetItem.itemid == itemId);

    static ItemCrafter? Crafter(BasePlayer? p)
    {
        if (p?.inventory is not { } inv) return null;
        if (inv.crafting == null) inv.crafting = inv.gameObject.AddComponent<ItemCrafter>();
        inv.crafting.owner = p;
        return inv.crafting;
    }

    static PlayerBlueprints? Blueprints(BasePlayer? p)
    {
        if (p == null) return null;
        if (p.blueprints == null) p.blueprints = p.gameObject.AddComponent<PlayerBlueprints>();
        return p.blueprints;
    }

    /// An `ItemCraftTask` of the server's task: I0 = blueprint item id, I1 = task uid, I2 = amount; Value2 = skin.
    static ItemCraftTask? Task(BasePlayer? p, HookAbi* a)
    {
        if (p == null || Blueprint(a->I0) is not { } bp) return null;
        return new ItemCraftTask { blueprint = bp, taskUID = a->I1, amount = a->I2, skinID = (int)a->Value2, takenItems = new List<Item>() };
    }
}
