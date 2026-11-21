using System;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.rpcstr <tag> <player> <Method> <text>`: an RPC body that reads one string, called with
    /// the tagged player and `text` as the payload (the method's RPC_Server guards skipped).
    /// </summary>
    internal static class ScenarioRpc
    {
        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("rpcstr", "<tag> <player> <Method> <text>", RpcStr));
        }

        private static void RpcStr(ConsoleSystem.Arg arg)
        {
            var e = Scenario.Find(arg.GetString(0));
            if (e == null || !(Scenario.Find(arg.GetString(1)) is BasePlayer p)) { arg.ReplyWith("rsf.rpcstr: no entity/player"); return; }
            var m = AccessTools.Method(e.GetType(), arg.GetString(2), new[] { typeof(BaseEntity.RPCMessage) });
            if (m == null) { arg.ReplyWith("rsf.rpcstr: no " + arg.GetString(2)); return; }
            m.Invoke(e, new object[] { StringMessage(p, arg.GetString(3)) });
            arg.ReplyWith($"rsf.rpcstr {arg.GetString(2)} {arg.GetString(3)}");
        }

        /// An RPCMessage from `p` whose read holds `text` as `NetRead.String` reads it (u32 length, UTF-8).
        public static BaseEntity.RPCMessage StringMessage(BasePlayer p, string text)
        {
            var bytes = System.Text.Encoding.UTF8.GetBytes(text);
            var buf = new byte[4 + bytes.Length];
            BitConverter.GetBytes((uint)bytes.Length).CopyTo(buf, 0);
            bytes.CopyTo(buf, 4);
            var read = Facepunch.Pool.Get<Network.NetRead>();
            // NetRead.Init and the Span overloads can't be named against the tap's mscorlib refs
            var stream = Facepunch.Pool.Get<BufferStream>();
            AccessTools.Method(typeof(BufferStream), "Initialize", new[] { typeof(byte[]), typeof(int) }).Invoke(stream, new object[] { buf, -1 });
            AccessTools.Field(typeof(Network.NetRead), "stream").SetValue(read, stream);
            return new BaseEntity.RPCMessage { connection = p.net?.connection, player = p, read = read };
        }
    }
}
