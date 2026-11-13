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
    }
}

// Bodies hand their arguments to the server's port (Bridge.Original). NoInlining: an inlined call would skip
// a Harmony patch.
public partial class BasePlayer
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void Teleport(Vector3 position) => Bridge.Original(Sites.Teleport, this, new object[] { position });
}

public partial class BaseEntity
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void SignalBroadcast(Signal signal, string arg, Connection sourceConnection, string fallbackEffect, float maxDistance = 0f) =>
        Bridge.Original(Sites.SignalBroadcast, this, new object[] { signal, arg, sourceConnection, fallbackEffect, maxDistance });
}
