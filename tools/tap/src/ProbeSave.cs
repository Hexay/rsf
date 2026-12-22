using System;
using System.Globalization;
using System.IO;
using System.Text;

namespace Rsf.Tap
{
    /// <summary>
    /// A `BaseNetworkable.SaveInfo` arg (docs/net/PROBES.md § Record): `{forDisk, forTransfer,
    /// forConnection: {userid, player} | null, time, frame, real}` (`cachedTime`'s Time bits, FrameCount, RealTimeSinceStartup bits);
    /// a vector probe adds `msg`, base64 of `info.msg` at entry, and the record's top-level `msg` is
    /// its form after the call (ProbeTap.Finish), so a Save override's output is recorded.
    /// </summary>
    internal static class ProbeSave
    {
        private static readonly MemoryStream Buf = new MemoryStream();

        public static void Append(StringBuilder sb, BaseNetworkable.SaveInfo info, bool msg)
        {
            sb.Append("{\"forDisk\":").Append(info.forDisk ? "true" : "false");
            sb.Append(",\"forTransfer\":").Append(info.forTransfer ? "true" : "false");
            sb.Append(",\"forConnection\":");
            var c = info.forConnection;
            if (c == null) sb.Append("null");
            else
            {
                sb.Append("{\"userid\":").Append(c.userid.ToString(CultureInfo.InvariantCulture)).Append(",\"player\":");
                ProbeValue.Append(sb, c.player as BaseNetworkable);
                sb.Append('}');
            }
            sb.Append(",\"time\":");
            ProbeValue.Append(sb, info.cachedTime.Time);
            sb.Append(",\"frame\":").Append(info.cachedTime.FrameCount.ToString(CultureInfo.InvariantCulture));
            sb.Append(",\"real\":");
            ProbeValue.Append(sb, info.cachedTime.RealTimeSinceStartup);
            if (msg)
            {
                sb.Append(",\"msg\":");
                Msg(sb, info.msg);
            }
            sb.Append('}');
        }

        /// A vector probe's `BaseNetworkable.LoadInfo` arg: `{fromDisk, fromCopy, fromTransfer, msg}`,
        /// `msg` the record being loaded (base64, at entry).
        public static void AppendLoad(StringBuilder sb, BaseNetworkable.LoadInfo info)
        {
            sb.Append("{\"fromDisk\":").Append(info.fromDisk ? "true" : "false");
            sb.Append(",\"fromCopy\":").Append(info.fromCopy ? "true" : "false");
            sb.Append(",\"fromTransfer\":").Append(info.fromTransfer ? "true" : "false");
            sb.Append(",\"msg\":");
            Msg(sb, info.msg);
            sb.Append('}');
        }

        /// The message serialized as it stands (a Save chain's partial msg), or null.
        public static void Msg(StringBuilder sb, ProtoBuf.Entity m)
        {
            if (m == null)
            {
                sb.Append("null");
                return;
            }
            Buf.SetLength(0);
            m.WriteToStream(Buf);
            sb.Append('"').Append(Convert.ToBase64String(Buf.GetBuffer(), 0, (int)Buf.Length)).Append('"');
        }

        /// The connection's player joins a vector's graph roots (it is who the save is for).
        public static BaseNetworkable Viewer(object arg) =>
            arg is BaseNetworkable.SaveInfo info ? info.forConnection?.player as BaseNetworkable : null;
    }
}
