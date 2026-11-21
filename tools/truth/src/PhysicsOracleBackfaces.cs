using System;
using System.Linq;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// The physics oracle's `.backfaces` answer: each probe's ray under
    /// `Physics.queriesHitBackfaces = true` (AntiHack.IsInsideMesh), as one `R` line for the single
    /// Raycast and one `A` line per RaycastAll hit, nearest first. The values are f32 bits in hex.
    /// </summary>
    internal static class PhysicsOracleBackfaces
    {
        public static string Lines(byte[] bytes, int count)
        {
            var sb = new StringBuilder();
            bool was = Physics.queriesHitBackfaces;
            Physics.queriesHitBackfaces = true;
            try
            {
                for (int i = 0; i < count; i++)
                {
                    int at = i * 36;
                    float F(int k) => BitConverter.ToSingle(bytes, at + k * 4);
                    if (F(7) > 0f)
                    {
                        continue;
                    }
                    var ray = new Ray(new Vector3(F(0), F(1), F(2)), new Vector3(F(3), F(4), F(5)));
                    int mask = BitConverter.ToInt32(bytes, at + 32);
                    if (Physics.Raycast(ray, out var hit, F(6), mask, QueryTriggerInteraction.Ignore))
                    {
                        Line(sb, 'R', i, hit);
                    }
                    foreach (var h in Physics.RaycastAll(ray, F(6), mask, QueryTriggerInteraction.Ignore).OrderBy(h => h.distance))
                    {
                        Line(sb, 'A', i, h);
                    }
                }
            }
            finally
            {
                Physics.queriesHitBackfaces = was;
            }
            return sb.ToString();
        }

        private static void Line(StringBuilder sb, char kind, int i, RaycastHit h)
        {
            sb.Append(kind).Append(' ').Append(i);
            foreach (var f in new[] { h.distance, h.point.x, h.point.y, h.point.z, h.normal.x, h.normal.y, h.normal.z })
            {
                sb.Append(' ').Append(((uint)BitConverter.SingleToInt32Bits(f)).ToString("x8"));
            }
            sb.Append(' ').Append(h.triangleIndex).Append(' ').Append(h.collider.gameObject.layer)
                .Append(' ').Append(h.collider.transform.root.name).Append('/').Append(h.collider.name).Append('\n');
        }
    }
}
