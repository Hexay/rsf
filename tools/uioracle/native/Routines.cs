using System.Collections;
using UnityEngine;

namespace UiNative;

/// <summary>Coroutines parked on `yield return null`, stepped once a frame in the order started. OUR model (UI-PORT.md § Native model).</summary>
internal static class Routines
{
    static readonly List<(NComponent Owner, IEnumerator Routine)> Parked = new();
    static readonly HashSet<IEnumerator> Stopped = new(ReferenceEqualityComparer.Instance);

    internal static void Clear()
    {
        Parked.Clear();
        Stopped.Clear();
    }

    internal static void DropOwnedBy(NGameObject g) => Parked.RemoveAll(r => r.Owner.Go == g);

    /// Runs to the first yield at once, as StartCoroutine does.
    internal static Coroutine Start(NComponent owner, IEnumerator routine)
    {
        if (Step(routine)) Parked.Add((owner, routine));
        var handle = (Coroutine)System.Runtime.CompilerServices.RuntimeHelpers.GetUninitializedObject(typeof(Coroutine));
        GC.SuppressFinalize(handle);
        return handle;
    }

    /// Also reaches a routine the running frame has not stepped yet.
    internal static void Stop(IEnumerator routine)
    {
        Parked.RemoveAll(r => ReferenceEquals(r.Routine, routine));
        Stopped.Add(routine);
    }

    static bool Step(IEnumerator routine)
    {
        if (!routine.MoveNext()) return false;
        if (routine.Current is not null) throw new NotSupportedException("coroutine yields " + routine.Current.GetType().Name + ": only `yield return null` is modelled");
        return true;
    }

    internal static void StepAll()
    {
        var routines = Parked.ToArray();
        Parked.Clear();
        Stopped.Clear();
        foreach (var r in routines)
        {
            if (Stopped.Contains(r.Routine)) continue;
            try
            {
                if (Step(r.Routine)) Parked.Add(r);
            }
            catch (Exception e) when (e is not NotSupportedException)
            {
                World.Log.Add("coroutine: " + e.GetType().Name);
            }
        }
    }
}
