using System;
using System.IO;
using System.Text;

namespace Rsf.Tap
{
    /// The bytes in a NetWrite or MemoryStream as base64 (docs/net/PROBES.md § Record). A Stream param's `out` holds only
    /// what the call wrote.
    internal static class ProbeStream
    {
        public static void Append(StringBuilder sb, Stream stream, long from)
        {
            var (buffer, length) = Bytes(stream);
            if (buffer == null || length < from)
            {
                new Unrecorded(stream.GetType(), "no bytes").Append(sb);
                return;
            }
            sb.Append('"').Append(Convert.ToBase64String(buffer, (int)from, length - (int)from)).Append('"');
        }

        public static long Length(Stream stream) => Bytes(stream).Item2;

        // Gotcha: never NetWrite.Length after a send: its stream is back in the pool and null
        private static (byte[], int) Bytes(Stream stream)
        {
            try
            {
                if (stream is Network.NetWrite w) return w.GetBuffer();
                if (stream is MemoryStream m) return (m.ToArray(), (int)m.Length);
            }
            catch (Exception)
            {
                return (null, -1);
            }
            return (null, -1);
        }
    }

    /// A Stream param of a vector probe's call and its length at entry.
    internal sealed class StreamArg
    {
        public string Name;
        public Stream Stream;
        public long From;
    }
}
