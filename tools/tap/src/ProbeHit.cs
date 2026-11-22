using System.Reflection;
using System.Text;

namespace Rsf.Tap
{
    /// <summary>
    /// A `HitInfo` arg: an object of its public instance fields by vanilla name (docs/net/PROBES.md
    /// § Vectors, args). `damageTypes` is its `types` array, `Predicted` the connection's userid, a
    /// Unity asset (`damageProperties`, `material`, `ProjectilePrefab`) its name; entities net ids.
    /// </summary>
    internal static class ProbeHit
    {
        private static readonly FieldInfo[] Fields = typeof(HitInfo).GetFields(BindingFlags.Instance | BindingFlags.Public);

        public static void Append(StringBuilder sb, HitInfo h)
        {
            sb.Append('{');
            for (var i = 0; i < Fields.Length; i++)
            {
                if (i > 0) sb.Append(',');
                var f = Fields[i];
                ProbeValue.Str(sb, f.Name);
                sb.Append(':');
                object v;
                try { v = f.GetValue(h); }
                catch { v = null; }
                switch (v)
                {
                    case Rust.DamageTypeList d: ProbeValue.Append(sb, d.types); break;
                    case Network.Connection c: ProbeValue.Append(sb, c.userid); break;
                    case BaseNetworkable n: ProbeValue.Append(sb, n); break;
                    case UnityEngine.Object o: ProbeValue.Append(sb, o ? o.name : null); break;
                    default: ProbeValue.Append(sb, v); break;
                }
            }
            sb.Append('}');
        }

        /// The hit's entities, as graph roots: the bench builds them to decode the arg.
        public static System.Collections.Generic.IEnumerable<object> Roots(HitInfo h)
        {
            if (h.Initiator != null) yield return h.Initiator;
            if (h.HitEntity != null) yield return h.HitEntity;
            if (h.Weapon != null) yield return h.Weapon;
        }
    }
}
