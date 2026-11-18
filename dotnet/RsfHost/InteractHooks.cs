using Oxide.Core;

namespace RsfHost;

/// Hooks of crates/rsf-server/src/plugins/interact_hooks.rs, event_hooks.rs, server_hooks.rs, guard_hooks.rs and
/// OnMeleeThrown (they say which slot holds what); the rest pass (target, by).
static unsafe class InteractHooks
{
    public static readonly HashSet<string> Names =
    [
        "OnDoorClosed", "CanUpdateSign", "OnSignUpdated", "CanAdministerVending", "OnRotateVendingMachine", "OnVendingShopOpened",
        "OnBuyVendingItem", "CanHideStash", "OnSpinWheel", "OnVehiclePush", "CanAssignBed", "CanChangeCode", "OnPlayerRevive",
        "OnPlayerRecovered", "OnHealingItemUse", "OnItemResearch", "CanChangeGrade", "CanAffordUpgrade", "CanDropActiveItem",
        "OnPlayerDropActiveItem", "OnCargoPlaneSignaled", "OnSupplyDropDropped", "OnAirdrop", "OnCargoShipEgress",
        "CanHelicopterTarget", "CanHelicopterStrafeTarget", "CanBradleyApcTarget", "CanBeTargeted", "CanUseVending",
        "OnServerMessage", "OnClientCommand", "OnCargoShipHarborApproach", "OnCargoShipHarborArrived", "OnCargoShipHarborLeave",
        "OnMeleeThrown", "CanCombineDroppedItem", "OnFireBallSpread", "OnFlameThrowerBurn",
        "OnLootNetworkUpdate", "OnHelicopterTarget", "OnVendingTransaction", "CanResearchItem", "CanPurchaseItem",
        "OnExcavatorSuppliesRequest", "OnExcavatorSuppliesRequested",
        "OnExplosiveDud", "OnMlrsFire", "OnMlrsFired", "OnTerrainInitialized", "OnTrapTrigger", "OnWeaponReload",
        "OnTurretStartup", "OnTurretShutdown", "CanLock", "CanUnlock", "OnCodeChanged", "OnDoorKnocked",
        "OnStashHidden", "OnButtonPress", "OnMixingTableToggle", "OnHotAirBalloonToggle", "OnCrateHackEnd",
        "OnMlrsFiringEnded", "CanRenameBed", "OnVendingShopRename", "OnToggleVendingBroadcast",
        "CanHelicopterStrafe", "CanHelicopterUseNapalm", "OnPlayerSleepEnd", "OnPlayerKicked", "OnRconCommand",
        "CanMannequinSwap", "CanMannequinChangePose", "OnMagazineReload", "OnSprayCreate", "OnBookmarkControlStarted",
        "OnBookmarkControl", "OnBookmarkControlEnd", "OnBookmarkControlEnded", "OnCounterTargetChange", "OnCounterModeToggle",
        "CanDeployItem", "OnEntityMarkHostile", "OnCrateDropped",
        "OnEntityDistanceCheck", "OnEntityVisibilityCheck", "OnEntityFromOwnerCheck",
        "OnEngineStart", "OnEngineStarted", "OnEngineStartFinished", "OnEngineStop", "OnEngineStopped",
    ];

    static float Bits(int i) => BitConverter.Int32BitsToSingle(i);

    /// The server's item `h` under its uid.
    static Item? ItemOf(HookItem h, ulong uid)
    {
        var item = ItemManager.CreateByItemID(h.ItemId, Math.Max(1, h.Amount), h.Skin);
        if (item == null) return null;
        item.uid = new ItemId(uid);
        item.amount = h.Amount;
        return item;
    }

    /// IOnRconMessage(address, the command's JSON): Oxide raises OnRconMessage and OnRconCommand.
    static object? RconMessage(string text)
    {
        var t = text.Split('\n', 2);
        return t.Length == 2 && System.Net.IPAddress.TryParse(t[0], out var ip) ? Interface.CallHook("IOnRconMessage", ip, t[1]) : null;
    }

