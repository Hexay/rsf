using System;
using System.Collections.Generic;
using System.Linq;
using Rsf.Standin;

namespace UnityEngine
{
    /// A proxy's GameObject: its component list (the entity proxy itself plus whatever plugins add) and transform.
    public partial class GameObject
    {
        internal readonly List<Component> rsfComponents = new();
        Transform rsfTransform;
        bool rsfActive = true;

        public GameObject() : this("New Game Object") { }
        public GameObject(string name) : base(default(Chain))
        {
            this.name = name;
            RsfWorld.Created.Add(this);
        }
        public GameObject(string name, params Type[] components) : this(name)
        {
            foreach (var t in components) AddComponent(t);
        }

        internal static GameObject Of(Component c)
        {
            var go = new GameObject(c.rsfName);
            go.rsfComponents.Add(c);
            if (c is Transform t) go.rsfTransform = t;
            return go;
        }

        public Transform transform => rsfTransform ??= (Transform)Attach(new Transform(default(Chain)));
        public GameObject gameObject => this;
        public int layer { get; set; }
        public string tag { get; set; } = "Untagged";
        public bool activeSelf => rsfActive;
        public bool activeInHierarchy => rsfActive;
        public void SetActive(bool value) => rsfActive = value;

        public Component Attach(Component c)
        {
            c.rsfGameObject = this;
            rsfComponents.Add(c);
            return c;
        }

        public T AddComponent<T>() where T : Component => (T)AddComponent(typeof(T));
        public Component AddComponent(Type componentType)
        {
            var c = (Component)Proxy.Create(componentType);
            Attach(c);
            Behaviours.Added(c);
            return c;
        }

        IEnumerable<Component> Live => rsfComponents.Where(c => !c.rsfDestroyed);
        public T GetComponent<T>() => Live.OfType<T>().FirstOrDefault();
        public Component GetComponent(Type type) => Live.FirstOrDefault(type.IsInstanceOfType);
        public Component GetComponent(string type) => Live.FirstOrDefault(c => c.GetType().Name == type);
        public T[] GetComponents<T>() => Live.OfType<T>().ToArray();
        public Component[] GetComponents(Type type) => Live.Where(type.IsInstanceOfType).ToArray();
        public void GetComponents<T>(List<T> results) { results.Clear(); results.AddRange(Live.OfType<T>()); }
        public void GetComponents(Type type, List<Component> results) { results.Clear(); results.AddRange(GetComponents(type)); }
        public bool TryGetComponent<T>(out T component) => (component = GetComponent<T>()) != null;
        public bool TryGetComponent(Type type, out Component component) => (component = GetComponent(type)) != null;
        // No child or parent hierarchy yet: the object itself is the whole tree.
        public T GetComponentInChildren<T>() => GetComponent<T>();
        public T GetComponentInChildren<T>(bool includeInactive) => GetComponent<T>();
        public Component GetComponentInChildren(Type type) => GetComponent(type);
        public Component GetComponentInChildren(Type type, bool includeInactive) => GetComponent(type);
        public T GetComponentInParent<T>() => GetComponent<T>();
        public T GetComponentInParent<T>(bool includeInactive) => GetComponent<T>();
        public Component GetComponentInParent(Type type) => GetComponent(type);
        public Component GetComponentInParent(Type type, bool includeInactive) => GetComponent(type);
        public T[] GetComponentsInChildren<T>() => GetComponents<T>();
        public T[] GetComponentsInChildren<T>(bool includeInactive) => GetComponents<T>();
        public Component[] GetComponentsInChildren(Type type) => GetComponents(type);
        public Component[] GetComponentsInChildren(Type type, bool includeInactive) => GetComponents(type);
        public void GetComponentsInChildren<T>(List<T> results) => GetComponents(results);
        public void GetComponentsInChildren<T>(bool includeInactive, List<T> results) => GetComponents(results);
    }

    public partial class Component
    {
        internal GameObject rsfGameObject;

        public GameObject gameObject => rsfGameObject ??= GameObject.Of(this);
        public Transform transform => gameObject.transform;
        public string tag { get => gameObject.tag; set => gameObject.tag = value; }

