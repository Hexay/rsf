using System.Collections.Generic;
using System.IO;
using System.Text;

namespace Rsf.Tap
{
    /// <summary>
    /// CarShapesTap's ram and sidecar lines (RSF_TAP_CAR_PX_VEL=1): Unity's live PhysX joints, as `  joint <kind> <object>
    /// <data words>` per fixed step of the vehicle. Build 26139947: UnityPlayer.so creates every Joint through one switch (Fixed,
    /// Revolute, Distance, D6); a joint object's vtable is GOT+0x10 (Revolute 0x222d980, D6 0x222d940) and its
    /// JointData pointer sits at +0x68 (stock 4.1.2 sizes: RevoluteJointData 0x90, D6JointData 0x1e0).
    /// </summary>
    internal static class RamJointTap
    {
        private static readonly (string kind, long got, int size)[] Kinds = { ("revolute", 0x222d980, 0x90), ("d6", 0x222d940, 0x1e0) };

        private static List<(string kind, long obj, int size)> _joints;

        /// Scanned once, at the first step: it stops the server for up to 16 s, so never in a recorded window.
        internal static void Write(TextWriter o, long playerBase)
        {
            if (_joints == null) _joints = Find(o, playerBase);
            foreach (var (kind, obj, size) in _joints)
            {
                Words(o, "joint " + kind + " " + obj.ToString("x"), Rsf.Truth.PxIds.P(obj + 0x68), size);
                // the joint object (mLocalPose at +0x28) and its NpConstraint (+0x60): flags and inverse mass scales
                Words(o, "jobj " + obj.ToString("x"), obj, 0x70);
                Words(o, "jcon " + obj.ToString("x"), Rsf.Truth.PxIds.P(obj + 0x60), 0xa0);
            }
        }

        private static void Words(TextWriter o, string label, long at, int n)
        {
            var b = Rsf.Truth.PxIds.Bytes(at, n);
            if (b == null) return;
            var sb = new StringBuilder(n * 3).Append("  ").Append(label);
            for (int i = 0; i < n; i += 4) sb.Append(' ').Append(System.BitConverter.ToUInt32(b, i).ToString("x8"));
            o.WriteLine(sb.ToString());
        }

        /// Every live joint object of a known kind: writable anonymous mappings scanned once for its vtable.
        private static List<(string, long, int)> Find(TextWriter o, long playerBase)
        {
            var found = new List<(string, long, int)>();
            var vts = new Dictionary<long, (string, int)>();
            foreach (var (kind, got, size) in Kinds) vts[Rsf.Truth.PxIds.P(playerBase + got) + 0x10] = (kind, size);
            foreach (var line in File.ReadAllLines("/proc/self/maps"))
            {
                var t = line.Split(new[] { ' ' }, System.StringSplitOptions.RemoveEmptyEntries);
                if (t.Length < 2 || t[1] != "rw-p" || (t.Length > 5 && t[5].StartsWith("/"))) continue;
                var r = t[0].Split('-');
                long lo = System.Convert.ToInt64(r[0], 16), hi = System.Convert.ToInt64(r[1], 16);
                if (hi - lo > (1L << 31)) continue;
                for (long at = lo; at < hi; at += 1 << 20)
                {
                    var n = (int)System.Math.Min(1 << 20, hi - at);
                    var b = Rsf.Truth.PxIds.Bytes(at, n);
                    if (b == null) continue;
                    for (int i = 0; i + 8 <= n; i += 8)
                        if (vts.TryGetValue(System.BitConverter.ToInt64(b, i), out var k)) found.Add((k.Item1, at + i, k.Item2));
                }
            }
            o.WriteLine("  joints " + found.Count);
            return found;
        }
    }
}