    /// The heli's AI component (plugins read `helicopterBase` and the target list off it).
    static PatrolHelicopterAI? HeliAi(BaseNetworkable? heli)
    {
        if (heli is not PatrolHelicopter h) return null;
        h.myAI ??= h.gameObject.AddComponent<PatrolHelicopterAI>();
        h.myAI.helicopterBase = h;
        return h.myAI;
    }

    /// The heli AI's left or right `HelicopterTurret`, added on first use.
    static HelicopterTurret? HeliGun(BaseNetworkable? heli, bool left)
    {
        if (HeliAi(heli) is not { } ai) return null;
        var gun = left ? ai.leftGun : ai.rightGun;
        if (gun != null) return gun;
        gun = ai.gameObject.AddComponent<HelicopterTurret>();
        gun._heliAI = ai;
        gun.left = left;
        if (left) ai.leftGun = gun; else ai.rightGun = gun;
        return gun;
    }

    /// The server's item (HookItem) under its uid (Value).
    static Item? ServerItem(HookAbi* a) => a->Item == null ? null : ItemOf(*a->Item, a->Value);

    public static object? Call(string hook, BaseNetworkable? target, BaseEntity? by, HookAbi* a)
    {
        switch (hook)
        {
            // Signage passes the frame (I1 = 1); PhotoFrame and CarvablePumpkin do not.
            case "OnSignUpdated":
                return a->I1 != 0 ? Interface.CallHook(hook, target, by, a->I0) : Interface.CallHook(hook, target, by);
            case "OnBuyVendingItem":
                return Interface.CallHook(hook, target, by, a->I0, a->I1);
            case "OnVendingTransaction":
                return Interface.CallHook(hook, target, by, a->I0, a->I1, (ItemContainer?)null);
            case "OnExcavatorSuppliesRequested":
                return Interface.CallHook(hook, target, by, a->Third == null ? null : Entities.Of(*a->Third) as BaseEntity);
            case "CanPurchaseItem":
                return Interface.CallHook(hook, by, ServerItem(a), (Action<BasePlayer, Item>?)null, target, (ItemContainer?)null);
            case "CanAssignBed":
                return Interface.CallHook(hook, target, by, a->Value);
            case "CanChangeCode" or "OnCodeChanged":
                return Interface.CallHook(hook, target, by, a->Text.ToString(), a->I0 != 0);
            // (table, item, player): the item carries the server's uid (Value).
            case "OnItemResearch":
                return ServerItem(a) is { } item ? Interface.CallHook(hook, target, item, by) : null;
            case "CanResearchItem":
                return Interface.CallHook(hook, by, ServerItem(a));
            case "OnMeleeThrown":
                return ServerItem(a) is { } thrown ? Interface.CallHook(hook, target, thrown) : null;
            // I0 = left; CanBeTargeted with I1 set is a heli door gun's (`by` = the heli).
            case "CanBeTargeted" when a->I1 != 0:
                return HeliGun(by, a->I0 != 0) is { } gun ? Interface.CallHook(hook, target, gun) : null;
            case "OnHelicopterTarget":
                return HeliGun(target, a->I0 != 0) is { } heliGun ? Interface.CallHook(hook, heliGun, by) : null;
            case "CanHelicopterStrafe" or "CanHelicopterUseNapalm":
                return HeliAi(target) is { } heliAi ? Interface.CallHook(hook, heliAi) : null;
            case "CanHelicopterTarget" or "CanHelicopterStrafeTarget":
                return HeliAi(target) is { } ai ? Interface.CallHook(hook, ai, by as BasePlayer) : null;
            // `text` = message, username, color.
            case "OnServerMessage":
                var m = a->Text.ToString().Split('\n', 3);
                return m.Length == 3 ? Interface.CallHook(hook, m[0], m[1], m[2], a->Value) : null;
            case "OnClientCommand":
                return (target as BasePlayer)?.Connection is { } conn ? Interface.CallHook(hook, conn, a->Text.ToString()) : null;
            // The player's PlayerLoot, its source = `by`.
            case "OnLootNetworkUpdate":
                if ((target as BasePlayer)?.inventory is not { } inv) return null;
                inv.loot ??= inv.gameObject.AddComponent<PlayerLoot>();
                inv.loot.entitySource = by;
                return Interface.CallHook(hook, inv.loot);
            case "OnCargoShipHarborApproach":
                return Interface.CallHook(hook, target, null);
            case "CanChangeGrade" or "CanAffordUpgrade":
                return Interface.CallHook(hook, target, by, (BuildingGrade.Enum)a->I0, a->Value);
            case "OnPlayerDropActiveItem":
                var p = target as BasePlayer;
                return PlayerHooks.OwnItem(p, a->Value) is { } active ? Interface.CallHook(hook, p, active) : null;
            case "OnAirdrop":
                return Interface.CallHook(hook, target, new UnityEngine.Vector3(a->Px, a->Py, a->Pz));
            case "CanDropActiveItem" or "OnPlayerRecovered" or "OnCargoShipEgress" or "OnCargoShipHarborArrived" or "OnCargoShipHarborLeave" or "OnExplosiveDud" or "OnTurretStartup" or "OnTurretShutdown" or "OnCrateHackEnd" or "OnMlrsFiringEnded" or "OnPlayerSleepEnd" or "OnCrateDropped"
                or "OnEngineStartFinished" or "OnEngineStop" or "OnEngineStopped":
                return Interface.CallHook(hook, target);
            case "OnTerrainInitialized":
                return Interface.CallHook(hook);
            case "CanRenameBed":
                return Interface.CallHook(hook, target, by, a->Text.ToString());
            case "OnVendingShopRename":
                return Interface.CallHook(hook, target, a->Text.ToString(), by);
            case "OnTrapTrigger":
                return Interface.CallHook(hook, target, by?.gameObject);
            // Items = (into, dropped)'s items, uids in Value and Value2.
            case "CanCombineDroppedItem":
                if (a->ItemsLen >= 2 && target is WorldItem into) into.item = ItemOf(a->Items[0], a->Value);
                if (a->ItemsLen >= 2 && by is WorldItem dropped) dropped.item = ItemOf(a->Items[1], a->Value2);
                return Interface.CallHook(hook, target, by);
            case "OnCounterTargetChange":
                return Interface.CallHook(hook, target, by, a->I0);
            case "OnCounterModeToggle":
                return Interface.CallHook(hook, target, by, a->I0 != 0);
            case "CanDeployItem":
                return Interface.CallHook(hook, target, by, new NetworkableId(a->Value));
            case "OnEntityMarkHostile":
                return Interface.CallHook(hook, target, a->Px);
            case "OnPlayerKicked":
                return Interface.CallHook(hook, target, a->Text.ToString(), false);
            case "OnRconCommand":
                return RconMessage(a->Text.ToString());
            case "OnMagazineReload":
                return Interface.CallHook(hook, target, (by as BasePlayer)?.inventory, by);
            case "OnSprayCreate":
                var rot = UnityEngine.Quaternion.Euler(Bits(a->I0), Bits(a->I1), Bits(a->I2));
                return Interface.CallHook(hook, target, new UnityEngine.Vector3(a->Px, a->Py, a->Pz), rot);
            // Text = the bookmark name; empty: the hook takes none.
            case "OnBookmarkControl" or "OnBookmarkControlStarted" or "OnBookmarkControlEnd" or "OnBookmarkControlEnded":
                var cam = a->Third == null ? null : Entities.Of(*a->Third) as IRemoteControllable;
                var mark = a->Text.ToString();
                return mark.Length == 0 ? Interface.CallHook(hook, target, by, cam) : Interface.CallHook(hook, target, by, mark, cam);
            // Value = RPC id, Text = its method, Px = maxDistance; I0/I1 = maxDistance/checkParent passed.
            case "OnEntityDistanceCheck" or "OnEntityVisibilityCheck" or "OnEntityFromOwnerCheck":
                var (id, name) = ((uint)a->Value, a->Text.ToString());
                if (a->I1 != 0) return Interface.CallHook(hook, target, by, id, name, a->Px, a->I2 != 0);
                return a->I0 != 0 ? Interface.CallHook(hook, target, by, id, name, a->Px) : Interface.CallHook(hook, target, by, id, name);
            default:
                return Interface.CallHook(hook, target, by);
        }
    }
}
