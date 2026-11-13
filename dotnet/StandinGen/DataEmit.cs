using System.Text.RegularExpressions;
using Mono.Cecil;

namespace StandinGen;

/// Fields, constants, enum members, properties, indexers and events. Fields are real fields with vanilla's
/// initializers; accessors of plain data types run vanilla's bodies (TypeSelection.RunsVanilla), others throw.
sealed partial class DataEmit(Signatures sig, TypeNames tn, TypeSelection sel, ImplIndex impl, Bodies bodies, Purity purity)
{
    public void Fields(TypeUnit u)
    {
        var events = u.Def.Events.Select(e => e.Name).ToHashSet();
        foreach (var f in u.Def.Fields)
        {
            if (f.Name.Contains('<') || f.IsSpecialName || Meta.HasAttr(f, "CompilerGeneratedAttribute") || events.Contains(f.Name)) continue;
            string kind = u.Kind == "enum" ? "enum" : f.HasConstant ? "const" : "field";
            if (!Meta.IsIdent(f.Name)) { u.Drop(kind, f.Name, "", "bad name: " + f.Name); continue; }
            var name = Meta.Ident(f.Name);
            if (kind == "enum")
            {
                if (Literals.Primitive(f.Constant) is { } v) u.Add(kind, f.Name, v, $"{name} = {v},", "data");
                else u.Drop(kind, f.Name, "", "constant: no literal");
                continue;
            }
            var t = Meta.Peel(f.FieldType, out _);
            if (t is ByReferenceType) { u.Drop(kind, f.Name, "", "ref field: " + t.FullName); continue; }
            if (tn.Render(t) is not { } ty) { u.Drop(kind, f.Name, "", tn.Missing!); continue; }
            if (impl.HasName(u.Key, f.Name)) { u.Add(kind, f.Name, ty, "", "impl"); continue; }
            if (kind == "const")
            {
                if (Literals.Of(f.Constant, t, tn, sel) is { } lit) u.Add(kind, f.Name, ty, $"public const {ty} {name} = {lit};", "data");
                else u.Drop(kind, f.Name, ty, "constant: no literal");
                continue;
            }
            // A real field, not an auto-property: plugins pass vanilla fields by ref/out. Proxies fill Unity types' fields.
            var plain = $"public{(f.IsStatic ? " static" : "")} {ty} {name};";
            var it = u.Add(kind, f.Name, ty, plain, "data");
            if (Initializer(u, f.IsStatic, t, ty, bodies.FieldInit(f)) is { } init) { it.Text = plain[..^1] + " = " + init + ";"; it.Fallback = plain; }
        }
    }

    [GeneratedRegex(@"^(-?[0-9][0-9A-Fa-fxXuUlLfFdDmM.eE+-]*|""([^""\\]|\\.)*""|'([^'\\]|\\.)+'|true|false|null)$")]
    private static partial Regex Literal();

    [GeneratedRegex(@"^new (System\.|(bool|byte|sbyte|short|ushort|int|uint|long|ulong|float|double|char|string|object)\[)")]
    private static partial Regex BclNew();

    /// Decompiled vanilla initializer; anything but a literal or a BCL `new` runs under NotImpl.Init.
    string? Initializer(TypeUnit u, bool isStatic, TypeReference t, string ty, string? init)
    {
        if (!u.Included && !TypeSelection.IsEngineManaged(u.Def) || u.Kind != "class" && !isStatic || t is PointerType) return null;
        if (sel.Resolve(t) is { } td && Meta.HasAttr(td, "IsByRefLikeAttribute")) return null;
        if (init == null) return null;
        if (Literal().IsMatch(init) || BclNew().IsMatch(init)) return init;
        return $"__rsf.Init<{ty}>(() => {init})";
    }

