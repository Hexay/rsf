using Mono.Cecil;

namespace StandinGen;

/// Builds a TypeUnit (header, base list, members) for every selected type and nests them.
sealed class TypeEmit
{
    readonly TypeSelection sel;
    readonly TypeNames tn;
    readonly Signatures sig;
    readonly MemberEmit methods;
    readonly DataEmit data;
    public readonly List<TypeUnit> Top = [];
    public readonly List<TypeUnit> All = [];

    public TypeEmit(TypeSelection sel, ImplIndex impl, Bodies bodies)
    {
        this.sel = sel;
        tn = new TypeNames(k => sel.Emit.Contains(k) || sel.Ext.Has(k));
        sig = new Signatures(tn, sel);
        var purity = new Purity(sel, impl);
        methods = new MemberEmit(sig, impl, sel, bodies, purity);
        data = new DataEmit(sig, tn, sel, impl, bodies, purity);
    }

    public void Build()
    {
        var byKey = new Dictionary<string, TypeUnit>(StringComparer.Ordinal);
        foreach (var d in sel.Order)
        {
            var u = Unit(d);
            byKey[d.FullName] = u;
            All.Add(u);
        }
        foreach (var u in All)
        {
            if (u.Def.DeclaringType is { } p) { u.Parent = byKey[p.FullName]; u.Parent.Nested.Add(u); }
            else Top.Add(u);
        }
    }

    TypeUnit Unit(TypeDefinition d)
    {
        var u = new TypeUnit { Def = d, Origin = TypeSelection.Asm(d), Name = Meta.Ident(Meta.StripArity(d.Name)) };
        u.Self = new Item { Kind = ItemKind.Type, Unit = u, MemberKind = "type", Name = d.FullName };
        u.Kind = Meta.KindOf(d);
        var own = d.GenericParameters.Skip(d.DeclaringType?.GenericParameters.Count ?? 0).ToList();
        var gps = Signatures.GenericParams(own, u.Kind is "interface" or "delegate");
        var lost = new List<string>();
        u.Constraints = sig.Constraints(own, lost);
        foreach (var l in lost) u.Notes.Add("constraint dropped: " + l);

        switch (u.Kind)
        {
            case "delegate": Delegate(u, gps); return u;
            case "enum":
                var under = tn.Render(d.Fields.First(f => f.Name == "value__").FieldType);
                u.Mods = Meta.HasAttr(d, "FlagsAttribute") ? "[global::System.Flags] public" : "public";
                u.Tail = $"enum {u.Name} : {under}";
                data.Fields(u);
                return u;
            case "interface": u.Tail = $"unsafe partial interface {u.Name}{gps}"; break;
            case "struct":
                u.Tail = $"unsafe {(Meta.HasAttr(d, "IsByRefLikeAttribute") ? "ref " : "")}partial struct {u.Name}{gps}";
                break;
            default:
                u.Mods = d.IsAbstract && d.IsSealed ? "public static" : d.IsAbstract ? "public abstract" : d.IsSealed ? "public sealed" : "public";
                u.Tail = $"unsafe partial class {u.Name}{gps}";
                BaseClass(u);
                break;
        }
        foreach (var i in d.Interfaces) AddBase(u, i.InterfaceType, "interface");
        data.Fields(u);
        data.Properties(u);
        data.Events(u);
        methods.Methods(u);
        return u;
    }

    void BaseClass(TypeUnit u)
    {
        var b = u.Def.BaseType;
        if (b == null || b.FullName == "System.Object") return;
        u.HasBaseClass = true;
        if (!AddBase(u, b, "base")) return;
        var key = (b is GenericInstanceType g ? g.ElementType : b).FullName;
        if (sel.Emit.Contains(key)) u.MirroredBase = true;
        else u.ExternalBaseCall = sel.Ext.BaseCall(b, tn);
    }

    bool AddBase(TypeUnit u, TypeReference r, string kind)
    {
        var text = tn.Render(r);
        var it = new Item { Kind = ItemKind.Base, Unit = u, MemberKind = kind, Name = r.FullName, Text = text ?? "" };
        if (text == null) it.Dropped = tn.Missing;
        u.Bases.Add(it);
        return text != null;
    }

    void Delegate(TypeUnit u, string gps)
    {
        var inv = u.Def.Methods.First(m => m.Name == "Invoke");
        var ps = sig.Params(inv.Parameters, false, []);
        var ret = ps == null ? null : sig.Return(inv.ReturnType);
        if (ps == null || ret == null) { u.Self.Dropped = "delegate signature: " + sig.Missing; return; }
        u.DelegateText = $"public unsafe delegate {ret} {u.Name}{gps}({ps}){u.Constraints};";
    }
}
