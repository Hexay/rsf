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
    /// JSONL sink, one line per packet: {t, conn, dir, type, len, to, fake?, conns?, f?, tt?, sf?, stt?, raw}.
    /// Called from the network write thread and the main thread, hence the lock. Stops (never throws) at maxBytes.
    /// f/tt: Time.frameCount and Time.time bits of the frame whose Net.sv.Cycle handled a client packet.
    /// sf/stt: the same of the frame whose NetWrite.Send/SendImmediate queued a server send (see Stamp).
    /// </summary>
    internal sealed class TapWriter
    {
        private const int LowestUserPacket = 140;
        private const int MaxPendingSends = 1 << 16;
        private static readonly string[] Hex = Enumerable.Range(0, 256).Select(i => i.ToString("x2")).ToArray();

        private readonly object _gate = new object();
        private readonly object _sendGate = new object();
        // Keyed by instance: NetWrite is pooled, and with BaseNetwork.Multithreading ProcessWrite runs on the write thread.
        private readonly Dictionary<NetWrite, string> _sendFrames = new Dictionary<NetWrite, string>(RefEq.Instance);
        private readonly int _mainThread = System.Threading.Thread.CurrentThread.ManagedThreadId;
        private volatile string _mainFrame;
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
            string frame;
            lock (_sendGate)
            {
                if (_sendFrames.TryGetValue(write, out frame)) _sendFrames.Remove(write);
            }
            Record("out", buf, len, first?.guid ?? 0, conns?.Count ?? 0, first != null && RustRelay.IsFakeConnection(first), all, frame);
        }

        /// NetWrite.Send/SendImmediate prefix: the frame queuing `write`, for Out to write as sf/stt. An off-main
        /// send takes the main thread's last stamp or `MainFrame` refresh: the thread-pool senders (BasePlayer
        /// SendEntityUpdates, SendEntitySnapshots, OcclusionSendUpdates) spin in ThreadUtils.WaitForTasks before
        /// returning, so they finish inside the frame that started them.
        public void Stamp(NetWrite write)
        {
            var frame = Frame("sf", "stt");
            if (frame != null) _mainFrame = frame;
            else frame = _mainFrame;
            lock (_sendGate)
            {
                if (_sendFrames.Count >= MaxPendingSends) _sendFrames.Clear();
                _sendFrames[write] = frame;
            }
        }

        /// Main thread, before a pass that sends from worker threads: the frame they send in.
        public void MainFrame() => _mainFrame = Frame("sf", "stt") ?? _mainFrame;

        public void In(NetRead read)
        {
            var (buf, len) = read.GetBuffer();
            // ServerMgr.Update → Net.sv.Cycle calls ProcessRead on the main thread.
            Record("in", buf, len, read.connection?.guid ?? read.guid, 1, false, null, Frame("f", "tt"));
        }

        /// `,"<f>":frameCount,"<tt>":Time.time bits`; null off the main thread (Time.* throws there).
        private string Frame(string f, string tt) =>
            System.Threading.Thread.CurrentThread.ManagedThreadId != _mainThread ? null
                : ",\"" + f + "\":" + Time.frameCount.ToString(CultureInfo.InvariantCulture)
                  + ",\"" + tt + "\":" + ((uint)BitConverter.SingleToInt32Bits(Time.time)).ToString(CultureInfo.InvariantCulture);

        private sealed class RefEq : IEqualityComparer<NetWrite>
        {
            internal static readonly RefEq Instance = new RefEq();
            public bool Equals(NetWrite a, NetWrite b) => ReferenceEquals(a, b);
            public int GetHashCode(NetWrite w) => System.Runtime.CompilerServices.RuntimeHelpers.GetHashCode(w);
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

        /// `{"t","kind":"spawn","id","prefab","load"[,"pop"]}` per BaseNetworkable.Spawn (load = a save record;
        /// pop = its Spawnable.Population's FilenameStringId, absent when none).
        public void Spawn(ulong uid, uint prefab, bool load, uint pop)
        {
            var line = "{\"t\":" + Now() + ",\"kind\":\"spawn\",\"id\":" + uid + ",\"prefab\":" + prefab + ",\"load\":" + (load ? 1 : 0)
                + (pop != 0 ? ",\"pop\":" + pop : "") + "}";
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
