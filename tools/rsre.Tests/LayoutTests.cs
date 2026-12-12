using Mono.Cecil;
using Rsre.Layouts;
using Xunit;

namespace Rsre.Tests;

public class LayoutTests
{
    private static readonly LayoutFile File = Load();

    private static LayoutFile Load()
    {
        using var module = ModuleDefinition.ReadModule(typeof(LayoutTests).Assembly.Location);
        return LayoutCommand.Build("0", "", [module]);
    }

    private static string Row(LayoutField f) => $"{f.Name}:{f.Kind}:{f.Tree}:{f.Seq ?? "-"}:{f.Attr ?? "-"}";

    [Fact]
    public void Fields_follow_unity_rules_base_class_first()
    {
        var thing = File.Scripts["LayoutFixtures.Thing"];
        Assert.Equal("MonoBehaviour", thing.Kind);
        Assert.Equal(["LayoutFixtures.BaseThing`1"], thing.Bases);
        Assert.Equal(
        [
            "first:enum:UInt8:-:-",
            "hidden:prim:int:-:SerializeField",
            "ints:prim:int:array:-",
            "ranges:struct:Range:list:-",
            "go:pptr:PPtr<$GameObject>:-:-",
            "self:pptr:PPtr<$Thing>:-:-",
            "pos:builtin:Vector3f:-:-",
            "iface:ref:managedReference:-:SerializeReference",
            "slot:struct:Slot`1:-:-",
            "mask:enum:int:-:-",
            "<Auto>k__BackingField:prim:int:-:SerializeField",
        ], thing.Fields.Select(Row));
        Assert.Equal("LayoutFixtures.BaseThing`1", thing.Fields[0].Decl);
        Assert.Null(thing.Fields[2].Decl);
    }

    [Fact]
    public void Nested_types_and_enums_are_listed_once_with_generic_arguments_applied()
    {
        Assert.Equal(["min:prim:float:-:-", "max:prim:float:-:-"], File.Types["LayoutFixtures.Range"].Select(Row));
        var slot = File.Types["LayoutFixtures.Slot`1<System.Int32>"];
        Assert.Equal(["value:prim:int:-:-", "children:struct:Slot`1:list:-"], slot.Select(Row));
        Assert.DoesNotContain("LayoutFixtures.Unmarked", File.Types.Keys);

        var rarity = File.Enums["LayoutFixtures.Rarity"];
        Assert.Equal(("System.Byte", false, 5L), (rarity.Underlying, rarity.Flags, rarity.Values["Common"]));
        Assert.True(File.Enums["LayoutFixtures.Mask"].Flags);
    }

    [Fact]
    public void Only_top_level_closed_script_types_are_scripts()
    {
        Assert.Equal("ScriptableObject", File.Scripts["LayoutFixtures.Data"].Kind);
        Assert.DoesNotContain(File.Scripts.Keys, k => k.Contains("Generic") || k.Contains("Inner") || k.Contains("BaseThing"));
    }
}
