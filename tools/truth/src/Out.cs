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
        };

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

        public void WriteText(string file, string text, int count)
        {
            var path = Path.Combine(_dir, file);
            var tmp = path + ".tmp";
            File.WriteAllText(tmp, text);
            if (File.Exists(path)) File.Delete(path);
            File.Move(tmp, path);
            if (count >= 0) Counts[file] = count;
        }

        /// <summary>Runs one dumper; a failure is recorded in the manifest instead of aborting the rest.</summary>
        public void Run(string name, Action<Out> dumper)
        {
            try { dumper(this); }
            catch (Exception ex) { Errors[name] = ex.ToString(); }
        }

        public static SortedDictionary<string, object> Obj() => new SortedDictionary<string, object>(StringComparer.Ordinal);
    }
}
