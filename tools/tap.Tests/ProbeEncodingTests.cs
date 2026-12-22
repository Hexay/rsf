using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Text.Json;
using Rsf.Tap;
using Xunit;

public interface IOpaque { }

public class Opaque : IOpaque
{
    public int A = 1, B = 2;
}

public struct TwoFields
{
    public int A;
    public Opaque B;
}

public struct Plain
{
    public int A;
    public string B;
    public NetworkableId Id;
    public EntityRef Ref;
}

public struct Wrapped
{
    public UnityEngine.Vector3 V;
}

public class EncodingFixture
{
    public EntityRef Ref = new EntityRef { uid = new NetworkableId(77) }, NoRef;
    public EntityRef<BaseEntity> Typed = new EntityRef<BaseEntity> { uid = new NetworkableId(78) }, NoTyped;
    public EntityRef[] Refs = { new EntityRef { uid = new NetworkableId(5) }, default }, NoRefs;
    public EncryptedValue<ulong> Encrypted = 76561198000000000UL, NoEncrypted;
    public Plain? Plain = new Plain { A = 4 }, NoPlain;
    public Wrapped Wrapped = new Wrapped { V = new UnityEngine.Vector3(1f, 0f, 0f) };
    public UnityEngine.Bounds Bounds = new UnityEngine.Bounds(default, new UnityEngine.Vector3(2f, 0f, 0f));
    public Item Item = new Item { uid = new ItemId(12) }, NoItem;
    public ItemContainer Container = new ItemContainer
    {
        uid = new ItemContainerId(13), capacity = 6,
        itemList = new List<Item> { new Item { uid = new ItemId(21), amount = 3, position = 2, contents = new ItemContainer { uid = new ItemContainerId(22), capacity = 1 } } },
    }, NoContainer;
    public List<Item> Items = new List<Item> { new Item { uid = new ItemId(14) }, null };
    public Network.Networkable Net = new Network.Networkable { ID = new NetworkableId(15) }, NoNet;
    public IOEntity.IORef Io = new IOEntity.IORef { entityRef = new EntityRef { uid = new NetworkableId(16) } }, NoIo;
    public GameObjectRef Unset = new GameObjectRef(), NoPrefab;
    public TwoFields? Struct = new TwoFields { A = 1 }, NoStruct;
    public TwoFields Zeroed;
    public Opaque Class = new Opaque(), NoClass;
    public IOpaque Interface = new Opaque(), NoInterface;
    public Action Delegate = () => { }, NoDelegate;
    public Opaque[] Array = { new Opaque(), null }, NoArray;
    public List<TwoFields> Structs = new List<TwoFields> { default }, NoStructs;
    public Dictionary<int, Opaque> Dict = new Dictionary<int, Opaque> { [1] = new Opaque(), [2] = null }, NoDict;
    public string Text = "", NoText;
    /// Killed: `net` is gone, the object is not.
    public BaseEntity Entity = (BaseEntity)RuntimeHelpers.GetUninitializedObject(typeof(BaseEntity)), NoEntity;
    public static Opaque Static = new Opaque(), NoStatic;
    public static int StaticThrows => throw new InvalidOperationException();
    public int Throws => throw new InvalidOperationException();

    public Opaque Returns(int x) => x > 0 ? Class : null;

    public void TakesNothing(int x) { }

    public void TakesForms(Item item, EntityRef r, NetworkableId id, Opaque none) { }

    public void TakesItems(Item item, ItemContainer container, ItemDefinition none, Opaque lost, Action noCall, out int left) => left = 1;

    public int Fails(int x) => throw new InvalidOperationException();
}

/// Every record tells a value the tap can't write from a null.
public class ProbeEncodingTests : ArmedTap
{
    private static string Lost(string type, string why = null) =>
        why == null ? $"{{\"$unrecorded\":\"{type}\"}}" : $"{{\"$unrecorded\":\"{type}\",\"why\":\"{why}\"}}";

