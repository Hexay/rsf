using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Text;
using System.Threading;

namespace Rsf.Tap
{
    /// <summary>probe.jsonl's writer side of <see cref="ProbeTap"/>: size limit, raw records, summary.</summary>
    internal static partial class ProbeTap
    {
        /// `RSF_PROBE_MAX_MB` (default 1024): one window's bytes, from boot or the last `rsf.probes`
        /// re-arm (vector probes with big graphs over a long scenario need more).
        private static readonly long WindowMaxBytes = Mb("RSF_PROBE_MAX_MB", 1024);

        /// `RSF_PROBE_HARD_MB` (default 8192, at least the window cap): probe.jsonl's size over the
        /// whole process, whatever the re-arms (disk safety).
        private static readonly long HardMaxBytes = Math.Max(WindowMaxBytes, Mb("RSF_PROBE_HARD_MB", 8192));

        private static long _windowBytes;

        /// `RSF_PROBE_FROM=start`: probes stay patched from boot but record nothing until det mode's
        /// start frame (<see cref="Release"/>), so a scenario's run skips the boot's records.
        private static bool _held = Environment.GetEnvironmentVariable("RSF_PROBE_FROM") == "start";

        public static void Release() => _held = false;

        /// `RSF_PROBE_TO=<det frame>`: probes record nothing after that frame (a window ending at a divergence).
        private static readonly int To = int.TryParse(Environment.GetEnvironmentVariable("RSF_PROBE_TO"), out var to) ? to : int.MaxValue;

        /// DetMode's postfix in frame `f` (0 = the start frame): past `RSF_PROBE_TO`, hold again, so frames up to it are whole.
        public static void AtFrame(int f)
        {
            if (f > To) _held = true;
        }

        private static long Mb(string env, long fallback) =>
            (long.TryParse(Environment.GetEnvironmentVariable(env), out var mb) && mb > 0 ? mb : fallback) << 20;

        private static void Write(StringBuilder sb)
        {
            lock (Gate)
            {
                if (_out != null && _windowBytes + sb.Length <= WindowMaxBytes && _bytes + sb.Length <= HardMaxBytes)
                {
                    _bytes += sb.Length;
                    _windowBytes += sb.Length;
                    _out.Write(sb.ToString());
                    _records++;
                }
                else _dropped++;
            }
        }

        private static long _failed;
        private static readonly HashSet<string> FailedFns = new HashSet<string>();
        /// tools/tap.Tests runs outside the engine, where Debug throws.
        internal static Action<string> Warn = UnityEngine.Debug.LogWarning;

        /// The tap threw while recording `fn`: counted, its stack logged once per fn and side (docs/net/PROBES.md § Caps).
        private static void Fail(string fn, string side, Exception ex)
        {
            _failed++;
            if (FailedFns.Add(fn + " " + side)) Warn($"[rsf-tap] probe record failed at {side}: {fn}: {ex}");
        }

        /// A re-arm opens a new window: its records count against a fresh `RSF_PROBE_MAX_MB`.
        private static void NewWindow()
        {
            lock (Gate) _windowBytes = 0;
        }

        private static string _map;

        /// A vector record's `map` key; empty while the server has no world yet.
        private static string MapKey()
        {
            if (_map != null) return _map;
            if (World.Size == 0) return "";
            var sb = new StringBuilder(",\"map\":{\"size\":").Append(World.Size).Append(",\"seed\":").Append(World.Seed).Append(",\"level\":");
            ProbeValue.Str(sb, World.Name);
            return _map = sb.Append('}').ToString();
        }

        /// A record built outside the generic probes (NavTap); `v` writes the object's members.
        public static void Raw(string fn, Action<StringBuilder> v)
        {
            if (_held || _out == null || Thread.CurrentThread.ManagedThreadId != _mainThread) return;
            var sb = new StringBuilder(256);
            sb.Append("{\"t\":").Append(TapWriter.Format(TapWriter.Seconds())).Append(",\"seq\":").Append(_seq++).Append(",\"fn\":");
            ProbeValue.Str(sb, fn);
            sb.Append(",\"depth\":").Append(_depth).Append(",\"enc\":").Append(ProbeValue.Encoding).Append(",\"ent\":null,\"user\":null,\"v\":{");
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
            // `maxed` only past a `max`, so captures without one keep their bytes
            var maxed = _maxed > 0 ? $",\"maxed\":{_maxed}" : "";
            var failed = _failed > 0 ? $",\"failed\":{_failed}" : "";
            return $"{{\"records\":{_records},\"dropped\":{_dropped},\"capped\":{_capped}{maxed}{failed},\"bytes\":{_bytes},\"window_bytes\":{_windowBytes},\"ms\":{ms.ToString("F1", CultureInfo.InvariantCulture)},\"enc\":{ProbeValue.Encoding},\"unrecorded\":{Unrecorded.Summary()}}}";
        }
    }
}
