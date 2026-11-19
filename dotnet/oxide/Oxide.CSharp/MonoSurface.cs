extern alias References;

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using Microsoft.CodeAnalysis;
using References::Mono.Cecil;

namespace Oxide.CSharp
{
    /// Vanilla's Oxide compiles plugins against Unity's Mono BCL; ours references the running .NET. A public member
    /// of a BCL type that Mono's copy of the type lacks is hidden (made internal), so overload resolution binds as
    /// on vanilla: .NET's `string.Join(string, params ReadOnlySpan<string>)` made `Join("/", ArraySegment)` CS0121.
    /// The Mono copies come from the game's Managed dir (the stand-in's `monobcl/`); without them nothing is hidden.
    /// Shaping takes seconds (Cecil over every framework dll), so the rewritten images are cached on disk in
    /// `monobcl-shaped/<key>/`, keyed by the framework files, the monobcl contents and `Version`.
    internal static class MonoSurface
    {
        // Bump when Hide/Sig change what is hidden: the key covers the inputs, not this code.
        private const int Version = 1;
        private const string Manifest = "shaped.txt";

        internal static MetadataReference[] Shape(IEnumerable<string> framework, string monoDir)
        {
            string[] paths = framework.ToArray();
            if (!Directory.Exists(monoDir)) return paths.Select(p => (MetadataReference)MetadataReference.CreateFromFile(p)).ToArray();
            string[] monoFiles = Directory.GetFiles(monoDir, "*.dll").OrderBy(p => p, StringComparer.Ordinal).ToArray();
            string cache = Path.Combine(monoDir + "-shaped", Key(paths, monoFiles));
            var shaped = ReadCache(cache);
            if (shaped == null)
            {
                var mono = Members(monoFiles);
                shaped = new Dictionary<string, byte[]>(StringComparer.Ordinal);
                foreach (string p in paths)
                {
                    byte[] image = Hide(p, mono);
                    if (image != null) shaped[Path.GetFileName(p)] = image;
                }
                WriteCache(cache, shaped);
            }
            return paths.Select(p => shaped.TryGetValue(Path.GetFileName(p), out byte[] image)
                ? MetadataReference.CreateFromImage(image, filePath: p)
                : (MetadataReference)MetadataReference.CreateFromFile(p)).ToArray();
        }

        // Framework dlls by path + size + mtime (a runtime's dir is immutable; the path names its version), monobcl by content.
        private static string Key(string[] framework, string[] monoFiles)
        {
            using var sha = SHA256.Create();
            var text = new StringBuilder($"v{Version} cecil {typeof(ModuleDefinition).Assembly.GetName().Version}\n");
            foreach (string p in framework)
            {
                var info = new FileInfo(p);
                text.Append(p).Append(' ').Append(info.Length).Append(' ').Append(info.LastWriteTimeUtc.Ticks).Append('\n');
            }
            foreach (string p in monoFiles)
                text.Append(Path.GetFileName(p)).Append(' ').Append(Convert.ToHexString(sha.ComputeHash(File.ReadAllBytes(p)))).Append('\n');
            return Convert.ToHexString(sha.ComputeHash(Encoding.UTF8.GetBytes(text.ToString())))[..16].ToLowerInvariant();
        }

        private static Dictionary<string, byte[]> ReadCache(string dir)
        {
            try
            {
                string manifest = Path.Combine(dir, Manifest);
                if (!File.Exists(manifest)) return null;
                return File.ReadAllLines(manifest).Where(l => l.Length > 0)
                    .ToDictionary(n => n, n => File.ReadAllBytes(Path.Combine(dir, n)), StringComparer.Ordinal);
            }
            catch (IOException) { return null; }
            catch (UnauthorizedAccessException) { return null; }
        }

        // Written to a temp dir and renamed into place: concurrent processes (plugin-load -j) race to the same key.
        private static void WriteCache(string dir, Dictionary<string, byte[]> shaped)
        {
            string tmp = $"{dir}.tmp-{Environment.ProcessId}";
            try
            {
                Directory.CreateDirectory(tmp);
                foreach (var (name, image) in shaped) File.WriteAllBytes(Path.Combine(tmp, name), image);
                File.WriteAllLines(Path.Combine(tmp, Manifest), shaped.Keys);
                Directory.Move(tmp, dir);
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            try { if (Directory.Exists(tmp)) Directory.Delete(tmp, true); } catch (IOException) { } catch (UnauthorizedAccessException) { }
        }

        private static Dictionary<string, HashSet<string>> Members(IEnumerable<string> paths)
        {
            var members = new Dictionary<string, HashSet<string>>(StringComparer.Ordinal);
            foreach (string path in paths)
            {
                using var module = ModuleDefinition.ReadModule(path);
                foreach (var t in module.GetTypes().Where(Visible))
                {
                    if (!members.TryGetValue(t.FullName, out var set)) members[t.FullName] = set = new HashSet<string>(StringComparer.Ordinal);
                    set.UnionWith(t.Methods.Select(Sig));
                }
            }
            return members;
        }

        /// The rewritten image, or null when nothing in `path` is hidden.
        private static byte[] Hide(string path, Dictionary<string, HashSet<string>> mono)
        {
            using var module = ModuleDefinition.ReadModule(path);
            int hidden = 0;
            foreach (var t in module.GetTypes().Where(t => Visible(t) && !t.IsInterface))
            {
                if (!mono.TryGetValue(t.FullName, out var sigs)) continue;
                // Abstract members stay: hiding one would make the type unimplementable.
                foreach (var m in t.Methods.Where(m => (m.IsPublic || m.IsFamily || m.IsFamilyOrAssembly) && !m.IsAbstract && !sigs.Contains(Sig(m))))
                {
                    m.IsAssembly = true;
                    hidden++;
                }
            }
            if (hidden == 0) return null;
            // ReadyToRun framework images read as mixed-mode; the copy is a compile reference, so IL-only is enough.
            module.Attributes = (module.Attributes | ModuleAttributes.ILOnly) & ~ModuleAttributes.ILLibrary;
            using var image = new MemoryStream();
            module.Write(image);
            return image.ToArray();
        }

        private static bool Visible(TypeDefinition t) => t.IsNested
            ? (t.IsNestedPublic || t.IsNestedFamily || t.IsNestedFamilyOrAssembly) && Visible(t.DeclaringType)
            : t.IsPublic;

        // Return types only tell conversion operators apart.
        private static string Sig(MethodDefinition m) =>
            $"{m.Name}`{m.GenericParameters.Count}({string.Join(",", m.Parameters.Select(p => Name(p.ParameterType)))})"
            + (m.Name is "op_Implicit" or "op_Explicit" ? Name(m.ReturnType) : "");

        // Generic parameters by position: Mono and .NET name them differently (T / TSource).
        private static string Name(TypeReference t) => t switch
        {
            GenericParameter g => (g.Type == GenericParameterType.Method ? "!!" : "!") + g.Position,
            RequiredModifierType r => Name(r.ElementType),
            OptionalModifierType o => Name(o.ElementType),
            GenericInstanceType gi => Name(gi.ElementType) + "<" + string.Join(",", gi.GenericArguments.Select(Name)) + ">",
            ArrayType a => Name(a.ElementType) + "[" + new string(',', a.Rank - 1) + "]",
            ByReferenceType b => Name(b.ElementType) + "&",
            PointerType p => Name(p.ElementType) + "*",
            _ => t.FullName,
        };
    }
}
