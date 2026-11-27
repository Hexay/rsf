using System;
using System.Collections.Generic;
using System.IO;
using Facepunch;
using HarmonyLib;
using Network;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DET_INPUT=record: every packet the server processes from the start frame (post-decrypt,
    /// at BaseNetwork.ProcessRead) to det-input.bin as (frame, connection ordinal, length, bytes).
    /// RSF_DET_INPUT=replay:&lt;det-input.bin&gt;: the live client is only a connection holder: its
    /// new-connection packet is held to the recorded frame (the frame loop stalls if it is late),
    /// every other live packet is dropped, and the recorded packets are applied at their recorded
    /// frames on that connection. Two replays of one recording see the same input per frame
    /// (research/determinism-spike.md § Frame-locked input).
    /// </summary>
    internal static class InputLock
    {
        private struct Rec { public int Frame, Ord; public byte[] Bytes; }

        private static BinaryWriter _rec;
        private static List<Rec> _replay;
        private static int _next;
        private static bool _pass, _stalling;
        private static readonly Dictionary<ulong, int> Ords = new Dictionary<ulong, int>();
        private static readonly List<NetRead> HeldJoins = new List<NetRead>();
        private static readonly Dictionary<int, Connection> Conns = new Dictionary<int, Connection>();
        internal static int Applied, Dropped, StallFrames;

        public static void Arm(Harmony harmony, string dir)
        {
            var mode = Environment.GetEnvironmentVariable("RSF_DET_INPUT");
            if (string.IsNullOrEmpty(mode)) return;
            if (mode == "record") _rec = new BinaryWriter(File.Create(Path.Combine(dir, "det-input.bin")));
            else if (mode.StartsWith("replay:")) _replay = Load(mode.Substring(7));
            else return;
            var server = typeof(Facepunch.Network.Raknet.Server);
            harmony.Patch(AccessTools.Method(server, "ProcessRead"), prefix: new HarmonyMethod(typeof(InputLock), nameof(ReadPrefix)));
            if (_replay != null)
                harmony.Patch(AccessTools.Method(typeof(BaseNetwork), "Cycle"), postfix: new HarmonyMethod(typeof(InputLock), nameof(CyclePostfix)));
            Debug.Log($"[rsf-det] input lock: {mode} ({_replay?.Count ?? 0} records)");
        }

        private static List<Rec> Load(string path)
        {
            var list = new List<Rec>();
            using var r = new BinaryReader(File.OpenRead(path));
            while (r.BaseStream.Position < r.BaseStream.Length)
            {
                var rec = new Rec { Frame = r.ReadInt32(), Ord = r.ReadInt32() };
                rec.Bytes = r.ReadBytes(r.ReadInt32());
                list.Add(rec);
            }
            return list;
        }

        private static int Frame => DetClock.StartFrame < 0 ? -1 : Time.frameCount - DetClock.StartFrame;

        /// A live packet replay mode holds or drops (ReadPrefix): the tap's own ProcessRead prefix
        /// runs first and skips it, so the capture has only the input the server processes.
        public static bool Withheld => _replay != null && !_pass && Frame >= 0;

        private static bool ReadPrefix(NetRead read)
        {
            if (_pass || Frame < 0) return true;
            var (buf, len) = read.GetBuffer();
            if (_rec != null)
            {
                if (!Ords.TryGetValue(read.guid, out var ord)) Ords[read.guid] = ord = Ords.Count;
                _rec.Write(Frame); _rec.Write(ord); _rec.Write(len); _rec.Write(buf, 0, len);
                return true;
            }
            // RakNet's new-connection id (Server.HandleRaknetPacket)
            if (read.connection == null && len > 0 && buf[0] == 19) { HeldJoins.Add(read); return false; }
            Dropped++;
            read.RemoveReference();
            return false;
        }

        private static void CyclePostfix(BaseNetwork __instance)
        {
            if (_pass || _stalling || _replay == null || Frame < 0) return;
            var f = Frame;
            while (_next < _replay.Count && _replay[_next].Frame <= f)
            {
                var rec = _replay[_next];
                if (!Conns.ContainsKey(rec.Ord) && !Join(__instance, rec.Ord)) return;
                Apply(__instance, rec, Conns[rec.Ord]);
                _next++;
            }
        }

        /// The recorded join of connection ordinal ord: the next held live join, waited for when late.
        private static bool Join(BaseNetwork net, int ord)
        {
            var t0 = DateTime.UtcNow;
            var stalled = false;
            while (HeldJoins.Count == 0)
            {
                if ((DateTime.UtcNow - t0).TotalSeconds > 60) { Debug.LogWarning("[rsf-det] input lock: no live join"); return false; }
                stalled = true;
                System.Threading.Thread.Sleep(5);
                _stalling = true;
                try { net.Cycle(); }
                finally { _stalling = false; }
            }
            if (stalled) StallFrames++;
            var read = HeldJoins[0];
            HeldJoins.RemoveAt(0);
            var guid = read.guid;
            _pass = true;
            try { net.ProcessRead(read); }
            finally { _pass = false; }
            foreach (var c in ((Network.Server)net).connections)
                if (c.guid == guid) Conns[ord] = c;
            return Conns.ContainsKey(ord);
        }

        private static void Apply(BaseNetwork net, Rec rec, Connection conn)
        {
            // the recorded join itself was replaced by the live one
            if (rec.Bytes.Length > 0 && rec.Bytes[0] == 19) return;
            var read = Pool.Get<NetRead>();
            // NetRead.Start takes a Span, which netstandard can't name against the game's mscorlib
            read.connection = conn;
            read.guid = conn.guid;
            read.ipaddress = conn.ipaddress;
            ReadStream(read) = Pool.Get<BufferStream>().Initialize(rec.Bytes, rec.Bytes.Length);
            _pass = true;
            try { net.ProcessRead(read); Applied++; }
            finally { _pass = false; }
        }

        private static readonly AccessTools.FieldRef<NetRead, BufferStream> ReadStream = AccessTools.FieldRefAccess<NetRead, BufferStream>("stream");

        public static string Summary() => _replay == null ? "" : $",\"input\":{{\"applied\":{Applied},\"dropped\":{Dropped},\"stalls\":{StallFrames},\"left\":{_replay.Count - _next}}}";

        public static void Close()
        {
            _rec?.Dispose();
            _rec = null;
        }
    }
}
