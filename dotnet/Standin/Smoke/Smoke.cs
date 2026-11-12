using System.Collections.Generic;
using Facepunch;
using UnityEngine;

// Compile-only check of the stand-in surface plugins lean on: `standingen smoke <out dir> dotnet/Standin/Smoke`.
public static class StandinSmoke
{
    public static void Use(BasePlayer player, ConsoleSystem.Arg arg)
    {
        ulong id = player.userID;
        string ids = player.UserIDString;
        int online = BasePlayer.activePlayerList.Count;
        var v = new Vector3(1, 2, 3);
        Vector3 moved = player.transform.position + v * 2f;
        BasePlayer caller = arg.Player();
        ConsoleSystem.Run(ConsoleSystem.Option.Server, "say hello", id, ids, online, moved, caller);
        ItemDefinition rock = ItemManager.FindItemDefinition("rock");
        List<int> pooled = Pool.Get<List<int>>();
        Pool.FreeUnmanaged(ref pooled);
        player.inventory.GiveItem(ItemManager.Create(rock, 1, 0UL));
    }
}
