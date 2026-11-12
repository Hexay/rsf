using System;
using Rsf.Standin;

namespace UnityEngine
{
    public partial class Debug
    {
        public static void Log(object message) => Bridge.Log(1, message?.ToString() ?? "Null");
        public static void LogWarning(object message) => Bridge.Log(2, message?.ToString() ?? "Null");
        public static void LogError(object message) => Bridge.Log(3, message?.ToString() ?? "Null");
        public static void LogException(Exception exception) => Bridge.Log(3, exception?.ToString() ?? "Null");
    }
}

public partial class SaveRestore
{
    // TODO: the loaded save's creation time once persist/ reports it.
    public static DateTime SaveCreatedTime { get; set; } = DateTime.UtcNow;
}

public partial class BaseEntity
{
    public virtual bool IsNpc => false;
}
