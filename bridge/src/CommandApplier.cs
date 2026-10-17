using UnityEngine;

namespace Rsf.Bridge
{
    /// <summary>Applies one mod command on Unity's main thread. Kinds mirror <c>commands.rs</c>.</summary>
    internal static class CommandApplier
    {
        public static void Apply(CommandRepr c, string text)
        {
            switch (c.Kind)
            {
                case CommandRepr.ChatTo:
                    var player = BasePlayer.FindByID(c.Target);
                    if (player != null) player.ChatMessage(text);
                    break;
                case CommandRepr.Broadcast:
                    // Same console command BasePlayer.ChatMessage sends to one client.
                    ConsoleNetwork.BroadcastToAllClients("chat.add", 2, 0, text);
                    break;
                case CommandRepr.SpawnEntity:
                    var entity = GameManager.server.CreateEntity(text, new Vector3(c.X, c.Y, c.Z));
                    if (entity != null) entity.Spawn();
                    else Debug.LogWarning("[rsf] spawn-entity: unknown prefab " + text);
                    break;
                case CommandRepr.Log:
                    Debug.Log("[rsf mod] " + text);
                    break;
                default:
                    Debug.LogWarning("[rsf] unknown command kind " + c.Kind);
                    break;
            }
        }
    }
}
