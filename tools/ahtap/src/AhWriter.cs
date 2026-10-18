using System;
using System.Globalization;
using System.IO;
using System.Text;
using UnityEngine;

namespace Rsf.AhTap
{
    /// <summary>
    /// One JSON object per line. Floats are written as their IEEE bits (int) so the replay reads
    /// back exactly what vanilla computed with; see docs/antihack/ANTIHACK.md for the schema.
    /// </summary>
    internal sealed class AhWriter
    {
        private readonly StreamWriter _w;
        private readonly StringBuilder _sb = new StringBuilder(512);
        private bool _first;
        public long Lines;

        public AhWriter(string path)
        {
            _w = new StreamWriter(path, false, new UTF8Encoding(false), 1 << 16);
        }

        public AhWriter Begin(string kind)
        {
            _sb.Clear();
            _sb.Append("{\"k\":\"").Append(kind).Append('"');
            _first = false;
            Int("f", Time.frameCount);
            Bits("t", Time.realtimeSinceStartup);
            return this;
        }

        private void Key(string k)
        {
            _sb.Append(',');
            _sb.Append('"').Append(k).Append("\":");
        }

        public AhWriter Int(string k, long v)
        {
            Key(k);
            _sb.Append(v.ToString(CultureInfo.InvariantCulture));
            return this;
        }

        public AhWriter Bits(string k, float v)
        {
            Key(k);
            _sb.Append(BitConverter.SingleToInt32Bits(v).ToString(CultureInfo.InvariantCulture));
            return this;
        }

        public AhWriter Vec(string k, Vector3 v)
        {
            Key(k);
            AppendVec(v);
            return this;
        }

        public AhWriter Floats(string k, params float[] v)
        {
            Key(k);
            _sb.Append('[');
            for (var i = 0; i < v.Length; i++)
            {
                if (i > 0) _sb.Append(',');
                _sb.Append(BitConverter.SingleToInt32Bits(v[i]).ToString(CultureInfo.InvariantCulture));
            }
            _sb.Append(']');
            return this;
        }

        public AhWriter BeginList(string k)
        {
            Key(k);
            _sb.Append('[');
            _first = true;
            return this;
        }

        public AhWriter Item(Vector3 v)
        {
            if (!_first) _sb.Append(',');
            _first = false;
            AppendVec(v);
            return this;
        }

        public AhWriter EndList()
        {
            _sb.Append(']');
            return this;
        }

        public AhWriter Str(string k, string v)
        {
            Key(k);
            _sb.Append('"');
            foreach (var c in v ?? string.Empty)
            {
                if (c == '"' || c == '\\') _sb.Append('\\').Append(c);
                else if (c < ' ') _sb.Append("\\u").Append(((int)c).ToString("x4"));
                else _sb.Append(c);
            }
            _sb.Append('"');
            return this;
        }

        public AhWriter Raw(string k, string json)
        {
            Key(k);
            _sb.Append(json);
            return this;
        }

        public void End()
        {
            _sb.Append('}');
            _w.WriteLine(_sb.ToString());
            Lines++;
        }

        private void AppendVec(Vector3 v)
        {
            _sb.Append('[')
                .Append(BitConverter.SingleToInt32Bits(v.x).ToString(CultureInfo.InvariantCulture)).Append(',')
                .Append(BitConverter.SingleToInt32Bits(v.y).ToString(CultureInfo.InvariantCulture)).Append(',')
                .Append(BitConverter.SingleToInt32Bits(v.z).ToString(CultureInfo.InvariantCulture)).Append(']');
        }

        public void Flush() => _w.Flush();

        public void Close() => _w.Dispose();
    }
}
