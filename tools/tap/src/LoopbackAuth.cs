using System.Collections;
using HarmonyLib;
using Network;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.loopbackauth 1`: a connection from 127.0.0.1 skips the Steam ticket check (Auth_Steam.Run)
    /// and is approved as if Steam had validated the SteamID it claims. Botfarm-only, on our local
    /// staging server (docs/design/BOTFARM.md); every other address goes through vanilla's auth.
    /// EAC needs nothing: tap-run's `server.encryption 0` makes the server insecure, and an insecure
    /// server's Auth_EAC approves locally (EACServer.OnJoinGame).
    /// </summary>
    internal static class LoopbackAuth
    {
        public static bool Enabled;

        public static void Arm(Harmony h)
        {
            h.Patch(AccessTools.Method(typeof(Auth_Steam), nameof(Auth_Steam.Run)),
                prefix: new HarmonyMethod(typeof(LoopbackAuth), nameof(SteamPrefix)));
        }

        public static bool IsLoopback(Connection c) => c?.IPAddressWithoutPort() == "127.0.0.1";

        /// Run is an iterator; replacing its result skips BeginPlayerSession and the 30 s wait.
        private static bool SteamPrefix(Connection connection, ref IEnumerator __result)
        {
            if (!Enabled || !IsLoopback(connection) || !connection.active || connection.rejected) return true;
            connection.authStatusSteam = "ok";
            connection.ownerid = connection.userid;
            __result = Skipped();
            Debug.Log($"[rsf-tap] loopback auth: {connection.userid} approved without a Steam ticket");
            return false;
        }

        private static IEnumerator Skipped()
        {
            yield break;
        }
    }
}
