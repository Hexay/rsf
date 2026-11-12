using Mono.Cecil;

namespace StandinGen;

/// Fields (as properties), constants, enum members, properties, indexers and events.
/// Fields of UnityEngine.Object-derived types throw (their state lives in the ECS); fields of every other type
/// are plain data and stay fields.
sealed class DataEmit(Signatures sig, TypeNames tn, TypeSelection sel, ImplIndex impl)
{
    public void Fields(TypeUnit u)
    {
        var events = u.Def.Events.Select(e => e.Name).ToHashSet();
        bool unityObject = sel.IsUnityObject(u.Def);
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
            var label = $"{u.Label}.{f.Name}";
            var st = f.IsStatic ? " static" : "";
            if (unityObject) u.Add(kind, f.Name, ty, $"public{st} {ty} {name} {{ get {{ throw __rsf.Get(\"{label}\"); }} set {{ throw __rsf.Set(\"{label}\"); }} }}");
            // A real field, not an auto-property: plugins pass vanilla fields by ref/out.
            else u.Add(kind, f.Name, ty, $"public{st} {ty} {name};", "data");
        }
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
                u.Add(kind, p.Name, sigText, "", "impl");
                continue;
            }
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
            // Vanilla auto-properties of plain data types are data, as fields are.
            bool auto = body && !indexer && !isExplicit && !sel.IsUnityObject(u.Def)
                && u.Def.Fields.Any(f => f.Name == $"<{p.Name}>k__BackingField");
            string Accessor(string k) => body && !auto ? $"{k} {{ throw __rsf.Of(\"{label}\"); }}" : k + ";";
            var accessors = (p.GetMethod != null ? Accessor("get") + " " : "") + (p.SetMethod != null && !ty.StartsWith("ref ") ? Accessor("set") + " " : "");
            var attr = indexer && !isExplicit && p.Name != "Item" ? $"[global::System.Runtime.CompilerServices.IndexerName(\"{p.Name}\")] " : "";
            var paramPart = indexer ? $"[{ps}]" : "";
            u.Add(kind, p.Name, sigText, $"{attr}{mods} {ty} {name}{paramPart} {{ {accessors}}}".TrimStart(), auto ? "data" : "throw");
        }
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
            var text = body
                ? $"{mods} event {ty} {name} {{ add {{ throw __rsf.Of(\"{label}\"); }} remove {{ throw __rsf.Of(\"{label}\"); }} }}"
                : $"{mods} event {ty} {name};";
            u.Add("event", e.Name, ty, text.TrimStart());
        }
    }
}
