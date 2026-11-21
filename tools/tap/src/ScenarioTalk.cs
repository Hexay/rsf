using System;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// NPCTalking's conversation RPCs from a scenario player (`<npc>`: a tag, `#id` or
    /// `@<short prefab name>`): `rsf.talk <npc> <player> begin|end`
    /// and `rsf.talk <npc> <player> respond <node> <response>` build the RPCMessage a client's
    /// Server_BeginTalking / Server_EndTalking / Server_ResponsePressed carries (the response body:
    /// Int32 node, Int32 response, UInt32 0, UInt32 0, EntityID 0) and run the RPC method; its
    /// RPC_Server guards are skipped. `rsf.talk <npc> <player> ground` sets the player's
    /// modelState.onGround (CanTalkTo; a scenario bot has no ticks).
    /// </summary>
    internal static class ScenarioTalk
    {
        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("talk", "<npc> <player> begin|end|ground|respond [node] [response]", Talk));
        }

        internal static Network.NetRead Read(byte[] buf)
        {
            var read = Facepunch.Pool.Get<Network.NetRead>();
            // NetRead.Init and the Span overloads can't be named against the tap's mscorlib refs
            var stream = Facepunch.Pool.Get<BufferStream>();
            AccessTools.Method(typeof(BufferStream), "Initialize", new[] { typeof(byte[]), typeof(int) }).Invoke(stream, new object[] { buf, -1 });
            AccessTools.Field(typeof(Network.NetRead), "stream").SetValue(read, stream);
            return read;
        }

        /// `@<prefab name>`: the lowest-id map NPCTalking of that short prefab name; else a tag / `#id`.
        private static BaseEntity Npc(string tag)
        {
            if (!tag.StartsWith("@", StringComparison.Ordinal)) return Scenario.Find(tag);
            NPCTalking best = null;
            foreach (var e in BaseNetworkable.serverEntities)
                if (e is NPCTalking n && n.ShortPrefabName == tag.Substring(1) && (best == null || n.net.ID.Value < best.net.ID.Value)) best = n;
            return best;
        }

        private static void Talk(ConsoleSystem.Arg arg)
        {
            if (!(Npc(arg.GetString(0)) is NPCTalking npc) || !(Scenario.Find(arg.GetString(1)) is BasePlayer p))
            {
                arg.ReplyWith("rsf.talk: no npc/player");
                return;
            }
            var what = arg.GetString(2);
            if (what == "ground")
            {
                p.modelState.onground = true;
                arg.ReplyWith("rsf.talk ground");
                return;
            }
            var body = new byte[4 + 4 + 4 + 4 + 8];
            if (what == "respond")
            {
                BitConverter.GetBytes(arg.GetInt(3)).CopyTo(body, 0);
                BitConverter.GetBytes(arg.GetInt(4)).CopyTo(body, 4);
            }
            var method = what == "begin" ? "Server_BeginTalking" : what == "end" ? "Server_EndTalking" : what == "respond" ? "Server_ResponsePressed" : null;
            if (method == null)
            {
                arg.ReplyWith("rsf.talk: begin|end|ground|respond");
                return;
            }
            var msg = new BaseEntity.RPCMessage { connection = p.net?.connection, player = p, read = Read(body) };
            AccessTools.Method(typeof(NPCTalking), method, new[] { typeof(BaseEntity.RPCMessage) }).Invoke(npc, new object[] { msg });
            arg.ReplyWith($"rsf.talk {what} -> {npc.HasFlag(BaseEntity.Flags.Reserved1)}");
        }
    }
}
