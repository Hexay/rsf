using System.Runtime.CompilerServices;
using Network;
using Rsf.Standin;
using UnityEngine;

namespace Rsf.Standin
{
    /// Methods the server routes through Harmony patches (RsfHost/Routing.cs): their key, which is
    /// crates/rsf-plugins/src/sites.rs's too.
    public static class Sites
    {
        public const string Teleport = "BasePlayer.Teleport(Vector3)";
        public const string SignalBroadcast = "BaseEntity.SignalBroadcast(Signal,String,Connection,String,Single)";
        public const string EffectSend = "EffectNetwork.Send(Effect,EntityNetworkRange)";
        public const string ItemOwnership = "Item.SetItemOwnership(BasePlayer,Phrase)";
        public const string CanBeLooted = "BasePlayer.CanBeLooted(BasePlayer)";
        public const string ScaledDuration = "ItemCrafter.GetScaledDuration(ItemBlueprint,Single,Boolean)";
        public const string DoPickup = "CollectibleEntity.DoPickup(BasePlayer,Boolean)";
        public const string GiveResourceFromItem = "ResourceDispenser.GiveResourceFromItem(BasePlayer,ItemAmount,Single,Single,AttackEntity)";
        public const string AssignFinishBonus = "ResourceDispenser.AssignFinishBonus(BasePlayer,Single,AttackEntity)";
        public const string SayImpl = "Chat.sayImpl(ChatChannel,Arg)";
        public const string Broadcast = "Chat.Broadcast(String,String,String,UInt64)";
        public const string PlayerInit = "BasePlayer.PlayerInit(Connection)";
        public const string AutomatedSave = "SaveRestore.DoAutomatedSave(Boolean)";
        public const string Load = "SaveRestore.Load(String,Boolean)";
        public const string OpenConnection = "ServerMgr.OpenConnection(Boolean)";
        public const string StartupShared = "Bootstrap.StartupShared()";
        public const string CombatDie = "BaseCombatEntity.Die(HitInfo)";
        public const string OnDisconnected = "BasePlayer.OnDisconnected()";
        public const string ShouldDropActiveItem = "BasePlayer.ShouldDropActiveItem()";
        public const string Say = "Chat.say(Arg)";
        public const string PlayerAction = "Chat.BroadcastPlayerAction(BasePlayer,String)";
        public const string PlayerAction2 = "Chat.BroadcastPlayerAction(BasePlayer,String,BasePlayer,String)";
        public const string MountPlayer = "BaseMountable.MountPlayer(BasePlayer)";
        public const string OvenSwitch = "BaseOven.SVSwitch(RPCMessage)";
        public const string SetParent = "BaseEntity.SetParent(BaseEntity,UInt32,Boolean,Boolean)";
        public const string Hurt = "BaseCombatEntity.Hurt(Single,DamageType,BaseEntity,Boolean)";
        public const string EndLooting = "BasePlayer.EndLooting()";
        public const string LootClear = "PlayerLoot.Clear()";
        public const string EnsureDismounted = "BasePlayer.EnsureDismounted()";
        public const string Die = "BasePlayer.Die(HitInfo)";
        public const string DismountPlayer = "BaseMountable.DismountPlayer(BasePlayer,Boolean)";
        public const string StartCooking = "BaseOven.StartCooking()";
        public const string StopCooking = "BaseOven.StopCooking()";
        public const string SpawnLoot = "LootContainer.SpawnLoot()";
        public const string PopulateLoot = "LootContainer.PopulateLoot()";
        public const string CanBuild = "BasePlayer.CanBuild()";
        public const string Kill = "BaseNetworkable.Kill(DestroyMode,Boolean)";
        public const string LimitNetworking = "BaseNetworkable.set_limitNetworking(Boolean)";
        public const string MilkedAmount = "Cow.MilkedAmount()";
        public const string TryMilk = "Cow.TryMilk(BasePlayer)";
        public const string CanRunWithNoFuel = "BaseOven.get_CanRunWithNoFuel()";
        public const string PickFruit = "GrowableEntity.RPC_PickFruit(RPCMessage)";
        public const string TakeClone = "GrowableEntity.RPC_TakeClone(RPCMessage)";
        public const string RemoveDying = "GrowableEntity.RPC_RemoveDying(RPCMessage)";
        public const string PickFruitAll = "GrowableEntity.RPC_PickFruitAll(RPCMessage)";
        public const string TakeCloneAll = "GrowableEntity.RPC_TakeCloneAll(RPCMessage)";
        public const string RemoveDyingAll = "GrowableEntity.RPC_RemoveDyingAll(RPCMessage)";
    }
}

