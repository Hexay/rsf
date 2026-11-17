using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using Rsf.Standin;

namespace Rsf.Standin
{
    /// Unity's script lifecycle for components plugins add (their own MonoBehaviours): Awake/OnEnable on
    /// AddComponent, Start on the next frame, Update/FixedUpdate/LateUpdate every frame, OnDisable/OnDestroy on
    /// Destroy; plus Invoke timers and coroutines. RsfHost calls Tick once per server frame.
    public static class Behaviours
    {
        const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
        static readonly List<UnityEngine.Behaviour> live = new();
        static readonly List<UnityEngine.Behaviour> starting = new();
        static readonly List<Timer> timers = new();
        static readonly List<Routine> routines = new();

        sealed record Routine(UnityEngine.MonoBehaviour Owner, IEnumerator Steps)
        {
            public float ResumeAt;
        }

        public static float Now { get; private set; }

        sealed class Timer
        {
            public object Owner;
            public object Key;
            public Action Run;
            public float Due, Repeat;
        }

        public static void Message(object target, string method)
        {
            try { target.GetType().GetMethod(method, Any, null, Type.EmptyTypes, null)?.Invoke(target, null); }
            catch (TargetInvocationException e) { Bridge.Log(3, $"{target.GetType().Name}.{method}: {e.InnerException}"); }
        }

        public static void Added(UnityEngine.Component c)
        {
            if (c is not UnityEngine.Behaviour b || b.GetType().Assembly == typeof(Behaviours).Assembly) return;
            Message(b, "Awake");
            Message(b, "OnEnable");
            live.Add(b);
            starting.Add(b);
        }

        public static void Destroyed(UnityEngine.Object o)
        {
            if (o is UnityEngine.GameObject go) { foreach (var c in go.rsfComponents.ToList()) Destroyed(c); return; }
            if (o.rsfDestroyed) return;
            if (o is UnityEngine.Behaviour b && live.Remove(b))
            {
                Message(b, "OnDisable");
                Message(b, "OnDestroy");
            }
            o.rsfDestroyed = true;
            timers.RemoveAll(t => ReferenceEquals(t.Owner, o));
            routines.RemoveAll(r => ReferenceEquals(r.Owner, o));
        }

        public static void Schedule(object owner, object key, Action run, float delay, float repeat) =>
            timers.Add(new Timer { Owner = owner, Key = key, Run = run, Due = Now + delay, Repeat = repeat });

        public static void Cancel(object owner, object key) =>
            timers.RemoveAll(t => ReferenceEquals(t.Owner, owner) && (key == null || Equals(t.Key, key)));

        public static bool Pending(object owner, object key) =>
            timers.Any(t => ReferenceEquals(t.Owner, owner) && (key == null || Equals(t.Key, key)));

        public static void Start(UnityEngine.MonoBehaviour owner, IEnumerator routine) => routines.Add(new Routine(owner, routine));

        public static void Stop(UnityEngine.MonoBehaviour owner, IEnumerator routine) =>
            routines.RemoveAll(r => ReferenceEquals(r.Owner, owner) && (routine == null || ReferenceEquals(r.Steps, routine)));

        /// A custom yield whose keepWaiting throws (not implemented) stops waiting.
        static bool Waiting(object current)
        {
            try { return current is UnityEngine.CustomYieldInstruction { keepWaiting: true } or UnityEngine.AsyncOperation { isDone: false }; }
            catch (Exception) { return false; }
        }

