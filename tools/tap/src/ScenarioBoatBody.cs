using System;
using System.Globalization;
using System.Text;
using HarmonyLib;
using Rsf.Truth;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.dumpboatbody` logs each live tagged PlayerBoat's Rigidbody, f32 bits as hex:
    /// `[rsf-tap] pbody <tag> f <frame> t <fixedTime> b2w <q p> inv <inverse inertia, inverse mass> cm <q p> v <linear>
    /// w <angular> damp <linear angular> sub <submergedFraction> n <shapes>`, once the shape count changed one
    /// `pbody-shape <i> <owner net id> <PxShapes.Record words>` per shape in getShapes order, and once each
    /// `pbody-offsets <BuoyancyPoint.randomOffset…>` and `pbody-drag <DragByAngle table…>`.
    /// </summary>
    internal static class ScenarioBoatBody
    {
        private static int _shapes = -1;
        private static bool _offsets, _drag;

        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("dumpboatbody", "", Dump));
        }

        private static string B(float f) => ((uint)BitConverter.SingleToInt32Bits(f)).ToString("x8");

        private static string B(Vector3 v) => $"{B(v.x)} {B(v.y)} {B(v.z)}";

        private static void Words(StringBuilder sb, string tag, long at, int n)
        {
            sb.Append(' ').Append(tag);
            for (int i = 0; i < n; i++) sb.Append(' ').Append(((uint)PxIds.U(at + 4 * i)).ToString("x8"));
        }

        private static void Dump(ConsoleSystem.Arg arg)
        {
            foreach (var kv in Scenario.Tags)
            {
                if (!(kv.Value is PlayerBoat b) || b.IsDestroyed) continue;
                var rb = b.GetComponent<Rigidbody>();
                var actor = PxIds.Actor(rb);
                if (actor == 0) continue;
                var shapes = PxShapes.List(actor);
                var sb = new StringBuilder("[rsf-tap] pbody ").Append(kv.Key).Append(" f ").Append(Time.frameCount.ToString(CultureInfo.InvariantCulture)).Append(" t ").Append(B(Time.fixedTime));
                Words(sb, "b2w", actor + 0x140, 7);
                Words(sb, "inv", actor + 0x100, 4);
                Words(sb, "cm", actor + 0xb0, 7);
                sb.Append(" v ").Append(B(rb.linearVelocity)).Append(" w ").Append(B(rb.angularVelocity));
                sb.Append(" damp ").Append(B(rb.linearDamping)).Append(' ').Append(B(rb.angularDamping));
                sb.Append(" sub ").Append(B(b.buoyancy.submergedFraction)).Append(" n ").Append(shapes.Length);
                Debug.Log(sb.ToString());
                if (shapes.Length != _shapes) Shapes(rb, actor, shapes);
                _shapes = shapes.Length;
                Tables(b);
            }
        }

        private static void Shapes(Rigidbody rb, long actor, long[] shapes)
        {
            var owners = PxShapes.Owners(rb, actor);
            for (int i = 0; i < shapes.Length; i++)
            {
                var o = (float[])owners[i];
                var uid = o.Length == 0 ? 0 : (uint)BitConverter.SingleToInt32Bits(o[0]);
                var words = Array.ConvertAll(PxShapes.Record(shapes[i]), B);
                Debug.Log($"[rsf-tap] pbody-shape {i} {uid} {string.Join(" ", words)}");
            }
        }

        private static void Tables(PlayerBoat b)
        {
            if (!_offsets)
            {
                _offsets = true;
                var o = Array.ConvertAll(b.buoyancy.points, p => B((float)AccessTools.Field(typeof(BuoyancyPoint), "randomOffset").GetValue(p)));
                Debug.Log("[rsf-tap] pbody-offsets " + string.Join(" ", o));
            }
            var drag = AccessTools.Field(typeof(PlayerBoat), "dragByAngle")?.GetValue(b);
            if (_drag || drag == null || !(AccessTools.Field(drag.GetType(), "dragByDirectionOfTravel")?.GetValue(drag) is float[] t)) return;
            _drag = true;
            Debug.Log("[rsf-tap] pbody-drag " + string.Join(" ", Array.ConvertAll(t, B)));
        }
    }
}
