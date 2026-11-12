using System;
using System.Globalization;

namespace UnityEngine
{
    /// Unity's Vector3 semantics (float math, kEpsilon equality); each `in` overload forwards to the
    /// by-value one, as the game's assembly exposes both.
    public partial struct Vector3
    {
        public Vector3(float x, float y, float z) { this.x = x; this.y = y; this.z = z; }
        public Vector3(float x, float y) { this.x = x; this.y = y; z = 0f; }

        public float this[int index]
        {
            get => index switch { 0 => x, 1 => y, 2 => z, _ => throw new IndexOutOfRangeException("Invalid Vector3 index!") };
            set { switch (index) { case 0: x = value; break; case 1: y = value; break; case 2: z = value; break; default: throw new IndexOutOfRangeException("Invalid Vector3 index!"); } }
        }

        public static Vector3 zero => new(0f, 0f, 0f);
        public static Vector3 one => new(1f, 1f, 1f);
        public static Vector3 forward => new(0f, 0f, 1f);
        public static Vector3 back => new(0f, 0f, -1f);
        public static Vector3 up => new(0f, 1f, 0f);
        public static Vector3 down => new(0f, -1f, 0f);
        public static Vector3 left => new(-1f, 0f, 0f);
        public static Vector3 right => new(1f, 0f, 0f);
        public static Vector3 positiveInfinity => new(float.PositiveInfinity, float.PositiveInfinity, float.PositiveInfinity);
        public static Vector3 negativeInfinity => new(float.NegativeInfinity, float.NegativeInfinity, float.NegativeInfinity);

        // Plugin configs serialize vectors with Newtonsoft: only x, y, z (normalized would loop).
        [Newtonsoft.Json.JsonIgnore] public float sqrMagnitude => x * x + y * y + z * z;
        [Newtonsoft.Json.JsonIgnore] public float magnitude => (float)Math.Sqrt(sqrMagnitude);
        [Newtonsoft.Json.JsonIgnore] public Vector3 normalized => Normalize(this);

        public void Set(float newX, float newY, float newZ) { x = newX; y = newY; z = newZ; }
        public void Scale(Vector3 scale) { x *= scale.x; y *= scale.y; z *= scale.z; }
        public void Scale(in Vector3 scale) => Scale((Vector3)scale);
        public void Normalize() => this = Normalize(this);

        public static Vector3 Normalize(Vector3 value)
        {
            float m = Magnitude(value);
            return m > 1E-05f ? value / m : zero;
        }

        public static Vector3 Normalize(in Vector3 value) => Normalize((Vector3)value);
        public static float Magnitude(Vector3 vector) => vector.magnitude;
        public static float Magnitude(in Vector3 vector) => vector.magnitude;
        public static float SqrMagnitude(Vector3 vector) => vector.sqrMagnitude;
        public static float SqrMagnitude(in Vector3 vector) => vector.sqrMagnitude;
        public static float Dot(Vector3 lhs, Vector3 rhs) => lhs.x * rhs.x + lhs.y * rhs.y + lhs.z * rhs.z;
        public static float Dot(in Vector3 lhs, in Vector3 rhs) => Dot((Vector3)lhs, rhs);
        public static Vector3 Cross(Vector3 a, Vector3 b) => new(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x);
        public static Vector3 Cross(in Vector3 lhs, in Vector3 rhs) => Cross((Vector3)lhs, rhs);
        public static float Distance(Vector3 a, Vector3 b) => (a - b).magnitude;
        public static float Distance(in Vector3 a, in Vector3 b) => Distance((Vector3)a, b);
        public static Vector3 Scale(Vector3 a, Vector3 b) => new(a.x * b.x, a.y * b.y, a.z * b.z);
        public static Vector3 Scale(in Vector3 a, in Vector3 b) => Scale((Vector3)a, b);
        public static Vector3 Min(Vector3 a, Vector3 b) => new(Math.Min(a.x, b.x), Math.Min(a.y, b.y), Math.Min(a.z, b.z));
        public static Vector3 Min(in Vector3 lhs, in Vector3 rhs) => Min((Vector3)lhs, rhs);
        public static Vector3 Max(Vector3 a, Vector3 b) => new(Math.Max(a.x, b.x), Math.Max(a.y, b.y), Math.Max(a.z, b.z));
        public static Vector3 Max(in Vector3 lhs, in Vector3 rhs) => Max((Vector3)lhs, rhs);
        public static Vector3 Lerp(Vector3 a, Vector3 b, float t) => LerpUnclamped(a, b, Math.Clamp(t, 0f, 1f));
        public static Vector3 Lerp(in Vector3 a, in Vector3 b, float t) => Lerp((Vector3)a, b, t);
        public static Vector3 LerpUnclamped(Vector3 a, Vector3 b, float t) => new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t);
        public static Vector3 LerpUnclamped(in Vector3 a, in Vector3 b, float t) => LerpUnclamped((Vector3)a, b, t);