    private const string One = "[\"0x3f800000\",\"0x00000000\",\"0x00000000\"]", Zero = "[\"0x00000000\",\"0x00000000\",\"0x00000000\"]";

    private static readonly Dictionary<string, string> State= new Dictionary<string, string>
    {
        ["Ref"] = "77", ["NoRef"] = "0",
        ["Typed"] = "78", ["NoTyped"] = "0",
        ["Refs"] = "[5,0]", ["NoRefs"] = "null",
        ["Encrypted"] = "76561198000000000", ["NoEncrypted"] = "0",
        ["Plain"] = "{\"A\":4,\"B\":null,\"Id\":0,\"Ref\":0}", ["NoPlain"] = "null",
        ["Wrapped"] = One, ["Bounds"] = $"{{\"center\":{Zero},\"extents\":{One}}}",
        ["Item"] = "12", ["NoItem"] = "null", ["NoContainer"] = "null", ["Items"] = "[14,null]",
        ["Container"] = "{\"uid\":13,\"capacity\":6,\"flags\":0,\"items\":[{\"uid\":21,\"info\":null,\"amount\":3,\"position\":2,\"_condition\":\"0x00000000\","
            + "\"_maxCondition\":\"0x42c80000\",\"flags\":0,\"skin\":0,\"contents\":{\"uid\":22,\"capacity\":1,\"flags\":0,\"items\":[]}}]}",
        ["Net"] = "15", ["NoNet"] = "null", ["Io"] = "16", ["NoIo"] = "null", ["Unset"] = "\"\"", ["NoPrefab"] = "null",
        ["Struct"] = Lost("TwoFields"), ["NoStruct"] = "null", ["Zeroed"] = Lost("TwoFields"),
        ["Class"] = Lost("Opaque"), ["NoClass"] = "null",
        ["Interface"] = Lost("Opaque"), ["NoInterface"] = "null",
        ["Delegate"] = Lost("System.Action"), ["NoDelegate"] = "null",
        ["Array"] = $"[{Lost("Opaque")},null]", ["NoArray"] = "null",
        ["Structs"] = $"[{Lost("TwoFields")}]", ["NoStructs"] = "null",
        ["Dict"] = $"{{\"1\":{Lost("Opaque")},\"2\":null}}", ["NoDict"] = "null",
        ["Text"] = "\"\"", ["NoText"] = "null",
        ["Entity"] = Lost("BaseEntity", "no net id"), ["NoEntity"] = "null",
        ["Class.A"] = "1", ["NoClass.A"] = "null",
        ["Array.*.A"] = "[1,null]", ["Array.5"] = "null",
        ["Class.0"] = Lost("Opaque", "no list"), ["Class.*"] = Lost("Opaque", "no collection"),
        ["Throws"] = Lost("EncodingFixture", "Throws threw InvalidOperationException"),
        ["NoSuchMember"] = Lost("EncodingFixture", "no member NoSuchMember"),
    };

    private static readonly Dictionary<string, string> Statics = new Dictionary<string, string>
    {
        ["EncodingFixture.Static"] = Lost("Opaque"), ["EncodingFixture.NoStatic"] = "null",
        ["EncodingFixture.StaticThrows"] = Lost("EncodingFixture", "StaticThrows threw InvalidOperationException"),
    };

    private static string Keys(IEnumerable<string> keys) => "[" + string.Join(", ", keys.Select(k => $"\"{k}\"")) + "]";

