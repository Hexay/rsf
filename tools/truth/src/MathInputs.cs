using System;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// Deterministic inputs for <see cref="MathOracle"/>: realistic aim values plus the edge cases
    /// (gimbal pitch, zero/parallel/tiny vectors, angles at 0/180/360, negative-dot pairs).
    /// </summary>
    internal sealed class MathInputs
    {
        private uint _s = 2463534242;

        private uint Next()
        {
            _s ^= _s << 13;
            _s ^= _s >> 17;
            _s ^= _s << 5;
            return _s;
        }

        public float U(float lo, float hi) => lo + (hi - lo) * (Next() >> 8) * (1f / 16777216f);
        public int I(int n) => (int)(Next() % (uint)n);
        private float Sign() => (Next() & 1) == 0 ? 1f : -1f;
        /// <summary>±10^[lo, hi).</summary>
        public float Pow10(float lo, float hi) => Sign() * (float)Math.Pow(10, U(lo, hi));

        private static readonly Vector3[] SpecialVecs =
        {
            Vector3.zero, Vector3.up, Vector3.down, Vector3.forward, Vector3.back, Vector3.right, Vector3.left,
            new Vector3(1e-6f, 0, 0), new Vector3(0, 1e-20f, 0), new Vector3(1e-40f, 0, 1e-40f), Vector3.one,
            new Vector3(-0f, 0, 1), new Vector3(0, 0.5f, -0.5f), new Vector3(0, 1, 1e-8f), new Vector3(1e-8f, -1, 0),
            new Vector3(9.99e-6f, 0, 0), new Vector3(1.001e-5f, 0, 0), new Vector3(0, 3, 0), new Vector3(1, 0, 1),
        };

        private static readonly Quaternion[] SpecialQuats =
        {
            Quaternion.identity, new Quaternion(0, 0, 0, -1), new Quaternion(1, 0, 0, 0), new Quaternion(0, 1, 0, 0),
            new Quaternion(0, 0, 1, 0), new Quaternion(0.5f, 0.5f, 0.5f, 0.5f), new Quaternion(-0.5f, 0.5f, -0.5f, 0.5f),
            new Quaternion(0, 0.70710677f, 0, 0.70710677f), new Quaternion(0.70710677f, 0, 0, 0.70710677f),
            new Quaternion(-0.70710677f, 0, 0, 0.70710677f), new Quaternion(0, 0, 0, 0), new Quaternion(1e-20f, 0, 0, 1e-20f),
            new Quaternion(0, 0, 0.70710677f, 0.70710677f), new Quaternion(0, 1, 0, 1e-7f),
        };

        public Vector3 Aim() => Quaternion.Euler(U(-40, 60), U(-181, 181), 0) * Vector3.forward;

        public Vector3 Dir() => new Vector3(U(-1, 1), U(-1, 1), U(-1, 1)).normalized;

        public Vector3 Vec(int i)
        {
            switch (i % 8)
            {
                case 0: return Dir() * (float)Math.Pow(10, U(-3, 3));
                case 1: return Aim();
                case 2: return Quaternion.Euler(U(-5, 5), U(-180, 180), U(-5, 5)) * Aim();
                case 3: return new Vector3(Pow10(-9, -1), Sign() * U(0.5f, 2), Pow10(-9, -1));
                case 4: return SpecialVecs[I(SpecialVecs.Length)];
                case 5: return new Vector3(I(5) - 2, I(5) - 2, I(5) - 2);
                case 6: return Dir() * (float)Math.Pow(10, U(-8, -4));
                default: return Dir();
            }
        }

        /// <summary>An `up` for LookRotation: mostly world up or a small tilt of it.</summary>
        public Vector3 Up(int i, Vector3 forward)
        {
            switch (i % 6)
            {
                case 0: case 1: return Vector3.up;
                case 2: return Quaternion.Euler(U(-10, 10), U(-180, 180), U(-10, 10)) * Vector3.up;
                case 3: return forward * U(0.5f, 2);
                case 4: return Vec(I(8));
                default: return Dir();
            }
        }

        public Quaternion Quat(int i)
        {
            switch (i % 9)
            {
                case 0: return Unit();
                case 1: return Quaternion.Euler(U(-40, 60), U(-181, 181), 0);
                case 2: return Quaternion.Euler(Sign() * 90 + Pow10(-7, 0), U(0, 360), U(0, 360));
                case 3: return Quaternion.Euler(new[] { 90f, -90f, 270f }[I(3)], U(-360, 360), U(-360, 360));
                case 4:
                {
                    var q = Unit();
                    var k = U(0.9f, 1.1f);
                    return new Quaternion(q.x * k, q.y * k, q.z * k, q.w * k);
                }
                case 5: return SpecialQuats[I(SpecialQuats.Length)];
                case 6: return Quaternion.Euler(0, U(-360, 360), 0);
                case 7: return Quaternion.Euler(U(-5, 5), U(-360, 360), U(-5, 5)) * Quaternion.Euler(U(-40, 60), 0, 0);
                default: return Quaternion.Euler(U(-360, 360), U(-360, 360), U(-360, 360));
            }
        }

        public Quaternion Unit()
        {
            double x = U(-1, 1), y = U(-1, 1), z = U(-1, 1), w = U(-1, 1);
            var m = Math.Sqrt(x * x + y * y + z * z + w * w);
            return new Quaternion((float)(x / m), (float)(y / m), (float)(z / m), (float)(w / m));
        }

        /// <summary>A second quaternion relative to <paramref name="a"/>: near, opposite, equal or unrelated.</summary>
        public Quaternion Pair(int i, Quaternion a)
        {
            var small = Quaternion.Euler(Pow10(-6, 1), Pow10(-6, 1), Pow10(-6, 1));
            switch (i % 6)
            {
                case 0: return Quat(I(9));
                case 1: return a * small;
                case 2:
                {
                    var b = a * small;
                    return new Quaternion(-b.x, -b.y, -b.z, -b.w);
                }
                case 3: return I(2) == 0 ? a : new Quaternion(-a.x, -a.y, -a.z, -a.w);
                case 4: return a * Quaternion.Euler(0, U(-20, 20), 0);
                default: return a * Quaternion.Euler(U(-3, 3), 0, 0);
            }
        }

        /// <summary>Degrees: wide range, near the wrap points, exact multiples, aim ranges, extremes.</summary>
        public float Angle(int i)
        {
            switch (i % 6)
            {
                case 0: return U(-720, 720);
                case 1: return new[] { 0f, 180f, 360f, -180f, -360f, 540f, 90f, -90f }[I(8)] + Pow10(-8, -1);
                case 2: return new[] { 0f, -0f, 90f, 180f, 270f, 360f, -180f, 720f, 1e-40f, 359.99997f }[I(10)];
                case 3: return I(2) == 0 ? U(-40, 60) : U(-181, 181);
                case 4: return Pow10(4, 7);
                default: return U(0, 360);
            }
        }

        /// <summary>A Lerp/Slerp `t`: mostly [0, 1], the ends, out of range, and `Mathx.Lerp`'s 2^(−50·dt).</summary>
        public float T(int i)
        {
            switch (i % 6)
            {
                case 0: case 1: return U(0, 1);
                case 2: return new[] { 0f, 1f, -0.5f, 1.5f, 0.5f, 1e-30f }[I(6)];
                case 3: return (float)Math.Pow(2, -50 * U(0.01f, 0.03f));
                case 4: return 1f - (float)Math.Pow(2, -U(10, 24));
                default: return (float)Math.Pow(2, -U(10, 40));
            }
        }
    }
}
