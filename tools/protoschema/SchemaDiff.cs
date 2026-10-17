namespace ProtoSchema;

/// <summary>Protocol changelog between two schema.json files: what a client or server must change.</summary>
internal static class SchemaDiff
{
    public static List<string> Compute(SchemaDoc a, SchemaDoc b)
    {
        var lines = new List<string>();
        var am = a.Messages.ToDictionary(m => m.Name);
        var bm = b.Messages.ToDictionary(m => m.Name);
        foreach (var name in am.Keys.Except(bm.Keys).Order(StringComparer.Ordinal)) lines.Add($"- message {name}");
        foreach (var name in bm.Keys.Except(am.Keys).Order(StringComparer.Ordinal))
            lines.Add($"+ message {name} ({bm[name].Fields.Count} fields)");
        foreach (var name in am.Keys.Intersect(bm.Keys).Order(StringComparer.Ordinal))
            lines.AddRange(Fields(am[name], bm[name]).Select(l => $"~ {name}: {l}"));

        var ae = a.Enums.ToDictionary(e => e.Name);
        var be = b.Enums.ToDictionary(e => e.Name);
        foreach (var name in ae.Keys.Except(be.Keys).Order(StringComparer.Ordinal)) lines.Add($"- enum {name}");
        foreach (var name in be.Keys.Except(ae.Keys).Order(StringComparer.Ordinal)) lines.Add($"+ enum {name}");
        foreach (var name in ae.Keys.Intersect(be.Keys).Order(StringComparer.Ordinal))
        {
            var av = ae[name].Values.Select(v => $"{v.Name}={v.Value}").ToHashSet();
            var bv = be[name].Values.Select(v => $"{v.Name}={v.Value}").ToHashSet();
            foreach (var v in av.Except(bv).Order(StringComparer.Ordinal)) lines.Add($"~ enum {name}: - {v}");
            foreach (var v in bv.Except(av).Order(StringComparer.Ordinal)) lines.Add($"~ enum {name}: + {v}");
        }

        var aw = a.Wrappers.Select(w => w.Name).ToHashSet();
        var bw = b.Wrappers.Select(w => w.Name).ToHashSet();
        lines.AddRange(aw.Except(bw).Order(StringComparer.Ordinal).Select(w => $"- wrapper {w}"));
        lines.AddRange(bw.Except(aw).Order(StringComparer.Ordinal).Select(w => $"+ wrapper {w}"));
        return lines;
    }

    private static IEnumerable<string> Fields(MessageDef a, MessageDef b)
    {
        if (a.Kind != b.Kind) yield return $"kind {a.Kind} -> {b.Kind}";
        var af = a.Fields.ToDictionary(f => f.No);
        var bf = b.Fields.ToDictionary(f => f.No);
        foreach (var no in af.Keys.Union(bf.Keys).Order())
        {
            if (!bf.TryGetValue(no, out var nf)) yield return $"- {Describe(af[no])}";
            else if (!af.TryGetValue(no, out var of)) yield return $"+ {Describe(nf)}";
            else if (of != nf) yield return $"{Describe(of)} -> {Describe(nf)}";
        }
    }

    public static string Describe(FieldDef f) =>
        $"{f.No} {f.Name}: {(f.Repeated ? "repeated " : "")}{(f.Required ? "required " : "")}{f.Ref ?? f.Wrapper ?? f.Type}"
        + (f.Ref != null ? $" ({f.Type})" : "") + $" ser={f.Ser} delta={f.Delta}"
        + (f.Reserve is { } r ? $" reserve={r}" : "") + (f.DeltaPrev is { } p ? $" prev={p}" : "") + (f.Default is { } d ? $" default={d}" : "");
}