    public ProbeEncodingTests() => Arm(5, $@"
        [[probe]]
        fn = ""EncodingFixture.TakesItems""
        state = [""uid""]
        [[probe]]
        fn = ""EncodingFixture.TakesForms""
        [[probe]]
        fn = ""EncodingFixture.Returns""
        ret = true
        state = {Keys(State.Keys)}
        statics = {Keys(Statics.Keys)}
        [[probe]]
        fn = ""EncodingFixture.TakesNothing""
        args = [""x"", ""y""]
        watch = [""NoText"", ""Delegate""]
        [[probe]]
        fn = ""EncodingFixture.Fails""
        ret = true");

    [Fact]
    public void ArgsWithAFormAreRecorded()
    {
        var f = new EncodingFixture();
        f.TakesForms(f.Item, f.Ref, new NetworkableId(9), f.Class);
        Assert.Equal(new Dictionary<string, string> { ["item"] = "12", ["r"] = "77", ["id"] = "9" }, Raw(Assert.Single(Records()).GetProperty("v")));
    }

    /// The bench finds an item arg by uid among the record's nodes (rsf-server vector/items.rs).
    [Fact]
    public void ItemArgsNameNodesOfTheRecord()
    {
        var box = new ItemContainer { uid = new ItemContainerId(31), capacity = 6, itemList = new List<Item>() };
        var item = new Item { uid = new ItemId(32), amount = 5, position = 3, parent = box };
        box.itemList.Add(item);
        new EncodingFixture().TakesItems(item, box, null, new Opaque(), null, out _);
        var r = Assert.Single(Records());
        Assert.Empty(Warnings);
        Assert.Equal(new Dictionary<string, string> { ["item"] = "{\"item\":32}", ["container"] = "{\"container\":31}", ["none"] = "null", ["lost"] = Lost("Opaque"), ["noCall"] = "null" }, Raw(r.GetProperty("v")));
        var nodes = r.GetProperty("pre").GetProperty("nodes").EnumerateArray().Skip(1).ToDictionary(n => n.GetProperty("type").GetString(), n => Raw(n.GetProperty("v")));
        Assert.Equal(("32", "5", "3", "0", "null"), (nodes["Item"]["uid"], nodes["Item"]["amount"], nodes["Item"]["position"], nodes["Item"]["flags"], nodes["Item"]["info"]));
        Assert.Equal(("31", "6"), (nodes["ItemContainer"]["uid"], nodes["ItemContainer"]["capacity"]));
        Assert.DoesNotContain(nodes.Values.SelectMany(n => n.Values), v => v.Contains("$unrecorded"));
    }

    [Fact]
    public void AClimatesOwnPresetIsItsNumbers()
    {
        var p = (WeatherPreset)RuntimeHelpers.GetUninitializedObject(typeof(WeatherPreset));
        p.Rain = 1f;
        // its type is in an assembly the tests don't reference
        var clouds = typeof(WeatherPreset).GetField("Clouds");
        var c = RuntimeHelpers.GetUninitializedObject(clouds.FieldType);
        clouds.FieldType.GetField("Size").SetValue(c, 1f);
        clouds.SetValue(p, c);
        var sb = new System.Text.StringBuilder();
        ProbeValue.Append(sb, p);
        var v = JsonDocument.Parse(sb.ToString()).RootElement;
        Assert.Equal(-1, v.GetProperty("preset").GetInt32());
        Assert.Equal("0x3f800000", v.GetProperty("Rain").GetString());
        Assert.Equal("0x3f800000", v.GetProperty("Clouds.Size").GetString());
        Assert.Equal("0x00000000", v.GetProperty("AridFogMults").GetProperty("LightBoostMult").GetString());
    }

    private static string Json(object o)
    {
        var sb = new System.Text.StringBuilder();
        ProbeValue.Append(sb, o);
        return sb.ToString();
    }

    /// A handle keeps its marker, so it proves nothing, and says whether it is set.
    [Fact]
    public void AHandleSaysOnlyWhetherItIsSet()
    {
        Assert.Equal("{\"$unrecorded\":\"System.Reflection.Pointer\",\"set\":true}", Json(new IntPtr(0x1234)));
        Assert.Equal("{\"$unrecorded\":\"System.Reflection.Pointer\",\"set\":false}", Json(IntPtr.Zero));
    }

    [Fact]
    public void ALongByteArrayIsItsDigest()
    {
        Assert.Equal("[0,0]", Json(new byte[2]));
        Assert.Equal("{\"len\":1024,\"md5\":\"0f343b0931126a20f133d67c2b018a3b\"}", Json(new byte[1024]));
    }

    [Fact]
    public void StructsOfTheSecondRecording()
    {
        const string x = "[\"0x3f800000\",\"0x00000000\",\"0x00000000\"]", zero = "[\"0x00000000\",\"0x00000000\",\"0x00000000\"]";
        var right = new UnityEngine.Vector3(1f, 0f, 0f);
        Assert.Equal("{\"position\":" + x + ",\"velocity\":null,\"entity\":null,\"hitInfo\":null}", Json(new Rust.Ai.Gen2.FSMPayload { position = right }));
        Assert.Equal("{\"position\":" + x + ",\"normal\":" + zero + ",\"distance\":\"0x3f800000\",\"mask\":4,\"hit\":true}",
            Json(new Rust.Ai.Gen2.Nav.NavHit { position = new Rust.Ai.Gen2.Nav.NavVector3(right), distance = 1f, mask = 4, hit = true }));
        Assert.Equal("{\"scanRadius\":\"0x3f800000\",\"speedMultiplier\":\"0x40000000\",\"timeBetweenBursts\":\"0x00000000\",\"applyAimError\":true}",
            Json(new SamSite.SamTargetType(1f, 2f, 0f)));
        var timed = Json(new TimeCachedValue<float> { refreshCooldown = 1f, updateValue = () => 3f });
        Assert.Contains("\"refreshCooldown\":\"0x3f800000\"", timed);
        Assert.Contains("\"cachedValue\":\"0x00000000\"", timed);
        Assert.DoesNotContain("updateValue", timed);
    }

    private static Dictionary<string, string> Raw(JsonElement o) => o.EnumerateObject().ToDictionary(p => p.Name, p => p.Value.GetRawText());

    [Fact]
    public void NullMeansNull()
    {
        var f = new EncodingFixture();
        f.Returns(1);
        f.Returns(0);
        var rs = Records();
        Assert.Empty(Warnings);
        Assert.Equal(new[] { Lost("Opaque"), "null" }, rs.Select(r => r.GetProperty("v").GetProperty("ret").GetRawText()));
        foreach (var r in rs)
        {
            Assert.Equal(3, r.GetProperty("enc").GetInt32());
            Assert.Equal(JsonValueKind.Null, r.GetProperty("ent").ValueKind);
            foreach (var side in new[] { "pre", "post" })
            {
                Assert.Equal(State, Raw(r.GetProperty(side).GetProperty("nodes")[0].GetProperty("v")));
                Assert.Equal(Statics, Raw(r.GetProperty(side).GetProperty("s")));
            }
        }
    }

    [Fact]
    public void ArgsWatchesAndThrows()
    {
        var f = new EncodingFixture();
        f.TakesNothing(3);
        Assert.Throws<InvalidOperationException>(() => f.Fails(1));
        var rs = Records();
        Assert.Equal(new Dictionary<string, string>
        {
            ["x"] = "3", ["y"] = Lost("EncodingFixture.TakesNothing", "no param y"),
            ["NoText"] = "null", ["Delegate"] = Lost("System.Action"),
        }, Raw(rs[0].GetProperty("v")));
        Assert.True(rs[1].GetProperty("threw").GetBoolean());
    }

    [Fact]
    public void SummaryCountsThemByType()
    {
        long Count()
        {
            var s = JsonDocument.Parse(ProbeTap.Summary()).RootElement;
            Assert.Equal(3, s.GetProperty("enc").GetInt32());
            return s.GetProperty("unrecorded").TryGetProperty("System.Action", out var n) ? n.GetInt64() : 0;
        }
        var before = Count();
        new EncodingFixture().TakesNothing(3);
        Assert.Equal(before + 1, Count());
    }
}
