using Rsre.Emit;
using Xunit;
using Xunit.Abstractions;

namespace Rsre.Tests;

/// <summary>The emitter on EmitFixtures.cs shapes: each translates with no <c>todo!</c> and in the exact form DESIGN.md gives.</summary>
public class EmitTests(ITestOutputHelper log)
{
    private const string Asm = "Rsre.Tests";
    private static readonly IlAstLoader Loader = new(Path.GetDirectoryName(typeof(EmitTests).Assembly.Location)!, Asm,
        Path.GetDirectoryName(typeof(object).Assembly.Location)!);

    private static readonly UnityMap Unity = new([
        ("UnityEngine.Vector3::op_Addition(UnityEngine.Vector3,UnityEngine.Vector3)", new UnityFn("rsf_unity::unity::add_v", 2, [false, false], "test")),
        ("UnityEngine.Ray::.ctor(UnityEngine.Vector3,UnityEngine.Vector3)", new UnityFn("rsf_unity::unity::structs::ray", 2, [false, false], "test")),
        ("UnityEngine.Ray::get_origin()", new UnityFn("rsf_unity::unity::structs::ray_origin", 1, [false], "test")),
        ("UnityEngine.Bounds::get_min()", new UnityFn("rsf_unity::unity::structs::bounds_min", 1, [false], "test")),
        ("UnityEngine.Bounds::set_min(UnityEngine.Vector3)", new UnityFn("rsf_unity::unity::structs::set_bounds_min", 2, [true, false], "test")),
    ]);

    private static readonly FieldAlias Alias = new(Path.GetDirectoryName(typeof(EmitTests).Assembly.Location)!);

    private (string Code, List<string> Todos, string Traits) Emit(string method)
    {
        var token = typeof(EmitFixtures.Shapes).GetMethod(method)!.MetadataToken;
        var traits = new TraitSet();
        var tr = new Translator(traits, Unity, Loader.TypeSystem(Asm), _ => true, Alias);
        var code = tr.Translate(Loader.Load(Asm, token), Loader.Method(Asm, token), "");
        log.WriteLine(code);
        return (code, tr.Todos, traits.Render());
    }

    private (string Code, string Traits) Clean(string method)
    {
        var (code, todos, traits) = Emit(method);
        Assert.Empty(todos);
        return (code, traits);
    }

    [Fact]
    public void Null_conditional_chain_breaks_out_with_the_null_of_its_type()
    {
        var (code, _) = Clean("Coalesce");
        Assert.Matches(@"'n\d+: \{ Some\(", code);
        Assert.Matches(@"break 'n\d+ None", code);
        Assert.Contains("None => 7i32", code);
        Assert.False(code.Contains('\u0001'), "an unfilled null hole");
        var (call, _) = Clean("ConditionalCall");
        Assert.Matches(@"break 'n\d+ \(\)", call);
    }

    [Fact]
    public void Lifted_operators_follow_csharp_null_rules()
    {
        var (eq, _) = Clean("LiftedEq");
        Assert.Contains("(None, None) => true, _ => false", eq);
        var (add, _) = Clean("LiftedAdd");
        Assert.Contains("_ => None", add);
        Assert.Contains("wrapping_add", add);
        // a lifted f32 product rounds where Nullable<float> stores it
        var (mul, _) = Clean("LiftedFloat");
        Assert.Matches(@"Some\(\(\(\(\w+ as f64\) \* \(\w+ as f64\)\) as f32\)\)", mul);
        var (or, _) = Clean("ValueOr");
        Assert.Contains("{ Some(t0) => t0, None => 5i32 }", or);
        Assert.Contains(".is_some()", or);
    }

    [Fact]
    public void Boxing_names_the_boxed_type()
    {
        Assert.Contains("box_(\"System.Int32\", v)", Clean("BoxInt").Code);
        Assert.Contains("box_(\"EmitFixtures.Grade\", g)", Clean("BoxEnum").Code);
        Assert.Contains("cx.unbox::<i32>(\"System.Int32\", o)", Clean("Unbox").Code);
    }

    [Fact]
    public void Array_initializer_allocates_then_stores_each_element()
    {
        var (code, traits) = Clean("Array3");
        Assert.Contains("new_arr(\"System.String\", 3i32)", code);
        Assert.Contains("fn Arr_System_String__set(&mut self, a: Self::R, i: i32, v: Self::R)", traits);
        // `ldelem.ref` names no element type: the array's own type does
        Assert.Contains("cx.Arr_EmitFixtures_Item__get(items, 1i32)", Clean("SecondAmount").Code);
    }

    [Fact]
    public void A_captured_local_is_a_shared_cell_and_the_lambda_a_boxed_closure()
    {
        var (code, traits) = Clean("Counter");
        Assert.Contains("std::rc::Rc::new(std::cell::Cell::new(0i32))", code);
        Assert.Contains("let n = n.clone();", code);
        Assert.Contains("Box::new(move |cx: &mut C, mut x: i32|", code);
        Assert.Contains("n.set(", code);
        Assert.Contains("fn System_Action_System_Int32__closure(&mut self, f: Box<dyn FnMut(&mut Self, i32)>) -> Self::R", traits);
        // a parameter nobody stores is captured by copy
        var (above, _) = Clean("Above");
        Assert.DoesNotContain("Cell", above);
        Assert.Contains("-> bool", above);
    }

