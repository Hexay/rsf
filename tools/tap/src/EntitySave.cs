using System;
using System.IO;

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

        private static readonly MemoryStream Buf = new MemoryStream();

        internal static string Base64(BaseNetworkable n)
        {
            var info = new BaseNetworkable.SaveInfo { forDisk = true, cachedTime = BaseNetworkable.ThreadSafeTime.TakeSnapshot() };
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
            finally { Saving = outer; }
            return Convert.ToBase64String(Buf.GetBuffer(), 0, (int)Buf.Length);
        }
    }
}
