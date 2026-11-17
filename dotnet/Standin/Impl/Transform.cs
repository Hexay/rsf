using System.Collections.Generic;

namespace UnityEngine
{
    /// A pose relative to the parent (world without one); scale is local only. A server entity's proxy gets
    /// its server parent (RsfHost Entities.Refresh). TODO: moving a server entity when a plugin sets position.
    public partial class Transform
    {
        Vector3 rsfPosition, rsfEuler;
        Transform rsfParent;
        readonly List<Transform> rsfChildren = new();

        public Vector3 localPosition { get => rsfPosition; set => rsfPosition = value; }
        public Vector3 localEulerAngles { get => rsfEuler; set => rsfEuler = value; }
        public Quaternion localRotation { get => Quaternion.Euler(rsfEuler); set => rsfEuler = value.eulerAngles; }

        public Vector3 position
        {
            get => rsfParent == null ? rsfPosition : rsfParent.TransformPoint(rsfPosition);
            set => rsfPosition = rsfParent == null ? value : rsfParent.InverseTransformPoint(value);
        }
        public Quaternion rotation
        {
            get => rsfParent == null ? localRotation : rsfParent.rotation * localRotation;
            set => localRotation = rsfParent == null ? value : Quaternion.Inverse(rsfParent.rotation) * value;
        }
        // Unparented, the stored angles come back as set (no quaternion round trip), so write-back diffs stay exact.
        public Vector3 eulerAngles
        {
            get => rsfParent == null ? rsfEuler : rotation.eulerAngles;
            set { if (rsfParent == null) rsfEuler = value; else rotation = Quaternion.Euler(value); }
        }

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
        public void SetLocalPositionAndRotation(Vector3 localPosition, Quaternion localRotation) { this.localPosition = localPosition; this.localRotation = localRotation; }
        public void GetLocalPositionAndRotation(out Vector3 localPosition, out Quaternion localRotation) { localPosition = this.localPosition; localRotation = this.localRotation; }
        public bool hasChanged { get; set; }
        public void Rotate(Vector3 eulers, Space relativeTo) =>
            rotation = relativeTo == Space.Self ? rotation * Quaternion.Euler(eulers) : Quaternion.Euler(eulers) * rotation;
        public void Rotate(Vector3 eulers) => Rotate(eulers, Space.Self);
        public void Rotate(float xAngle, float yAngle, float zAngle, Space relativeTo) => Rotate(new Vector3(xAngle, yAngle, zAngle), relativeTo);
        public void Rotate(float xAngle, float yAngle, float zAngle) => Rotate(new Vector3(xAngle, yAngle, zAngle), Space.Self);

        public Transform parent { get => rsfParent; set => SetParent(value, true); }
        public Transform root => rsfParent == null ? this : rsfParent.root;
        public int childCount => rsfChildren.Count;
        public Transform GetChild(int index) => rsfChildren[index];
        public bool IsChildOf(Transform p)
        {
            for (var t = this; t != null; t = t.rsfParent) if (t == p) return true;
            return false;
        }
        public void SetParent(Transform p) => SetParent(p, true);
        public void SetParent(Transform p, bool worldPositionStays)
        {
            if (p == rsfParent || p != null && p.IsChildOf(this)) return;
            var (pos, rot) = (position, rotation);
            rsfParent?.rsfChildren.Remove(this);
            rsfParent = p;
            p?.rsfChildren.Add(this);
            if (worldPositionStays) (position, rotation) = (pos, rot);
        }
    }
}
