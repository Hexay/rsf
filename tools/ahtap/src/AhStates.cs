using System.Reflection;
using System.Text;
using Unity.Collections;
using UnityEngine;

namespace Rsf.AhTap
{
    /// <summary>The per-player AntiHack state arrays (AntiHack.cs:101-151) and the convar table.</summary>
    internal static class AhStates
    {
        public sealed class Snapshot
        {
            public float[] Ps;
            public float[] Nc;
            public float[] Sp;
            public float[] Fl;
            /// The tick path before ValidateMoves: a flyhack rewind's MovePosition resets it.
            public Vector3[] Pts;
            /// `[IsSwimming, IsOnLadder, WaterFactor]` as ValidateMoves read them.
            public float[] Vs;
        }

        public static Vector3[] Path(int i)
        {
            var c = BasePlayer.PlayerStates.TickCache.ReadOnly;
            var pts = new Vector3[SegmentCount(c, i) + 1];
            for (var s = 0; s < pts.Length; s++) pts[s] = SegmentPoint(c, i, s);
            return pts;
        }

        public static Snapshot Take(int i)
        {
            var ps = AntiHack.PlayerStates[i];
            var nc = AntiHack.PlayerNoclipStates[i];
            var sp = AntiHack.PlayerSpeedhackStates[i];
            var fl = AntiHack.PlayerFlyhackStates[i];
            return new Snapshot
            {
                Ps = new[] { ps.ViolationLevel, ps.LastViolationTime, ps.LastMovementViolationTime, ps.LastAdminCheatTime, ps.TickDistancePausetime, ps.UnparentTime, (float)(int)ps.LastViolationType },
                Nc = new[] { nc.VehiclePauseTime, nc.ForceCastTime },
                Sp = new[] { sp.PauseTime, sp.ExtraSpeedTime, sp.Distance, sp.ExtraSpeed },
                Fl = new[] { fl.LastGroundedPosition.x, fl.LastGroundedPosition.y, fl.LastGroundedPosition.z, fl.PauseTime, fl.VerticalDistance, fl.HorizontalDistance, fl.LastInAirTime, fl.IsInAir ? 1f : 0f, fl.IsOnPlayer ? 1f : 0f },
            };
        }

        public static void Write(AhWriter w, string prefix, Snapshot s)
        {
            w.Floats(prefix + "ps", s.Ps).Floats(prefix + "nc", s.Nc).Floats(prefix + "sp", s.Sp).Floats(prefix + "fl", s.Fl);
        }

        /// Every ConVar.AntiHack and ConVar.Player static field as name → value text.
        public static string ConvarsJson()
        {
            var sb = new StringBuilder("{");
            var first = true;
            foreach (var type in new[] { typeof(ConVar.AntiHack), typeof(ConVar.Player) })
            {
                foreach (var f in type.GetFields(BindingFlags.Public | BindingFlags.Static))
                {
                    if (f.IsLiteral) continue;
                    var v = f.GetValue(null);
                    var text = v is float fv ? fv.ToString("R", System.Globalization.CultureInfo.InvariantCulture) : v?.ToString() ?? "";
                    if (v is bool bv) text = bv ? "true" : "false";
                    if (!first) sb.Append(',');
                    first = false;
                    sb.Append('"').Append(type.Name.ToLowerInvariant()).Append('.').Append(f.Name).Append("\":\"").Append(text).Append('"');
                }
            }
            sb.Append(",\"player.tickrate_cl\":\"").Append(ConVar.Player.tickrate_cl).Append('"');
            sb.Append(",\"fps.target\":\"").Append(Application.targetFrameRate).Append('"');
            return sb.Append('}').ToString();
        }

        public static Vector3 SegmentPoint(TickInterpolatorCache.ReadOnlyState c, int player, int i) =>
            c.Segments[player * c.BufferSize + i].point;

        public static int SegmentCount(TickInterpolatorCache.ReadOnlyState c, int player) => c.Infos[player].Count;

        public static float Get(NativeArray<float> a, int i) => a.IsCreated && i < a.Length ? a[i] : 0f;
    }
}
