using Oxide.Core;

namespace RsfHost;

/// Hooks of crates/rsf-server/src/plugins/device_hooks.rs (it says which slot holds what); the rest pass (target, by).
static unsafe class DeviceHooks
{
    public static readonly HashSet<string> Names =
    [
        "OnTurretDeauthorize", "OnTurretClearList", "OnTurretModeToggle", "OnQuarryToggle", "OnPlayerCorpseSpawned",
        "OnCardSwipe", "OnElevatorMove", "OnElevatorButtonPress", "OnPlayerLand", "OnInputUpdate", "OnTurretToggle",
    ];

    public static object? Call(string hook, BaseNetworkable? target, BaseEntity? by, HookAbi* a) => hook switch
    {
        "OnCardSwipe" => Interface.CallHook(hook, target, by as Keycard, a->Third == null ? null : Entities.Of(*a->Third) as BasePlayer),
        "OnElevatorMove" => Interface.CallHook(hook, target, a->I0),
        "OnInputUpdate" => Interface.CallHook(hook, target, a->I0, a->I1),
        "OnTurretToggle" => Interface.CallHook(hook, target),
        "OnElevatorButtonPress" => Interface.CallHook(hook, target, by, a->I0, a->I1 != 0),
        "OnPlayerLand" => Interface.CallHook(hook, target, a->Px),
        _ => Interface.CallHook(hook, target, by),
    };
}