        public static Vector3 MoveTowards(Vector3 current, Vector3 target, float maxDistanceDelta)
        {
            var d = target - current;
            float sq = d.sqrMagnitude;
            if (sq == 0f || maxDistanceDelta >= 0f && sq <= maxDistanceDelta * maxDistanceDelta) return target;
            return current + d / (float)Math.Sqrt(sq) * maxDistanceDelta;
        }

        public static Vector3 MoveTowards(in Vector3 current, in Vector3 target, float maxDistanceDelta) => MoveTowards((Vector3)current, target, maxDistanceDelta);

        public static Vector3 ClampMagnitude(Vector3 vector, float maxLength)
        {
            float sq = vector.sqrMagnitude;
            return sq > maxLength * maxLength ? vector / (float)Math.Sqrt(sq) * maxLength : vector;
        }

        public static Vector3 ClampMagnitude(in Vector3 vector, float maxLength) => ClampMagnitude((Vector3)vector, maxLength);

        public static Vector3 Project(Vector3 vector, Vector3 onNormal)
        {
            float sq = Dot(onNormal, onNormal);
            return sq < float.Epsilon ? zero : onNormal * Dot(vector, onNormal) / sq;
        }

        public static Vector3 Project(in Vector3 vector, in Vector3 onNormal) => Project((Vector3)vector, onNormal);
        public static Vector3 ProjectOnPlane(Vector3 vector, Vector3 planeNormal) => vector - Project(vector, planeNormal);
        public static Vector3 ProjectOnPlane(in Vector3 vector, in Vector3 planeNormal) => ProjectOnPlane((Vector3)vector, planeNormal);
        public static Vector3 Reflect(Vector3 inDirection, Vector3 inNormal) => -2f * Dot(inNormal, inDirection) * inNormal + inDirection;
        public static Vector3 Reflect(in Vector3 inDirection, in Vector3 inNormal) => Reflect((Vector3)inDirection, inNormal);

        public static float Angle(Vector3 from, Vector3 to)
        {
            float denom = (float)Math.Sqrt(from.sqrMagnitude * to.sqrMagnitude);
            return denom < 1E-15f ? 0f : (float)Math.Acos(Math.Clamp(Dot(from, to) / denom, -1f, 1f)) * 57.29578f;
        }

        public static float Angle(in Vector3 from, in Vector3 to) => Angle((Vector3)from, to);

        public static float SignedAngle(Vector3 from, Vector3 to, Vector3 axis) =>
            Angle(from, to) * Math.Sign(Dot(axis, Cross(from, to)));

        public static float SignedAngle(in Vector3 from, in Vector3 to, in Vector3 axis) => SignedAngle((Vector3)from, to, axis);

        public static Vector3 operator +(Vector3 a, Vector3 b) => new(a.x + b.x, a.y + b.y, a.z + b.z);
        public static Vector3 operator -(Vector3 a, Vector3 b) => new(a.x - b.x, a.y - b.y, a.z - b.z);
        public static Vector3 operator -(Vector3 a) => new(-a.x, -a.y, -a.z);
        public static Vector3 operator *(Vector3 a, float d) => new(a.x * d, a.y * d, a.z * d);
        public static Vector3 operator *(float d, Vector3 a) => new(a.x * d, a.y * d, a.z * d);
        public static Vector3 operator /(Vector3 a, float d) => new(a.x / d, a.y / d, a.z / d);
        public static bool operator ==(Vector3 lhs, Vector3 rhs) => (lhs - rhs).sqrMagnitude < 9.9999994E-11f;
        public static bool operator !=(Vector3 lhs, Vector3 rhs) => !(lhs == rhs);

        public override int GetHashCode() => x.GetHashCode() ^ y.GetHashCode() << 2 ^ z.GetHashCode() >> 2;
        public override bool Equals(object other) => other is Vector3 v && Equals(v);
        public bool Equals(Vector3 other) => x == other.x && y == other.y && z == other.z;
        public bool Equals(in Vector3 other) => Equals((Vector3)other);
        public override string ToString() => ToString(null, null);
        public string ToString(string format) => ToString(format, null);

        public string ToString(string format, IFormatProvider formatProvider)
        {
            format = string.IsNullOrEmpty(format) ? "F2" : format;
            formatProvider ??= CultureInfo.InvariantCulture.NumberFormat;
            return $"({x.ToString(format, formatProvider)}, {y.ToString(format, formatProvider)}, {z.ToString(format, formatProvider)})";
        }
    }
}
