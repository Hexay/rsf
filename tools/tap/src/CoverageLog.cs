using System;
using System.Globalization;
using System.IO;
using System.Text;
using Network;

namespace Rsf.Tap
{
    /// <summary>
    /// coverage.jsonl sink, one line per handled client message (docs/design/BOTFARM.md):
    /// {"t","conn","user","kind","type","name","id","ent","ok","reject"}. Kick and AntiHack lines
    /// that no handled message owns use kind "kick" / "antihack". Thread-safe (kicks can come from
    /// any thread).
    /// </summary>
    internal sealed class CoverageLog
    {
        private readonly object _gate = new object();
        private StreamWriter _out;
        private long _lines, _rejects;

        /// RPC guard tests seen inside handled messages (main thread only); proves the guard patches fire.
        public long GuardTests;

        public CoverageLog(string path)
        {
            _out = new StreamWriter(new FileStream(path, FileMode.Create, FileAccess.Write, FileShare.Read), new UTF8Encoding(false), 1 << 16);
        }

        public void Write(Connection conn, string kind, string type, string name, uint? id, ulong? ent, string reject)
        {
            var sb = new StringBuilder(192).Append("{\"t\":").Append(TapWriter.Now())
                .Append(",\"conn\":").Append(conn?.guid ?? 0)
                .Append(",\"user\":").Append(conn?.userid ?? 0)
                .Append(",\"kind\":");
            Str(sb, kind).Append(",\"type\":");
            Str(sb, type).Append(",\"name\":");
            Str(sb, name).Append(",\"id\":").Append(id.HasValue ? id.Value.ToString(CultureInfo.InvariantCulture) : "null")
                .Append(",\"ent\":").Append(ent.HasValue ? ent.Value.ToString(CultureInfo.InvariantCulture) : "null")
                .Append(",\"ok\":").Append(reject == null ? "true" : "false")
                .Append(",\"reject\":");
            Str(sb, reject).Append('}');
            lock (_gate)
            {
                if (_out == null) return;
                _lines++;
                if (reject != null) _rejects++;
                _out.Write(sb.ToString());
                _out.Write('\n');
            }
        }

        public void Flush()
        {
            lock (_gate) _out?.Flush();
        }

        public string Close()
        {
            lock (_gate)
            {
                _out?.Dispose();
                _out = null;
                return Summary();
            }
        }

        public string Summary() => $"{{\"lines\":{_lines},\"rejects\":{_rejects},\"guard_tests\":{GuardTests}}}";

        private static StringBuilder Str(StringBuilder sb, string s)
        {
            if (s == null) return sb.Append("null");
            sb.Append('"');
            foreach (var c in s)
            {
                if (c == '"' || c == '\\') sb.Append('\\').Append(c);
                else if (c < 0x20) sb.Append("\\u").Append(((int)c).ToString("x4"));
                else sb.Append(c);
            }
            return sb.Append('"');
        }
    }
}
