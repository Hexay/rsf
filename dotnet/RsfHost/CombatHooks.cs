using Oxide.Core;

namespace RsfHost;

/// Hooks of crates/rsf-server/src/plugins/combat_hooks.rs (it says which slot holds what).
static unsafe class CombatHooks
{
    public static readonly HashSet<string> Names = ["OnWeaponFired", "OnPlayerDrink", "OnCorpsePopulate", "OnCrateSpawned"];

    public static object? Call(string hook, BaseNetworkable? target, BaseEntity? by, HookAbi* a) => hook switch
    {
        "OnWeaponFired" => Interface.CallHook(hook, target, by,
            ItemManager.FindItemDefinition(a->I0)?.GetComponent<ItemModProjectile>(),
            ProtoBuf.ProjectileShoot.Deserialize(new ReadOnlySpan<byte>(a->Bytes, (int)a->BytesLen).ToArray())),
        // Oxide's ExitWhenValidType: only a BaseCorpse returns.
        "OnCorpsePopulate" => Interface.CallHook(hook, target, by) as BaseCorpse,
        _ => Interface.CallHook(hook, target, by),
    };
}
