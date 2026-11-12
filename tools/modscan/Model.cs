namespace Modscan;

public enum Layer { Oxide, Game, Unity, Bcl, Lib }

/// One API item (type or member) as one mod uses it.
public sealed class Use
{
    public Layer Layer { get; set; }
    public string Kind { get; set; } = "";
    public int Refs { get; set; }
    public int FieldWrites { get; set; }
    public int PropertySets { get; set; }
    public int RefOut { get; set; }
    public bool Inaccessible { get; set; }
}

public sealed record ReflectionUse(string Api, string? Target, Layer? TargetLayer);

public sealed record HookImpl(string Name, string Source);

public sealed class Patch
{
    public string Target { get; set; } = "";
    public Layer? TargetLayer { get; set; }
    public bool TargetExists { get; set; }
    public string Kind { get; set; } = "";
    public string Style { get; set; } = "";
    public bool PrefixSkips { get; set; }
    public bool UsesResult { get; set; }
    public bool RefArgs { get; set; }
    public int PrivateFieldInjections { get; set; }
}

public sealed class ModRecord
{
    public string Name { get; set; } = "";
    public string Group { get; set; } = "";
    public int Files { get; set; }
    public int Loc { get; set; }
    public int Errors { get; set; }
    public Dictionary<string, int> ErrorCodes { get; set; } = [];
    public SortedDictionary<string, Use> Uses { get; set; } = new(StringComparer.Ordinal);
    public List<HookImpl> Hooks { get; set; } = [];
    public List<ReflectionUse> Reflection { get; set; } = [];
    public int NonPublicFlags { get; set; }
    public List<Patch> Patches { get; set; } = [];
}