        public static void Tick(float now)
        {
            Now = now;
            foreach (var b in starting.ToList()) Message(b, "Start");
            starting.Clear();
            foreach (var b in live.ToList())
            {
                if (b.rsfDestroyed || !b.enabled) continue;
                Message(b, "FixedUpdate");
                Message(b, "Update");
                Message(b, "LateUpdate");
            }
            foreach (var t in timers.Where(t => t.Due <= now).ToList())
            {
                if (t.Repeat > 0) t.Due = now + t.Repeat; else timers.Remove(t);
                try { t.Run(); } catch (Exception e) { Bridge.Log(3, "invoke: " + e); }
            }
            // A coroutine resumes on the next frame, after a WaitForSeconds' time or once a custom yield stops waiting.
            foreach (var r in routines.ToList())
            {
                if (r.ResumeAt > now || Waiting(r.Steps.Current)) continue;
                bool more;
                try { more = r.Steps.MoveNext(); } catch (Exception e) { Bridge.Log(3, "coroutine: " + e); more = false; }
                if (!more) routines.Remove(r);
                else if (r.Steps.Current is UnityEngine.WaitForSeconds w) r.ResumeAt = now + w.m_Seconds;
            }
        }
    }
}

namespace UnityEngine
{
    public partial class Behaviour
    {
        public Behaviour() : base(default(Chain)) { }
        public bool enabled { get; set; } = true;
        public bool isActiveAndEnabled => enabled && !rsfDestroyed && gameObject.activeInHierarchy;
    }

    public partial class MonoBehaviour
    {
        public MonoBehaviour() : base(default(Chain)) { }

        Action Named(string methodName) => () => Behaviours.Message(this, methodName);
        public void Invoke(string methodName, float time) => Behaviours.Schedule(this, methodName, Named(methodName), time, 0f);
        public void InvokeRepeating(string methodName, float time, float repeatRate) => Behaviours.Schedule(this, methodName, Named(methodName), time, repeatRate);
        public void CancelInvoke() => Behaviours.Cancel(this, null);
        public void CancelInvoke(string methodName) => Behaviours.Cancel(this, methodName);
        public bool IsInvoking() => Behaviours.Pending(this, null);
        public bool IsInvoking(string methodName) => Behaviours.Pending(this, methodName);
        public Coroutine StartCoroutine(IEnumerator routine) { Behaviours.Start(this, routine); return null; }
        public void StopCoroutine(IEnumerator routine) => Behaviours.Stop(this, routine);
        public void StopAllCoroutines() => Behaviours.Stop(this, null);
    }

    public partial class ScriptableObject
    {
        public ScriptableObject() : base(default(Chain)) { }
        public static T CreateInstance<T>() where T : ScriptableObject => (T)Proxy.Create(typeof(T));
        public static ScriptableObject CreateInstance(Type type) => (ScriptableObject)Proxy.Create(type);
    }
}

public partial class FacepunchBehaviour
{
    public FacepunchBehaviour() : base() { }
    public void Invoke(Action action, float time) => Behaviours.Schedule(this, action, action, time, 0f);
    public void InvokeRepeating(Action action, float time, float repeat) => Behaviours.Schedule(this, action, action, time, repeat);
    public void CancelInvoke(Action action) => Behaviours.Cancel(this, action);
    public bool IsInvoking(Action action) => Behaviours.Pending(this, action);
    // The variance is not drawn: plugin timers stay deterministic.
    public void InvokeRandomized(Action action, float delay, float repeat, float variance) => InvokeRepeating(action, delay, repeat);
}

/// Vanilla's static entry points into FacepunchBehaviour's invokes, over the same timers.
public partial class InvokeHandler
{
    public static void Invoke(UnityEngine.Behaviour b, Action action, float time) => Behaviours.Schedule(b, action, action, time, 0f);
    public static void InvokeRepeating(UnityEngine.Behaviour b, Action action, float time, float repeat) => Behaviours.Schedule(b, action, action, time, repeat);
    public static void InvokeRandomized(UnityEngine.Behaviour b, Action action, float time, float repeat, float random) => InvokeRepeating(b, action, time, repeat);
    public static void CancelInvoke(UnityEngine.Behaviour b, Action action) => Behaviours.Cancel(b, action);
    public static bool IsInvoking(UnityEngine.Behaviour b, Action action) => Behaviours.Pending(b, action);
}