// Bodies hand their arguments to the server's port (Bridge.Original). NoInlining: an inlined call would skip
// a Harmony patch.
public partial class BasePlayer
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void Teleport(Vector3 position) => Bridge.Original(Sites.Teleport, this, new object[] { position });

    [MethodImpl(MethodImplOptions.NoInlining)]
    public override bool CanBeLooted(BasePlayer player) => Bridge.Original(Sites.CanBeLooted, this, new object[] { player }) != 0;

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void PlayerInit(Connection c) => Bridge.Original(Sites.PlayerInit, this, new object[] { c });

    [MethodImpl(MethodImplOptions.NoInlining)]
    public virtual void OnDisconnected() => Bridge.Original(Sites.OnDisconnected, this, new object[0]);

    [MethodImpl(MethodImplOptions.NoInlining)]
    public virtual bool ShouldDropActiveItem() => Bridge.Original(Sites.ShouldDropActiveItem, this, new object[0]) != 0;
}

public partial class BaseCombatEntity
{
    // The server passes the initiator only (HitInfo.Initiator); a plugin's own call keeps it too.
    [MethodImpl(MethodImplOptions.NoInlining)]
    public virtual void Die(HitInfo info = null) => Bridge.Original(Sites.CombatDie, this, new object[] { info });
}

namespace ConVar
{
    public partial class Chat
    {
        [MethodImpl(MethodImplOptions.NoInlining)]
        public static void sayImpl(ChatChannel targetChannel, ConsoleSystem.Arg arg) =>
            Bridge.Original(Sites.SayImpl, null, new object[] { targetChannel, arg });

        [MethodImpl(MethodImplOptions.NoInlining)]
        public static void Broadcast(string message, string username = "SERVER", string color = "#eee", ulong userid = 0uL) =>
            Bridge.Original(Sites.Broadcast, null, new object[] { message, username, color, userid });

        [MethodImpl(MethodImplOptions.NoInlining)]
        public static void say(ConsoleSystem.Arg arg) => Bridge.Original(Sites.Say, null, new object[] { arg });

        [MethodImpl(MethodImplOptions.NoInlining)]
        public static void BroadcastPlayerAction(BasePlayer subject, string action) =>
            Bridge.Original(Sites.PlayerAction, null, new object[] { subject, action });

        [MethodImpl(MethodImplOptions.NoInlining)]
        public static void BroadcastPlayerAction(BasePlayer subjectA, string middle, BasePlayer subjectB, string suffix) =>
            Bridge.Original(Sites.PlayerAction2, null, new object[] { subjectA, middle, subjectB, suffix });
    }
}

public partial class BaseMountable
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void MountPlayer(BasePlayer player) => Bridge.Original(Sites.MountPlayer, this, new object[] { player });
}

public partial class GrowableEntity
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void RPC_PickFruit(BaseEntity.RPCMessage msg) => Bridge.Original(Sites.PickFruit, this, new object[] { msg });

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void RPC_TakeClone(BaseEntity.RPCMessage msg) => Bridge.Original(Sites.TakeClone, this, new object[] { msg });

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void RPC_RemoveDying(BaseEntity.RPCMessage msg) => Bridge.Original(Sites.RemoveDying, this, new object[] { msg });

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void RPC_PickFruitAll(BaseEntity.RPCMessage msg) => Bridge.Original(Sites.PickFruitAll, this, new object[] { msg });

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void RPC_TakeCloneAll(BaseEntity.RPCMessage msg) => Bridge.Original(Sites.TakeCloneAll, this, new object[] { msg });

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void RPC_RemoveDyingAll(BaseEntity.RPCMessage msg) => Bridge.Original(Sites.RemoveDyingAll, this, new object[] { msg });
}

