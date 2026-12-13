using System.Collections.Concurrent;
using UnityEngine;

namespace UiNative;

/// What LeanTween needs of the native side: the frame clock, AnimationCurve, the `~LeanTween` object's flags.
/// OUR model (docs/client/UI-PORT.md § Native model).
public static unsafe partial class Icalls
{
    public static float UnityEngine_Time__get_deltaTime() => World.DeltaTime;

    public static int UnityEngine_Time__get_frameCount() => World.FrameCount;

    public static void UnityEngine_GameObject__set_isStatic_Injected(IntPtr self, bool value) { }

    public static void UnityEngine_Object__DontDestroyOnLoad_Injected(IntPtr self) { }

    public static IntPtr UnityEngine_AnimationCurve__Internal_Create_Injected__raw(IntPtr keys)
    {
        Keyframe* begin = *(Keyframe**)keys;
        int length = *(int*)(keys + IntPtr.Size);
        var copy = new Keyframe[begin is null ? 0 : length];
        for (int i = 0; i < copy.Length; i++) copy[i] = begin[i];
        var id = (IntPtr)Interlocked.Increment(ref Curves.Next);
        Curves.Keys[id] = copy;
        return id;
    }

    /// Runs on the finalizer thread.
    public static void UnityEngine_AnimationCurve__Internal_Destroy(IntPtr self) => Curves.Keys.TryRemove(self, out _);

    public static float UnityEngine_AnimationCurve__Evaluate_Injected(IntPtr self, float time) => Curves.Evaluate(Curves.Keys[self], time);

    public static int UnityEngine_AnimationCurve__get_length_Injected(IntPtr self) => Curves.Keys[self].Length;
}

/// <summary>
/// AnimationCurve.Evaluate for keys in time order, clamped outside them, no weighted tangents: mirrors
/// crates/rsf-farm/src/curve.rs operation for operation (that one is judged against the server's native player).
/// </summary>
public static class Curves
{
    internal static readonly ConcurrentDictionary<IntPtr, Keyframe[]> Keys = new();
    internal static long Next;

    public static float Evaluate(Keyframe[] keys, float t)
    {
        if (keys.Length == 0) return 0f;
        if (t <= keys[0].time) return keys[0].value;
        if (t >= keys[^1].time) return keys[^1].value;
        int n = 0;
        while (n < keys.Length && keys[n].time <= t) n++;
        Keyframe a = keys[Math.Max(n - 1, 0)], b = keys[Math.Min(n, keys.Length - 1)];
        float s = t - a.time;
        float m1 = a.outTangent, m2 = b.inTangent;
        if (m1 == float.PositiveInfinity || m2 == float.PositiveInfinity) return ((0f * s + 0f) * s + 0f) * s + a.value;
        float dx = b.time - a.time;
        dx = 0.0001f > dx ? 0.0001f : dx;
        float dy = b.value - a.value;
        float inv = 1f / dx;
        float inv2 = inv * inv;
        float d1 = m1 * dx, d2 = dx * m2;
        float c0 = (d1 + d2 - dy - dy) * inv2 * inv, c1 = (dy + dy + dy - d1 - d1 - d2) * inv2;
        return ((c0 * s + c1) * s + m1) * s + a.value;
    }
}
