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
        /// A console command run on one client (BasePlayer.SendConsoleCommand).
        public static Action<ulong, string> ClientCommand = (_, _) => { };
        /// (user id, net id): the server's snapshot of that entity to the player.
        public static Action<ulong, ulong> SendSnapshot = (_, _) => { };
        /// (site key, instance (null: static), arguments) → result (bool = 0/1): a routed method's body (Routed.cs).
        public static Func<string, object, object[], double> Original = (_, _, _) => 0;
        public static string SaveFileName = "proceduralmap.0.0.289.sav";
        public static string BuildNumber = "0";
    }
}