    [Fact]
    public void A_struct_field_store_writes_the_new_struct_back()
    {
        var (code, traits) = Clean("SetStructField");
        Assert.Contains("fn set_EmitFixtures_Id__Value(&mut self, this: Self::R, v: u64) -> Self::R", traits);
        Assert.Contains("let s = { let t1 = cx.EmitFixtures_Item__uid(i); cx.set_EmitFixtures_Id__Value(t1, v) }; cx.set_EmitFixtures_Item__uid(i, s)", code);
        Assert.Contains("cx.default_of(\"EmitFixtures.Id\")", Clean("DefaultId").Code);
    }

    [Fact]
    public void Constrained_calls_box_unless_the_value_type_overrides()
    {
        // the enum has no ToString of its own: the IL boxes, then calls Object.ToString virtually
        var (grade, gt) = Clean("GradeName");
        Assert.Contains("let t0 = cx.box_(\"EmitFixtures.Grade\", g); cx.System_Object__ToString(t0)", grade);
        Assert.Contains("virtual call `System.Object.ToString()`", gt);
        // Int32 overrides ToString: called on the value
        var (ic, it) = Clean("IntName");
        Assert.Contains("cx.System_Int32__ToString__0(v)", ic);
        Assert.Contains("fn System_Int32__ToString__0(&mut self, this: i32)", it);
    }

    [Fact]
    public void Unity_values_use_rsf_unity_and_compound_operators_write_back()
    {
        var (move, _) = Clean("MoveBy");
        Assert.Contains("rsf_unity::unity::add_v(", move);
        Assert.Contains("set_EmitFixtures_Item__pos", move);
        // the getter's receiver is the address of a temporary
        Assert.Contains("ray_origin({ let mut t0 = rsf_unity::unity::structs::ray(a, b); t0 })", Clean("RayOrigin").Code);
    }

    [Fact]
    public void Property_pattern_tests_after_the_type_check()
    {
        var (code, _) = Clean("PropertyPattern");
        Assert.Contains("({ item = cx.isinst(o, \"EmitFixtures.Item\"); item != C::null() } && (cx.EmitFixtures_Item__amount(item) > 3i32))", code);
    }

    [Fact]
    public void An_f32_local_store_rounds_and_the_sum_stays_wide()
    {
        var (code, _) = Clean("StoreRounds");
        Assert.Contains("num = (((a as f64) * (b as f64)) as f32);", code);
        Assert.Contains("return (((num as f64) + (a as f64)) as f32);", code);
    }

    [Fact]
    public void An_inline_field_store_yields_the_stored_value()
    {
        var (cached, _) = Clean("Cached");
        Assert.Contains("if t0 != C::null() { t0 } else { { let t1 = cx.EmitFixtures_Item__new(); cx.set_EmitFixtures_Shapes___cached(t1); t1 } }", cached);
        var (chain, _) = Clean("ChainStore");
        Assert.Matches(@"\{ let (t\d+) = \(\(\(x as f64\) \* \(2(\.0)?f32 as f64\)\) as f32\); cx\.set_EmitFixtures_Item__health\(i, \1\); \1 \}", chain);
    }

    [Fact(Timeout = 20000)]
    public async Task A_deep_or_chain_translates_in_linear_time()
    {
        await Task.Yield();
        var code = Clean("DeepOr").Code;
        Assert.Equal(29, code.Split(" || ").Length - 1);
    }

    [Fact]
    public void Out_local_is_a_mut_borrow()
    {
        Assert.Contains("TryGetValue(d, 1i32, &mut value)", Clean("ByRefLocal").Code);
    }

    [Fact]
    public void A_managed_math_helper_is_called_as_an_emitted_fn()
    {
        Assert.Contains("emit_Mathx__Twice(cx, x)", Clean("Helper").Code);
    }

    [Fact]
    public void Catch_clauses_test_the_vanilla_exception_type()
    {
        var code = Clean("Guarded").Code;
        Assert.Contains("rsf_emit::rt::try_(", code);
        Assert.Contains("== \"vanilla throws: System.InvalidOperationException\"", code);
    }

    [Fact]
    public void A_by_ref_field_is_copied_only_when_the_callee_cant_reach_it()
    {
        var code = Clean("BumpAmount").Code;
        Assert.Matches(@"let mut (t\d+) = cx\.EmitFixtures_Item__amount\(i\);.*&mut \1\).*cx\.set_EmitFixtures_Item__amount\(i, \1\)", code);
        Assert.Contains("by-ref argument LdFlda", Emit("BumpAliased").Todos);
    }

    [Fact]
    public void Compound_assignment_to_a_unity_property_sets_a_copy_and_stores_it_back()
    {
        Assert.Contains("set_bounds_min(&mut s, t1); b = s", Clean("Shift").Code);
    }

    [Fact]
    public void Params_mathf_min_loops_over_the_array()
    {
        var (code, traits) = Clean("MinOf");
        Assert.Contains("cx.len(", code);
        Assert.Contains("fn Arr_System_Int32__get(", traits);
    }
}
