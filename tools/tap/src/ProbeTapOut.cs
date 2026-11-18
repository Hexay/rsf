using System;
using System.Diagnostics;
using System.Globalization;
using System.Text;
using System.Threading;

namespace Rsf.Tap
{
    /// <summary>probe.jsonl's writer side of <see cref="ProbeTap"/>: size limit, raw records, summary.</summary>
    internal static partial class ProbeTap
    {
        private static void Write(StringBuilder sb)
        {
            lock (Gate)
            {
                if (_out != null && _bytes + sb.Length <= MaxBytes)
                {
                    _bytes += sb.Length;
                    _out.Write(sb.ToString());
                    _records++;
                }
                else _dropped++;
            }
        }

        /// A record built outside the generic probes (NavTap); `v` writes the object's members.
        public static void Raw(string fn, Action<StringBuilder> v)
        {
            if (_out == null || Thread.CurrentThread.ManagedThreadId != _mainThread) return;
            var sb = new StringBuilder(256);
            sb.Append("{\"t\":").Append(TapWriter.Format(TapWriter.Seconds())).Append(",\"seq\":").Append(_seq++).Append(",\"fn\":");
            ProbeValue.Str(sb, fn);
            sb.Append(",\"depth\":").Append(_depth).Append(",\"ent\":null,\"user\":null,\"v\":{");
            v(sb);
            Write(sb.Append("}}\n"));
        }

        public static void Flush()
        {
            lock (Gate) _out?.Flush();
        }

        public static string Close()
        {
            lock (Gate)
            {
                _out?.Dispose();
                _out = null;
            }
            return Summary();
        }

        public static string Summary()
        {
            var ms = _ticks * 1000.0 / Stopwatch.Frequency;
            return $"{{\"records\":{_records},\"dropped\":{_dropped},\"capped\":{_capped},\"bytes\":{_bytes},\"ms\":{ms.ToString("F1", CultureInfo.InvariantCulture)}}}";
        }
    }
}
