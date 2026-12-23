using System;
using System.IO;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// An entity's disk save (`Save(forDisk)` + `PostSave`) as base64 of its `ProtoBuf.Entity`, for
    /// watch records and `save = true` vector probes. While it runs, `Saving` holds: RandTap drops the
    /// save's own draws and ProbeTap records nothing.
    /// </summary>
    internal static class EntitySave
    {
        internal static bool Saving;

        /// `cachedTime.RealTimeSinceStartup` of the last `Base64`.
        internal static float RealTime;

        private static readonly MemoryStream Buf = new MemoryStream();

        // BasePlayer.Save(forDisk) writes the player state out and clears this: a snapshot must not
        private static readonly AccessTools.FieldRef<BasePlayer, bool> StateDirty = AccessTools.FieldRefAccess<BasePlayer, bool>("_playerStateDirty");

        internal static string Base64(BaseNetworkable n)
        {
            var p = n as BasePlayer;
            var dirty = !ReferenceEquals(p, null) && StateDirty(p);
            var info = new BaseNetworkable.SaveInfo { forDisk = true, cachedTime = BaseNetworkable.ThreadSafeTime.TakeSnapshot() };
            RealTime = info.cachedTime.RealTimeSinceStartup;
            var outer = Saving;
            Saving = true;
            try
            {
                using (info.msg = Facepunch.Pool.Get<ProtoBuf.Entity>())
                {
                    n.Save(info);
                    Buf.SetLength(0);
                    info.msg.WriteToStream(Buf);
                    n.PostSave(info);
                }
            }
            finally
            {
                Saving = outer;
                if (dirty) StateDirty(p) = true;
            }
            return Convert.ToBase64String(Buf.GetBuffer(), 0, (int)Buf.Length);
        }
    }
}
