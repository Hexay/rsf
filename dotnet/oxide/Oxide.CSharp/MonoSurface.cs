extern alias References;

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Microsoft.CodeAnalysis;
using References::Mono.Cecil;

namespace Oxide.CSharp
{
    /// Vanilla's Oxide compiles plugins against Unity's Mono BCL; ours references the running .NET. A public member
    /// of a BCL type that Mono's copy of the type lacks is hidden (made internal), so overload resolution binds as
    /// on vanilla: .NET's `string.Join(string, params ReadOnlySpan<string>)` made `Join("/", ArraySegment)` CS0121.
    /// The Mono copies come from the game's Managed dir (the stand-in's `monobcl/`); without them nothing is hidden.
    internal static class MonoSurface
    {
        internal static MetadataReference[] Shape(IEnumerable<string> framework, string monoDir)
        {
            var mono = Directory.Exists(monoDir) ? Members(Directory.GetFiles(monoDir, "*.dll")) : null;
            return framework.Select(p => mono == null ? MetadataReference.CreateFromFile(p) : Hide(p, mono)).ToArray();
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

        private static MetadataReference Hide(string path, Dictionary<string, HashSet<string>> mono)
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
            if (hidden == 0) return MetadataReference.CreateFromFile(path);
            // ReadyToRun framework images read as mixed-mode; the copy is a compile reference, so IL-only is enough.
            module.Attributes = (module.Attributes | ModuleAttributes.ILOnly) & ~ModuleAttributes.ILLibrary;
            using var image = new MemoryStream();
            module.Write(image);
            return MetadataReference.CreateFromImage(image.ToArray(), filePath: path);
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