    public void Properties(TypeUnit u)
    {
        foreach (var p in u.Def.Properties)
        {
            var acc = p.GetMethod ?? p.SetMethod;
            if (acc == null) continue;
            bool isExplicit = Meta.IsExplicit(acc);
            bool indexer = p.HasParameters;
            string kind = indexer ? "indexer" : "property";
            if (!isExplicit && p.Name.Contains('<')) continue;
            if (!isExplicit && !Meta.IsIdent(p.Name)) { u.Drop(kind, p.Name, "", "bad name: " + p.Name); continue; }

            var ty = sig.Return(p.PropertyType);
            var norm = new List<string>();
            var ps = indexer && ty != null ? sig.Params(p.Parameters, false, norm) : "";
            var sigText = indexer ? $"{ty}[{string.Join(", ", norm)}]" : ty ?? "";
            if (ty == null || ps == null) { u.Drop(kind, p.Name, sigText, sig.Missing!); continue; }
            var implName = isExplicit && !indexer ? "~" + Meta.Ident(acc.Overrides[0].Name[4..]) : p.Name;
            if ((!isExplicit || !indexer) && (indexer ? impl.HasMethod(u.Key, "this", norm) : impl.HasName(u.Key, implName)))
            {
                if (!indexer && !isExplicit) impl.Displaces(u.Key + "|" + implName, acc);
                u.Add(kind, p.Name, sigText, "", "impl");
                continue;
            }
            if (!indexer && !isExplicit && acc.IsVirtual && !acc.IsNewSlot && BaseHasPlainImpl(u.Def, p.Name)) { u.Drop(kind, p.Name, sigText, "base impl"); continue; }
            string name = indexer ? "this" : Meta.Ident(p.Name);
            if (isExplicit)
            {
                var member = indexer ? "this" : Meta.Ident(acc.Overrides[0].Name[4..]);
                if (sig.ExplicitName(acc, member) is not { } en) { u.Drop(kind, p.Name, sigText, sig.Missing!); continue; }
                name = en;
            }
            bool body = true;
            var mods = isExplicit ? "" : sig.Modifiers(acc, u, out body);
            var label = $"{u.Label}.{p.Name}";
            // Vanilla auto-properties are data, as fields are.
            bool auto = body && !indexer && !isExplicit && u.Def.Fields.Any(f => f.Name == $"<{p.Name}>k__BackingField");
            bool real = body && !auto && (u.Included || TypeSelection.IsEngineManaged(u.Def));
            bool Runs(MethodDefinition m) => sel.RunsVanilla(u.Def) || purity.IsPure(m);
            string Accessor(string k, MethodDefinition? m, bool vanilla) =>
                !body || auto ? k + ";" : vanilla && m != null && Runs(m) && bodies.Body(m) is { } b ? k + " " + b : $"{k} {{ throw __rsf.Of(\"{label}\"); }}";
            string Text(bool vanilla)
            {
                var accessors = (p.GetMethod != null ? Accessor("get", p.GetMethod, vanilla) + " " : "")
                    + (p.SetMethod != null && !ty.StartsWith("ref ") ? Accessor("set", p.SetMethod, vanilla) + " " : "");
                var attr = indexer && !isExplicit && p.Name != "Item" ? $"[global::System.Runtime.CompilerServices.IndexerName(\"{p.Name}\")] " : "";
                var paramPart = indexer ? $"[{ps}]" : "";
                return $"{attr}{mods} {ty} {name}{paramPart} {{ {accessors}}}".TrimStart();
            }
            var thrown = Text(false);
            var vanillaText = real ? Text(true) : thrown;
            var it = u.Add(kind, p.Name, sigText, vanillaText, auto ? "data" : vanillaText != thrown ? "body" : "throw");
            if (vanillaText != thrown) it.Fallback = thrown;
            // As fields: `{ get; } = new List<…>()` would otherwise leave HarmonyMod.Hooks null.
            else if (auto && Initializer(u, acc.IsStatic, p.PropertyType, ty, bodies.PropertyInit(p)) is { } init) { it.Text = thrown + " = " + init + ";"; it.Fallback = thrown; }
        }
    }

    bool BaseHasPlainImpl(TypeDefinition d, string name)
    {
        for (var b = d.BaseType == null ? null : sel.Resolve(d.BaseType); b != null; b = b.BaseType == null ? null : sel.Resolve(b.BaseType))
            if (impl.IsPlainProperty(b.FullName, name)) return true;
        return false;
    }

    public void Events(TypeUnit u)
    {
        foreach (var e in u.Def.Events)
        {
            var add = e.AddMethod;
            if (add == null) continue;
            bool isExplicit = Meta.IsExplicit(add);
            if (!isExplicit && !Meta.IsIdent(e.Name)) { u.Drop("event", e.Name, "", "bad name: " + e.Name); continue; }
            if (tn.Render(e.EventType) is not { } ty) { u.Drop("event", e.Name, "", tn.Missing!); continue; }
            if (!isExplicit && impl.HasName(u.Key, e.Name)) { u.Add("event", e.Name, ty, "", "impl"); continue; }
            string name = Meta.Ident(e.Name);
            if (isExplicit)
            {
                if (sig.ExplicitName(add, Meta.Ident(add.Overrides[0].Name[4..])) is not { } en) { u.Drop("event", e.Name, ty, sig.Missing!); continue; }
                name = en;
            }
            bool body = true;
            var mods = isExplicit ? "" : sig.Modifiers(add, u, out body);
            var label = $"{u.Label}.{e.Name}";
            // Field-like events (a backing field of the same name) are plain data, as fields are.
            if (body && !isExplicit && u.Def.Fields.Any(f => f.Name == e.Name)) body = false;
            var text = body
                ? $"{mods} event {ty} {name} {{ add {{ throw __rsf.Of(\"{label}\"); }} remove {{ throw __rsf.Of(\"{label}\"); }} }}"
                : $"{mods} event {ty} {name};";
            u.Add("event", e.Name, ty, text.TrimStart());
        }
    }
}
