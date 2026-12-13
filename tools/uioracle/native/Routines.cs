using System.Collections;
using UnityEngine;

namespace UiNative;

/// <summary>Coroutines parked on `yield return null` (stepped once a frame in the order started) or on WaitForEndOfFrame. OUR model (UI-PORT.md § Native model).</summary>
internal static class Routines
{
    static readonly List<(NComponent Owner, IEnumerator Routine)> Parked = new();
    static readonly HashSet<IEnumerator> Stopped = new(ReferenceEqualityComparer.Instance);

    internal static void Clear()
    {
        Parked.Clear();
        EndOfFrame.Clear();
        Stopped.Clear();
        Handles.Clear();
    }

    internal static void DropOwnedBy(NGameObject g)
    {
        Parked.RemoveAll(r => r.Owner.Go == g);
        EndOfFrame.RemoveAll(r => r.Owner.Go == g);
    }

    /// Runs to the first yield at once, as StartCoroutine does.
    internal static Coroutine Start(NComponent owner, IEnumerator routine)
    {
        Step(routine)?.Add((owner, routine));
        var handle = (Coroutine)System.Runtime.CompilerServices.RuntimeHelpers.GetUninitializedObject(typeof(Coroutine));
        GC.SuppressFinalize(handle);
        Handles[++_handles] = routine;
        HandlePtr.SetValue(handle, (IntPtr)_handles);
        return handle;
    }

    static readonly System.Reflection.FieldInfo HandlePtr = typeof(Coroutine).GetField("m_Ptr", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
    static readonly Dictionary<long, IEnumerator> Handles = new();
    static long _handles;

    /// `StopCoroutine(Coroutine)`: the handle's m_Ptr names the routine.
    internal static void Stop(IntPtr handle)
    {
        if (Handles.TryGetValue((long)handle, out var routine)) Stop(routine);
    }

    /// Also reaches a routine the running frame has not stepped yet.
    internal static void Stop(IEnumerator routine)
    {
        Parked.RemoveAll(r => ReferenceEquals(r.Routine, routine));
        EndOfFrame.RemoveAll(r => ReferenceEquals(r.Routine, routine));
        Stopped.Add(routine);
    }

    /// Routines that yielded WaitForEndOfFrame: stepped after the frame's canvas update, in the order started.
    static readonly List<(NComponent Owner, IEnumerator Routine)> EndOfFrame = new();

    static List<(NComponent Owner, IEnumerator Routine)>? Step(IEnumerator routine)
    {
        if (!routine.MoveNext()) return null;
        if (routine.Current is WaitForEndOfFrame) return EndOfFrame;
        if (routine.Current is not null) throw new NotSupportedException("coroutine yields " + routine.Current.GetType().Name + ": only `yield return null` and WaitForEndOfFrame are modelled");
        return Parked;
    }

    internal static void StepAll() => StepList(Parked);

    internal static void StepEndOfFrame() => StepList(EndOfFrame);

    static void StepList(List<(NComponent Owner, IEnumerator Routine)> list)
    {
        var routines = list.ToArray();
        list.Clear();
        Stopped.Clear();
        foreach (var r in routines)
        {
            if (Stopped.Contains(r.Routine)) continue;
            try
            {
                Step(r.Routine)?.Add(r);
            }
            catch (Exception e) when (e is not NotSupportedException)
            {
                World.Log.Add("coroutine: " + e.GetType().Name);
            }
        }
    }
}