public partial class BaseOven
{
    // The server read the bit already; Bridge.Original reads it again from `msg.read` (RsfHost/RoutingEntity.cs).
    [MethodImpl(MethodImplOptions.NoInlining)]
    public virtual void SVSwitch(BaseEntity.RPCMessage msg) => Bridge.Original(Sites.OvenSwitch, this, new object[] { msg });

    // BaseOven's own body only: Stove's, Composter's and ElectricOven's overrides stay vanilla's.
    // Public like every stand-in member (vanilla's is protected).
    public virtual bool CanRunWithNoFuel
    {
        [MethodImpl(MethodImplOptions.NoInlining)]
        get => Bridge.Original(Sites.CanRunWithNoFuel, this, new object[0]) != 0;
    }
}

namespace Rust.Ai.Gen2
{
    public partial class Cow
    {
        // Bridge.Original passes MilkCooldown as the prefixes left it; true = the body ran.
        [MethodImpl(MethodImplOptions.NoInlining)]
        public bool TryMilk(global::BasePlayer player) => Bridge.Original(Sites.TryMilk, this, new object[] { player }) != 0;

        [MethodImpl(MethodImplOptions.NoInlining)]
        public int MilkedAmount() => (int)Bridge.Original(Sites.MilkedAmount, this, new object[0]);
    }
}

public partial class SaveRestore
{
    // Not an iterator: patches run at the call, as on vanilla's, and the save is done when it returns.
    [MethodImpl(MethodImplOptions.NoInlining)]
    public System.Collections.IEnumerator DoAutomatedSave(bool AndWait = false)
    {
        Bridge.Original(Sites.AutomatedSave, this, new object[] { AndWait });
        return System.Linq.Enumerable.Empty<object>().GetEnumerator();
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public static bool Load(string strFilename = "", bool allowOutOfDateSaves = false) =>
        Bridge.Original(Sites.Load, null, new object[] { strFilename, allowOutOfDateSaves }) != 0;
}

public partial class ServerMgr
{
    // Replayed at plugin boot (rsf-server plugins/route_server.rs boot_load).
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void OpenConnection(bool useSteamServer = true) => Bridge.Original(Sites.OpenConnection, this, new object[] { useSteamServer });
}

public partial class Bootstrap
{
    // Replayed at plugin boot before Load, as OpenConnection.
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void StartupShared() => Bridge.Original(Sites.StartupShared, this, System.Array.Empty<object>());
}

public partial class BaseEntity
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void SignalBroadcast(Signal signal, string arg, Connection sourceConnection, string fallbackEffect, float maxDistance = 0f) =>
        Bridge.Original(Sites.SignalBroadcast, this, new object[] { signal, arg, sourceConnection, fallbackEffect, maxDistance });
}

public static partial class EffectNetwork
{
    // The server sends it: `broadcast` and `targets` are not passed (docs/server/PLUGINS.md § Harmony routing).
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void Send(Effect effect, EntityNetworkRange networkRange = (EntityNetworkRange)1) =>
        Bridge.Original(Sites.EffectSend, null, new object[] { effect, networkRange });
}

public partial class ItemCrafter
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static float GetScaledDuration(ItemBlueprint bp, float workbenchLevel, bool isInTutorial) =>
        (float)Bridge.Original(Sites.ScaledDuration, null, new object[] { bp, workbenchLevel, isInTutorial });
}

public partial class CollectibleEntity
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void DoPickup(BasePlayer reciever, bool eat = false) => Bridge.Original(Sites.DoPickup, this, new object[] { reciever, eat });
}

public partial class ResourceDispenser
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void GiveResourceFromItem(BasePlayer entity, ItemAmount itemAmt, float gatherDamage, float destroyFraction, AttackEntity attackWeapon) =>
        Bridge.Original(Sites.GiveResourceFromItem, this, new object[] { entity, itemAmt, gatherDamage, destroyFraction, attackWeapon });

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void AssignFinishBonus(BasePlayer player, float fraction, AttackEntity weapon) =>
        Bridge.Original(Sites.AssignFinishBonus, this, new object[] { player, fraction, weapon });
}

public partial class Item
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void SetItemOwnership(BasePlayer player, Translate.Phrase reason) =>
        Bridge.Original(Sites.ItemOwnership, this, new object[] { player, reason });
}
