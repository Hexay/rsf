namespace Rsre;

/// <summary>A method's parameter names in order (the vanilla probe records args by them).</summary>
internal sealed record ParamNamesRow(string Key, string Names) : IRow
{
    public string Text() => $"{Key}\t{Names}";
}

internal static class ParamNames
{
    /// <summary><c>xref param-names</c>: every method with parameters, by index key.</summary>
    public static List<IRow> All(LoadedBuild b) =>
        b.Methods.Where(m => m.HasParameters)
            .Select(m => (b.KeyOf(m), string.Join(',', m.Parameters.Select(p => p.Name))))
            .Distinct()
            .OrderBy(r => r.Item1, StringComparer.Ordinal)
            .Select(r => (IRow)new ParamNamesRow(r.Item1, r.Item2))
            .ToList();
}
