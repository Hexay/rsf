using System;
using System.Collections.Generic;
using System.Text;
using Unity.Collections;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// With RSF_DROP_CONTACTS=1, DropOracle writes every contact pair of its bodies after each
    /// Physics.Simulate (Physics.ContactEvent; the bodies' colliders get providesContacts):
    /// `ct step body other otherCollider events n` then per point position, normal, separation and
    /// impulse as hex f32. body/other: 0 the case's body, i extra i, -1 a static.
    /// </summary>
    internal static class DropContacts
    {
        private static readonly Dictionary<int, int> Bodies = new Dictionary<int, int>();
        private static readonly StringBuilder Pending = new StringBuilder();

        internal static bool On => Environment.GetEnvironmentVariable("RSF_DROP_CONTACTS") == "1";

        internal static void Begin(Rigidbody rb)
        {
            if (!On) return;
            Bodies.Clear();
            Pending.Clear();
            Track(rb, 0);
            Physics.ContactEvent += OnContact;
        }

        internal static void Track(Rigidbody rb, int tag)
        {
            if (!On || rb == null || Bodies.ContainsKey(rb.GetInstanceID())) return;
            Bodies[rb.GetInstanceID()] = tag;
            foreach (var c in rb.GetComponentsInChildren<Collider>(true)) c.providesContacts = true;
        }

        internal static void TrackAll(List<DropPile.Extra> extras)
        {
            for (int i = 0; i < extras.Count; i++) Track(extras[i].Rb, i + 1);
        }

        internal static void Flush(StringBuilder sb, int k)
        {
            if (!On) return;
            sb.Append(Pending.ToString().Replace("ct ? ", "ct " + k + " "));
            Pending.Clear();
        }

        internal static void End()
        {
            if (!On) return;
            Physics.ContactEvent -= OnContact;
            Bodies.Clear();
            Pending.Clear();
        }

        private static int Tag(int id) => Bodies.TryGetValue(id, out var t) ? t : -1;

        private static void OnContact(PhysicsScene scene, NativeArray<ContactPairHeader>.ReadOnly headers)
        {
            foreach (var h in headers)
            {
                for (int i = 0; i < h.pairCount; i++)
                {
                    ref readonly var p = ref h.GetContactPair(i);
                    Pending.Append("ct ? ").Append(Tag(h.bodyInstanceID)).Append(' ').Append(Tag(h.otherBodyInstanceID))
                        .Append(' ').Append(p.otherColliderInstanceID).Append(' ')
                        .Append(p.isCollisionEnter ? 'e' : p.isCollisionStay ? 's' : p.isCollisionExit ? 'x' : '-')
                        .Append(' ').Append(p.contactCount);
                    for (int j = 0; j < p.contactCount; j++)
                    {
                        ref readonly var c = ref p.GetContactPoint(j);
                        DropOracle.V(Pending, c.position); DropOracle.V(Pending, c.normal);
                        DropOracle.F4(Pending, c.separation); DropOracle.V(Pending, c.impulse);
                    }
                    Pending.Append('\n');
                }
            }
        }
    }
}