        public T GetComponent<T>() => gameObject.GetComponent<T>();
        public Component GetComponent(Type type) => gameObject.GetComponent(type);
        public Component GetComponent(string type) => gameObject.GetComponent(type);
        public T[] GetComponents<T>() => gameObject.GetComponents<T>();
        public Component[] GetComponents(Type type) => gameObject.GetComponents(type);
        public void GetComponents<T>(List<T> results) => gameObject.GetComponents(results);
        public void GetComponents(Type type, List<Component> results) => gameObject.GetComponents(type, results);
        public bool TryGetComponent<T>(out T component) => gameObject.TryGetComponent(out component);
        public bool TryGetComponent(Type type, out Component component) => gameObject.TryGetComponent(type, out component);
        public T GetComponentInChildren<T>() => gameObject.GetComponent<T>();
        public T GetComponentInChildren<T>(bool includeInactive) => gameObject.GetComponent<T>();
        public Component GetComponentInChildren(Type type) => gameObject.GetComponent(type);
        public Component GetComponentInChildren(Type type, bool includeInactive) => gameObject.GetComponent(type);
        public T GetComponentInParent<T>() => gameObject.GetComponent<T>();
        public T GetComponentInParent<T>(bool includeInactive) => gameObject.GetComponent<T>();
        public Component GetComponentInParent(Type type) => gameObject.GetComponent(type);
        public Component GetComponentInParent(Type type, bool includeInactive) => gameObject.GetComponent(type);
        public T[] GetComponentsInChildren<T>() => gameObject.GetComponents<T>();
        public T[] GetComponentsInChildren<T>(bool includeInactive) => gameObject.GetComponents<T>();
        public Component[] GetComponentsInChildren(Type type) => gameObject.GetComponents(type);
        public Component[] GetComponentsInChildren(Type type, bool includeInactive) => gameObject.GetComponents(type);
        public void GetComponentsInChildren<T>(List<T> results) => gameObject.GetComponents(results);
        public void GetComponentsInChildren<T>(bool includeInactive, List<T> results) => gameObject.GetComponents(results);
    }

    /// World-space pose only; no hierarchy. TODO: moving a server entity when a plugin sets position.
    public partial class Transform
    {
        Vector3 rsfPosition, rsfEuler;

        public Vector3 position { get => rsfPosition; set => rsfPosition = value; }
        public Vector3 localPosition { get => rsfPosition; set => rsfPosition = value; }
        public Vector3 eulerAngles { get => rsfEuler; set => rsfEuler = value; }
        public Vector3 localEulerAngles { get => rsfEuler; set => rsfEuler = value; }
        public Quaternion rotation { get => Quaternion.Euler(rsfEuler); set => rsfEuler = value.eulerAngles; }
        public Quaternion localRotation { get => rotation; set => rotation = value; }
        public Vector3 localScale { get; set; } = Vector3.one;
        public Vector3 lossyScale => localScale;
        public Vector3 forward => rotation * Vector3.forward;
        public Vector3 right => rotation * Vector3.right;
        public Vector3 up => rotation * Vector3.up;
        public Vector3 TransformPoint(Vector3 p) => position + rotation * Vector3.Scale(p, localScale);
        public Vector3 InverseTransformPoint(Vector3 p)
        {
            var l = Quaternion.Inverse(rotation) * (p - position);
            return new Vector3(l.x / localScale.x, l.y / localScale.y, l.z / localScale.z);
        }
        public Vector3 TransformDirection(Vector3 d) => rotation * d;
        public Vector3 InverseTransformDirection(Vector3 d) => Quaternion.Inverse(rotation) * d;
        public void SetPositionAndRotation(Vector3 position, Quaternion rotation) { this.position = position; this.rotation = rotation; }
        public bool hasChanged { get; set; }
        public void Rotate(Vector3 eulers, Space relativeTo) =>
            rotation = relativeTo == Space.Self ? rotation * Quaternion.Euler(eulers) : Quaternion.Euler(eulers) * rotation;
        public void Rotate(Vector3 eulers) => Rotate(eulers, Space.Self);
        public void Rotate(float xAngle, float yAngle, float zAngle, Space relativeTo) => Rotate(new Vector3(xAngle, yAngle, zAngle), relativeTo);
        public void Rotate(float xAngle, float yAngle, float zAngle) => Rotate(new Vector3(xAngle, yAngle, zAngle), Space.Self);
        public Transform parent { get => null; set { } }
        public Transform root => this;
        public int childCount => 0;
        public void SetParent(Transform p) { }
        public void SetParent(Transform p, bool worldPositionStays) { }
    }
}
