using Mono.Cecil;

namespace StandinGen;

enum ItemKind { Type, Base, Member }

/// One droppable piece of emitted source: a type, a base-list entry or a member.
sealed class Item
{
    public required ItemKind Kind;
    public required TypeUnit Unit;
    public required string MemberKind;
    public required string Name;
    public string Sig = "";
    public string Text = "";
    /// throw | data | body | impl (body = decompiled vanilla code; impl = hand-written in dotnet/Standin/Impl, not emitted).
    public string Status = "throw";
    /// Text to fall back to when a decompiled body fails to compile (see Compiler.Fix).
    public string? Fallback;
    public string? BodyError;
    public string? Dropped;
}

/// A mirrored type and everything emitted for it.
sealed class TypeUnit
{
    public required TypeDefinition Def;
    public required string Origin;
    public required string Name;
    public string Key => Def.FullName;
    public string Label => Meta.Label(Def);
    public bool Included => TypeSelection.IsIncluded(Origin);
    public TypeUnit? Parent;
    public string Kind = "class";
    public string Mods = "public";
    public string Tail = "";
    public string Constraints = "";
    public string DelegateText = "";
    public readonly List<Item> Bases = [];
    public bool HasBaseClass;
    public bool MirroredBase;
    public string? ExternalBaseCall;
    public bool ForceAbstract;
    public readonly List<Item> Members = [];
    public readonly List<TypeUnit> Nested = [];
    public readonly List<string> Notes = [];
    public Item Self = null!;

    public bool Dropped => Self.Dropped != null || (Parent?.Dropped ?? false);

    public TypeUnit Top => Parent?.Top ?? this;

    public Item Add(string kind, string name, string sig, string text, string status = "throw")
    {
        var it = new Item { Kind = ItemKind.Member, Unit = this, MemberKind = kind, Name = name, Sig = sig, Text = text, Status = status };
        Members.Add(it);
        return it;
    }

    public void Drop(string kind, string name, string sig, string reason) =>
        Members.Add(new Item { Kind = ItemKind.Member, Unit = this, MemberKind = kind, Name = name, Sig = sig, Dropped = reason });

    public string Header() =>
        (ForceAbstract ? Mods.Replace(" sealed", "").Replace("public", "public abstract") : Mods) + " " + Tail;

    /// Constructor initializer for the hidden Chain ctor (chain) or a mirrored ctor; see Rsf.Standin.Chain.
    public string BaseCall(bool chain)
    {
        if (!HasBaseClass || Bases[0].Dropped != null) return "";
        if (MirroredBase) return chain ? " : base(_)" : " : base(default(global::Rsf.Standin.Chain))";
        return ExternalBaseCall ?? "";
    }
}
