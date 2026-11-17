using System;
using System.Globalization;

namespace UnityEngine
{
    /// Layer names from Rust.Layer; Unity's spelling uses spaces where the enum has `_` (both accepted).
    public partial struct LayerMask
    {
        public static implicit operator int(LayerMask mask) => mask.m_Mask;
        public static implicit operator LayerMask(int intVal) => new() { m_Mask = intVal };
        public int value { get => m_Mask; set => m_Mask = value; }

        public static string LayerToName(int layer) =>
            Enum.IsDefined(typeof(Rust.Layer), layer) ? ((Rust.Layer)layer).ToString().Replace('_', ' ') : "";

        public static int NameToLayer(string layerName) =>
            Enum.TryParse<Rust.Layer>(layerName?.Replace(' ', '_'), false, out var l) ? (int)l : -1;

        public static int GetMask(params string[] layerNames)
        {
            int mask = 0;
            foreach (var n in layerNames)
                if (NameToLayer(n) is var l and >= 0) mask |= 1 << l;
            return mask;
        }
    }

    public partial struct Vector2
    {
        public Vector2(float x, float y) { this.x = x; this.y = y; }
        [Newtonsoft.Json.JsonIgnore] public float sqrMagnitude => x * x + y * y;
        [Newtonsoft.Json.JsonIgnore] public float magnitude => (float)Math.Sqrt(sqrMagnitude);
        [Newtonsoft.Json.JsonIgnore] public Vector2 normalized => magnitude > 1e-5f ? this / magnitude : zero;
        public static Vector2 zero => new(0f, 0f);
        public static Vector2 one => new(1f, 1f);
        public static float Distance(Vector2 a, Vector2 b) => (a - b).magnitude;
        public static Vector2 operator +(Vector2 a, Vector2 b) => new(a.x + b.x, a.y + b.y);
        public static Vector2 operator -(Vector2 a, Vector2 b) => new(a.x - b.x, a.y - b.y);
        public static Vector2 operator *(Vector2 a, float d) => new(a.x * d, a.y * d);
        public static Vector2 operator /(Vector2 a, float d) => new(a.x / d, a.y / d);
        public static implicit operator Vector2(Vector3 v) => new(v.x, v.y);
        public static implicit operator Vector3(Vector2 v) => new(v.x, v.y, 0f);
        public override string ToString() => string.Format(CultureInfo.InvariantCulture, "({0:F2}, {1:F2})", x, y);
    }

    public partial struct Bounds
    {
        public Bounds(Vector3 center, Vector3 size) { m_Center = center; m_Extents = size * 0.5f; }
        public Bounds(in Vector3 center, in Vector3 size) : this((Vector3)center, (Vector3)size) { }
        public Vector3 center { get => m_Center; set => m_Center = value; }
        public Vector3 extents { get => m_Extents; set => m_Extents = value; }
        public Vector3 size { get => m_Extents * 2f; set => m_Extents = value * 0.5f; }
        public Vector3 min { get => m_Center - m_Extents; set => SetMinMax(value, max); }
        public Vector3 max { get => m_Center + m_Extents; set => SetMinMax(min, value); }

        public void SetMinMax(Vector3 min, Vector3 max)
        {
            m_Extents = (max - min) * 0.5f;
            m_Center = min + m_Extents;
        }

        public bool Contains(Vector3 point)
        {
            Vector3 lo = min, hi = max;
            return point.x >= lo.x && point.x <= hi.x && point.y >= lo.y && point.y <= hi.y && point.z >= lo.z && point.z <= hi.z;
        }
    }

    /// The server's `RustDedicated_Data`, next to Oxide's root (`+rsf.plugins`) as in a vanilla install.
    public partial class Application
    {
        public static string dataPath =>
            System.IO.Path.Combine(System.IO.Path.GetDirectoryName(Environment.GetEnvironmentVariable("RSF_OXIDE_DIR")?.TrimEnd('/')) ?? ".", "RustDedicated_Data");
        public static bool isEditor => false;
        public static bool isBatchMode => true;
    }

    public static partial class StringExtensions
    {
        /// "(x, y, z)" or "x,y,z" → Vector3; Vector3.zero when unparsable, as vanilla.
        public static Vector3 ToVector3(this string str)
        {
            var p = (str ?? "").Trim('(', ')', ' ').Split(',');
            if (p.Length != 3) return Vector3.zero;
            static float F(string s) => float.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out var f) ? f : 0f;
            return new Vector3(F(p[0]), F(p[1]), F(p[2]));
        }
    }
}

public partial class BasePlayer
{
    public static BasePlayer FindByID(ulong userID)
    {
        foreach (var p in activePlayerList) if (p.userID == userID) return p;
        return null;
    }

    public static BasePlayer Find(string strNameOrIDOrIP) => Find(strNameOrIDOrIP, activePlayerList);
    public static BasePlayer FindAwakeOrSleeping(string strNameOrIDOrIP) =>
        Find(strNameOrIDOrIP, activePlayerList) ?? Find(strNameOrIDOrIP, sleepingPlayerList);

    static BasePlayer Find(string s, ListHashSet<BasePlayer> list)
    {
        foreach (var p in list)
            if (p.UserIDString == s || p.displayName == s || p.Connection?.ipaddress?.StartsWith(s + ":") == true) return p;
        return null;
    }

    /// `playerFlags` mirror the server's (Entities.Refresh); a player without an entity yet sleeps until connected.
    public bool HasPlayerFlag(PlayerFlags f) =>
        (playerFlags & f) == f || f == PlayerFlags.Sleeping && !rsfConnected || f == PlayerFlags.IsAdmin && IsAdmin;

    // Flag changes reach the server through write-back (RsfHost/WriteBack.cs).
    public void SetPlayerFlag(PlayerFlags f, bool b) => playerFlags = b ? playerFlags | f : playerFlags & ~f;

    public void Command(string strCommand) => SendConsoleCommand(strCommand);

    // Modifiers (teas) are not mirrored: their Max_Health share is 0.
    public override float MaxHealth() => maxHealthOverride > 0f ? maxHealthOverride : _maxHealth;
    public void Command(string strCommand, object arg0) => SendConsoleCommand(strCommand, arg0);
    public void Command(string strCommand, object arg0, object arg1) => SendConsoleCommand(strCommand, arg0, arg1);
    public void Command(string strCommand, object arg0, object arg1, object arg2) => SendConsoleCommand(strCommand, arg0, arg1, arg2);
    public void Command(string strCommand, object arg0, object arg1, object arg2, object arg3) => SendConsoleCommand(strCommand, arg0, arg1, arg2, arg3);
    public void Command(string strCommand, params object[] arguments) => SendConsoleCommand(strCommand, arguments);
}

public partial class BaseNetworkable
{
    // Write-back already sends a changed position, flags and health after the managed call.
    public void SendNetworkUpdate(BasePlayer.NetworkQueue queue = (BasePlayer.NetworkQueue)0) { }
    public void SendNetworkUpdateImmediate() { }
    public void SendNetworkUpdate_Position() { }
    // Proxies have no native TransformHandle: their Transform holds the mirrored pose.
    public virtual UnityEngine.Vector3 GetNetworkPosition() => transform.localPosition;
    public virtual UnityEngine.Quaternion GetNetworkRotation() => transform.localRotation;
}

public partial class BaseEntity
{
    public void SetFlagLocal(Flags f, bool b, bool recursive = false) => flags = b ? flags | f : flags & ~f;
}
