using Rsf.Standin;

/// A connected player as plugins see it: a proxy RsfHost creates and keeps in activePlayerList
/// (RsfHost/Players.cs). Only identity, admin state and messaging are real so far.
public partial class BasePlayer
{
    // Field Oxide's patcher injects into the real Assembly-CSharp (Rust.opj); Oxide.Rust's covalence layer uses it.
    public Oxide.Core.Libraries.Covalence.IPlayer IPlayer { get; set; }

    public static ListHashSet<BasePlayer> activePlayerList { get; set; } = new();
    public static ListHashSet<BasePlayer> sleepingPlayerList { get; set; } = new();
    public static ListHashSet<BasePlayer> bots { get; set; } = new();

    public EncryptedValue<ulong> userID { get; set; }
    public string UserIDString { get; set; }
    public string _displayName { get; set; }
    public virtual string displayName { get => _displayName; set => _displayName = value; }
    public bool rsfConnected;
    public bool IsConnected => rsfConnected;
    public bool IsAdmin => Connection is { authLevel: >= 2 };
    public bool IsDeveloper => false;
    public Network.Connection Connection => net?.connection;
    public bool IsSleeping() => !rsfConnected;
    public void SendEntitySnapshot(BaseNetworkable ent)
    {
        if (ent?.net != null) Bridge.SendSnapshot(userID, ent.net.ID.Value);
    }
    public void ChatMessage(string msg) => Bridge.Chat(userID, msg);
    public void SendConsoleCommand(string command, params object[] obj) => Bridge.ClientCommand(userID, ConsoleSystem.BuildCommand(command, obj));
    public void Kick(string reason, bool reserveSlot = true) => Bridge.RunConsole(ConsoleSystem.BuildCommand("kick", UserIDString, reason));
    public override float WaterFactor() => RsfWorld.WaterFactor(net?.ID.Value ?? 0);
}

namespace Rsf.Standin
{
    public static partial class RsfWorld
    {
        /// A player's WaterFactor by net id (the server's GetUnmountedWaterFactor port).
        public static System.Func<ulong, float> WaterFactor = _ => 0f;
    }
}

public partial struct EncryptedValue<TInner>
{
    public TInner Get() => _value;
    public void Set(TInner value) => _value = value;
    public override string ToString() => _value.ToString();
    public static implicit operator EncryptedValue<TInner>(TInner value) => new() { _value = value };
    public static implicit operator TInner(EncryptedValue<TInner> encrypted) => encrypted._value;
}

namespace UnityEngine
{
    public static partial class ArgEx
    {
        public static BasePlayer Player(this ConsoleSystem.Arg arg) => arg.Connection?.player as BasePlayer;
    }
}
