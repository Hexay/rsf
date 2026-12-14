using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;

namespace Rsf.Tap
{
    /// <summary>
    /// A value the tap can't record, written as `{"$unrecorded":"<type>"}` plus `"why"` unless the type simply has no
    /// encoding (docs/net/PROBES.md § Record). `null` is kept for a value that is null.
    /// </summary>
    internal sealed class Unrecorded
    {
        private static readonly Dictionary<string, long> Counts = new Dictionary<string, long>();

        private readonly string _type, _why;
        private bool? _set;

        public Unrecorded(Type type, string why = null) : this(type.ToString(), why) { }

        public Unrecorded(string type, string why)
        {
            _type = type;
            _why = why;
        }

        /// A native handle: the address means nothing, whether it is zero does.
        public static Unrecorded Handle(bool set) => new Unrecorded("System.Reflection.Pointer", null) { _set = set };

        public void Append(StringBuilder sb)
        {
            Counts[_type] = Counts.TryGetValue(_type, out var n) ? n + 1 : 1;
            sb.Append("{\"$unrecorded\":");
            ProbeValue.Str(sb, _type);
            if (_why != null)
            {
                sb.Append(",\"why\":");
                ProbeValue.Str(sb, _why);
            }
            if (_set is bool set) sb.Append(",\"set\":").Append(set ? "true" : "false");
            sb.Append('}');
        }

        /// Values written as unrecorded per type, most first.
        public static string Summary()
        {
            var sb = new StringBuilder("{");
            foreach (var kv in Counts.OrderByDescending(c => c.Value).ThenBy(c => c.Key, StringComparer.Ordinal))
            {
                if (sb.Length > 1) sb.Append(',');
                ProbeValue.Str(sb, kv.Key);
                sb.Append(':').Append(kv.Value);
            }
            return sb.Append('}').ToString();
        }
    }
}
