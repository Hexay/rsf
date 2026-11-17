using System;
using System.Collections.Generic;
using Rsf.Standin;

namespace Rsf.Standin
{
    public static partial class RsfWorld
    {
        /// A player's name as the server knows it (connected or seen); null for none.
        public static Func<ulong, string> PlayerName = _ => null;
    }
}

/// ServerMgr.Instance.persistance (RsfHost/WorldSync.cs): names from the server, player infos kept
/// in memory. The server has no per-player blueprint store to mirror yet.
public partial class UserPersistance
{
    readonly Dictionary<ulong, string> rsfNames = new();
    readonly Dictionary<ulong, ProtoBuf.PersistantPlayer> rsfInfos = new();

    public string GetPlayerName(ulong playerID) =>
        rsfNames.TryGetValue(playerID, out var n) ? n : RsfWorld.PlayerName(playerID);

    public void SetPlayerName(ulong playerID, string name) => rsfNames[playerID] = name;

    public void SetDefaultPlayerName(ulong playerID, string name) => rsfNames.TryAdd(playerID, name);

    public bool DoesPlayerExist(ulong steamId) => GetPlayerName(steamId) != null;

    public ProtoBuf.PersistantPlayer GetPlayerInfo(ulong playerID)
    {
        if (!rsfInfos.TryGetValue(playerID, out var info))
            rsfInfos[playerID] = info = new ProtoBuf.PersistantPlayer { unlockedItems = new List<int>() };
        return info;
    }

    public void SetPlayerInfo(ulong playerID, ProtoBuf.PersistantPlayer info) => rsfInfos[playerID] = info;
}
