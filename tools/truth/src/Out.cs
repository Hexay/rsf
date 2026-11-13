using System;
using System.Collections.Generic;
using System.IO;
using Newtonsoft.Json;

namespace Rsf.Truth
{
    /// <summary>Writes dump files and remembers each file's record count for manifest.json.</summary>
    internal sealed class Out
    {
        private static readonly JsonSerializerSettings Settings = new JsonSerializerSettings
        {
            Formatting = Formatting.Indented,
            FloatFormatHandling = FloatFormatHandling.String,
            Converters = { new SignedZero() },
        };

        /// <summary>Mono's "R" formats -0 as "0", so Newtonsoft drops the sign (node rotations like (0,-0,-0,1)).</summary>
        private sealed class SignedZero : JsonConverter
        {
            public override bool CanConvert(Type t) => t == typeof(float) || t == typeof(double);
            public override bool CanRead => false;

            public override void WriteJson(JsonWriter w, object value, JsonSerializer s)
            {
                var d = Convert.ToDouble(value);
                if (d == 0 && BitConverter.DoubleToInt64Bits(d) < 0) w.WriteRawValue("-0.0");
                else if (value is float f) w.WriteValue(f);
                else w.WriteValue(d);
            }

            public override object ReadJson(JsonReader r, Type t, object existing, JsonSerializer s) =>
                throw new NotSupportedException();
        }

        /// <summary>RSF_TRUTH_ONLY=<c>a,b</c>: run only those dumpers (and skip the watch).</summary>
        public static readonly string[] Only = Environment.GetEnvironmentVariable("RSF_TRUTH_ONLY")?.Split(',');

        private readonly string _dir;
        public readonly SortedDictionary<string, object> Counts = new SortedDictionary<string, object>(StringComparer.Ordinal);
        public readonly SortedDictionary<string, object> Errors = new SortedDictionary<string, object>(StringComparer.Ordinal);

        public Out(string dir)
        {
            _dir = dir;
            Directory.CreateDirectory(dir);
        }

        /// <summary>Writes via a temp file so the runner never copies a partial file.</summary>
        public void Write(string file, object tree, int count) =>
            WriteText(file, JsonConvert.SerializeObject(tree, Settings) + "\n", count);

        public void WriteText(string file, string text, int count) =>
            WriteBytes(file, System.Text.Encoding.UTF8.GetBytes(text), count);

        public void WriteBytes(string file, byte[] bytes, int count)
        {
            var path = Path.Combine(_dir, file);
            var tmp = path + ".tmp";
            File.WriteAllBytes(tmp, bytes);
            if (File.Exists(path)) File.Delete(path);
            File.Move(tmp, path);
            if (count >= 0) Counts[file] = count;
        }

        /// <summary>Runs one dumper; a failure is recorded in the manifest instead of aborting the rest.</summary>
        public void Run(string name, Action<Out> dumper)
        {
            if (Only != null && Array.IndexOf(Only, name) < 0) return;
            try { dumper(this); }
            catch (Exception ex) { Errors[name] = ex.ToString(); }
        }

        public static SortedDictionary<string, object> Obj() => new SortedDictionary<string, object>(StringComparer.Ordinal);
    }
}
