using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;

namespace Rsf.Bridge
{
    /// <summary>Ordered key/value results written as one flat JSON object.</summary>
    internal sealed class SpikeReport
    {
        private readonly List<KeyValuePair<string, string>> _entries = new List<KeyValuePair<string, string>>();

        public void Put(string key, object value) => _entries.Add(new KeyValuePair<string, string>(key, Json(value)));

        /// <summary>Writes via a temp file so a watcher never reads a partial result.</summary>
        public void Write(string path)
        {
            var sb = new StringBuilder("{\n");
            for (var i = 0; i < _entries.Count; i++)
                sb.Append("  \"").Append(_entries[i].Key).Append("\": ").Append(_entries[i].Value)
                  .Append(i + 1 < _entries.Count ? ",\n" : "\n");
            sb.Append("}\n");

            var tmp = path + ".tmp";
            File.WriteAllText(tmp, sb.ToString());
            if (File.Exists(path)) File.Delete(path);
            File.Move(tmp, path);
        }

        private static string Json(object value)
        {
            switch (value)
            {
                case bool b: return b ? "true" : "false";
                case string s: return "\"" + s.Replace("\\", "\\\\").Replace("\"", "\\\"").Replace("\n", "\\n").Replace("\r", "") + "\"";
                case double d: return d.ToString("0.###", CultureInfo.InvariantCulture);
                default: return System.Convert.ToString(value, CultureInfo.InvariantCulture);
            }
        }
    }
}
