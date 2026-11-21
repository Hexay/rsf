using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using Network;
using Network.Relay;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// JSONL sink, one line per packet: {t, conn, dir, type, len, to, fake?, conns?, f?, tt?, raw}. Called
    /// from the network write thread and the main thread, hence the lock. Stops (never throws) at maxBytes.
    /// f/tt: Time.frameCount and Time.time bits of the frame whose Net.sv.Cycle handled a client packet.
    /// </summary>
    internal sealed class TapWriter
    {
        private const int LowestUserPacket = 140;
        private static readonly string[] Hex = Enumerable.Range(0, 256).Select(i => i.ToString("x2")).ToArray();

        private readonly object _gate = new object();
        private readonly int _mainThread = System.Threading.Thread.CurrentThread.ManagedThreadId;
        private readonly long _maxBytes;
        private readonly Dictionary<string, long> _counts = new Dictionary<string, long>();
        private StreamWriter _out;
        private long _bytes;
        private long _dropped;
        private int _failures;

        public TapWriter(string path, long maxBytes)
        {
            _maxBytes = maxBytes;
            _out = new StreamWriter(new FileStream(path, FileMode.Create, FileAccess.Write, FileShare.Read), new UTF8Encoding(false), 1 << 20);
        }

        public void Out(NetWrite write)
        {
            var (buf, len) = write.GetBuffer();
            var conns = write.connections;
            var first = conns != null && conns.Count > 0 ? conns[0] : null;
            // Every recipient, so a broadcast can be attributed to each player (several replayed together).
            var all = conns != null && conns.Count > 1 ? string.Join(",", conns.Select(c => c.guid)) : null;
            Record("out", buf, len, first?.guid ?? 0, conns?.Count ?? 0, first != null && RustRelay.IsFakeConnection(first), all, null);
        }

        public void In(NetRead read)
        {
            var (buf, len) = read.GetBuffer();
            // Time.* throws off the main thread; ServerMgr.Update → Net.sv.Cycle calls ProcessRead on it.
            var frame = System.Threading.Thread.CurrentThread.ManagedThreadId != _mainThread ? null
                : ",\"f\":" + Time.frameCount.ToString(CultureInfo.InvariantCulture)
                  + ",\"tt\":" + ((uint)BitConverter.SingleToInt32Bits(Time.time)).ToString(CultureInfo.InvariantCulture);
            Record("in", buf, len, read.connection?.guid ?? read.guid, 1, false, null, frame);
        }

        private void Record(string dir, byte[] buf, int len, ulong conn, int to, bool fake, string conns, string frame)
        {
            // Ids below 140 are RakNet's own (NEW_INCOMING_CONNECTION etc.), consumed by the transport.
            if (buf == null || len < 1 || buf[0] < LowestUserPacket) return;
            var id = buf[0] - LowestUserPacket;
            // Enum.ToString picks the alias `Last` for 28.
            var type = id == (int)Message.Type.PackedSyncVar ? "PackedSyncVar"
                : id < (int)Message.Type.PackedSyncVar ? ((Message.Type)id).ToString()
                : "id" + buf[0];
            var sb = new StringBuilder(96 + len * 2);
            sb.Append("{\"t\":").Append(Now())
              .Append(",\"conn\":").Append(conn)
              .Append(",\"dir\":\"").Append(dir)
              .Append("\",\"type\":\"").Append(type)
              .Append("\",\"len\":").Append(len)
              .Append(",\"to\":").Append(to);
            if (fake) sb.Append(",\"fake\":true");
            if (conns != null) sb.Append(",\"conns\":[").Append(conns).Append(']');
            if (frame != null) sb.Append(frame);
            sb.Append(",\"raw\":\"");
            for (var i = 0; i < len; i++) sb.Append(Hex[buf[i]]);
            sb.Append("\"}");
            lock (_gate)
            {
                if (_out == null) return;
                var key = dir + " " + type;
                _counts[key] = _counts.TryGetValue(key, out var n) ? n + 1 : 1;
                if (_bytes + sb.Length + 1 > _maxBytes)
                {
                    _dropped++;
                    return;
                }
                _bytes += sb.Length + 1;
                _out.Write(sb.ToString());
                _out.Write('\n');
            }
        }

        /// A `{"t","kind":"mark","label","uid"}` record (rsf.mark; `uid` = `Net.sv`'s last id given);
        /// returns its t, or null once closed. Not counted against maxBytes: a scenario boundary
        /// must never be dropped.
        public string Mark(string label, ulong uid)
        {
            var t = Now();
            var line = "{\"t\":" + t + ",\"kind\":\"mark\",\"label\":\"" + label + "\",\"uid\":" + uid + "}";
            lock (_gate)
            {
                if (_out == null) return null;
                _counts["mark"] = _counts.TryGetValue("mark", out var n) ? n + 1 : 1;
                _bytes += line.Length + 1;
                _out.Write(line);
                _out.Write('\n');
                _out.Flush();
            }
            return t;
        }

        /// `{"t","kind":"spawn","id","prefab","load"}` per BaseNetworkable.Spawn (load = a save record).
        public void Spawn(ulong uid, uint prefab, bool load)
        {
            var line = "{\"t\":" + Now() + ",\"kind\":\"spawn\",\"id\":" + uid + ",\"prefab\":" + prefab + ",\"load\":" + (load ? 1 : 0) + "}";
            lock (_gate)
            {
                if (_out == null || _bytes >= _maxBytes) return;
                _counts["spawn"] = _counts.TryGetValue("spawn", out var n) ? n + 1 : 1;
                _bytes += line.Length + 1;
                _out.Write(line);
                _out.Write('\n');
            }
        }

        /// The tap stream's clock (unix seconds); coverage.jsonl shares it.
        internal static string Now() => Format(Seconds());

        internal static double Seconds() => (DateTime.UtcNow - DateTime.UnixEpoch).TotalSeconds;

        internal static string Format(double t) => t.ToString("F6", CultureInfo.InvariantCulture);

        public void Fail(Exception ex)
        {
            // Log the first few only: a broken patch would otherwise spam once per packet.
            if (System.Threading.Interlocked.Increment(ref _failures) <= 5) Debug.LogError("[rsf-tap] record failed: " + ex);
        }

        public void Flush()
        {
            lock (_gate) _out?.Flush();
        }

        /// Closes the file and returns a JSON summary (seen counts include dropped lines).
        public string Close()
        {
            lock (_gate)
            {
                if (_out == null) return "{}";
                _out.Flush();
                _out.Dispose();
                _out = null;
                var counts = string.Join(",", _counts.OrderBy(kv => kv.Key, StringComparer.Ordinal).Select(kv => $"\"{kv.Key}\":{kv.Value}"));
                return $"{{\"bytes\":{_bytes},\"dropped\":{_dropped},\"failures\":{_failures},\"seen\":{{{counts}}}}}";
            }
        }
    }
}
