using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// ` nx <slot> shape <words> core <words>`: a static Collider's live NpShape and its actor's
    /// StaticCore as raw f32/u32 words (hex), for fitting the shape pose and geometry offline
    /// (docs/physics/PHYSICS.md § Sphere sweeps). The NpShape is the pointer in the native Collider
    /// whose `mActor` (PxIds offset 20) passes PxIds.SimOf.
    /// </summary>
    internal static class PxShapes
    {
        private const int ShapeWords = 80, CoreWords = 24;
        private static int slot = -1;

        /// The NpShape the last Append wrote (0 if none).
        internal static long Last;

        private static long Actor(long shape)
        {
            var a = PxIds.P(shape + PxIds.O[20]);
            return a != 0 && PxIds.SimOf(a, true) != 0 ? a : 0;
        }

        /// A static Collider's NpShape, 0 if none is found.
        internal static long Shape(Collider c)
        {
            var n = PxIds.Native(c);
            if (n == 0 || PxIds.O.Length < 21) return 0;
            if (slot > 0 && Actor(PxIds.P(n + slot)) != 0) return PxIds.P(n + slot);
            for (int off = 8; off < 0x400; off += 8)
                if (Actor(PxIds.P(n + off)) != 0) { slot = off; return PxIds.P(n + off); }
            return 0;
        }

        internal static void Append(StringBuilder sb, Collider c)
        {
            var shape = Shape(c);
            Last = 0;
            if (shape == 0) { sb.Append(" nx -"); return; }
            Last = shape;
            sb.Append(" nx ").Append(slot).Append(" shape");
            Words(sb, shape, ShapeWords);
            sb.Append(" core");
            Words(sb, Actor(shape) + PxIds.O[1], CoreWords);
        }

        private static void Words(StringBuilder sb, long addr, int n)
        {
            for (int i = 0; i < n; i++) sb.Append(' ').Append(((uint)PxIds.U(addr + 4 * i)).ToString("x8"));
        }
    }
}
