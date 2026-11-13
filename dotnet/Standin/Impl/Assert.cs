using System.Diagnostics;

namespace UnityEngine.Assertions
{
    // [Conditional("UNITY_ASSERTIONS")] as vanilla: plugin builds do not define it, so Roslyn drops the calls.
    public static partial class Assert
    {
        [Conditional("UNITY_ASSERTIONS")] public static void IsTrue(bool condition) { }
        [Conditional("UNITY_ASSERTIONS")] public static void IsTrue(bool condition, string message) { }
        [Conditional("UNITY_ASSERTIONS")] public static void IsFalse(bool condition) { }
        [Conditional("UNITY_ASSERTIONS")] public static void IsFalse(bool condition, string message) { }
        [Conditional("UNITY_ASSERTIONS")] public static void IsNull<T>(T value, string message) where T : class { }
        [Conditional("UNITY_ASSERTIONS")] public static void IsNull(Object value, string message) { }
        [Conditional("UNITY_ASSERTIONS")] public static void IsNotNull<T>(T value, string message) where T : class { }
        [Conditional("UNITY_ASSERTIONS")] public static void IsNotNull(Object value, string message) { }
    }
}
