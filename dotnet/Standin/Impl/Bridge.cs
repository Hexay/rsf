using System;

namespace Rsf.Standin
{
    /// Calls out of the stand-in into the server; set by RsfHost at boot (the stand-in cannot
    /// reference it). Defaults are no-ops so the stand-in also loads in tools.
    public static class Bridge
    {
        public static Action<string> RunConsole = _ => { };
        /// (user id, message); 0 = every player.
        public static Action<ulong, string> Chat = (_, _) => { };
        public static Action<int, string> Log = (_, _) => { };
    }
}
