using Oxide.Core;

namespace RsfHost;

/// Hooks of crates/rsf-server/src/plugins/interact_hooks.rs and event_hooks.rs (they say which
/// slot holds what); the rest pass (target, by).
static unsafe class InteractHooks
{
    public static readonly HashSet<string> Names =
    [
        "OnDoorClosed", "CanUpdateSign", "OnSignUpdated", "CanAdministerVending", "OnRotateVendingMachine", "OnVendingShopOpened",
        "OnBuyVendingItem", "CanHideStash", "OnSpinWheel", "OnVehiclePush", "CanAssignBed", "CanChangeCode", "OnPlayerRevive",
        "OnPlayerRecovered", "OnHealingItemUse", "OnItemResearch", "CanChangeGrade", "CanAffordUpgrade", "CanDropActiveItem",
        "OnPlayerDropActiveItem", "OnCargoPlaneSignaled", "OnSupplyDropDropped", "OnAirdrop", "OnCargoShipEgress",
    ];

    public static object? Call(string hook, BaseNetworkable? target, BaseEntity? by, HookAbi* a)
    {
        switch (hook)
        {
            // Signage passes the frame (I1 = 1); PhotoFrame and CarvablePumpkin do not.
            case "OnSignUpdated":
                return a->I1 != 0 ? Interface.CallHook(hook, target, by, a->I0) : Interface.CallHook(hook, target, by);
            case "OnBuyVendingItem":
                return Interface.CallHook(hook, target, by, a->I0, a->I1);
            case "CanAssignBed":
                return Interface.CallHook(hook, target, by, a->Value);
            case "CanChangeCode":
                return Interface.CallHook(hook, target, by, a->Text.ToString(), a->I0 != 0);
            // (table, item, player): the item carries the server's uid (Value).
            case "OnItemResearch":
                if (a->Item == null || ItemManager.CreateByItemID(a->Item->ItemId, Math.Max(1, a->Item->Amount), a->Item->Skin) is not { } item) return null;
                item.uid = new ItemId(a->Value);
                return Interface.CallHook(hook, target, item, by);
            case "CanChangeGrade" or "CanAffordUpgrade":
                return Interface.CallHook(hook, target, by, (BuildingGrade.Enum)a->I0, a->Value);
            case "OnPlayerDropActiveItem":
                var p = target as BasePlayer;
                return PlayerHooks.OwnItem(p, a->Value) is { } active ? Interface.CallHook(hook, p, active) : null;
            case "OnAirdrop":
                return Interface.CallHook(hook, target, new UnityEngine.Vector3(a->Px, a->Py, a->Pz));
            case "CanDropActiveItem" or "OnPlayerRecovered" or "OnCargoShipEgress":
                return Interface.CallHook(hook, target);
            default:
                return Interface.CallHook(hook, target, by);
        }
    }
}
