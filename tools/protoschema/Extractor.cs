using System.Security.Cryptography;
using Mono.Cecil;

namespace ProtoSchema;

/// <summary>Builds a <see cref="SchemaDoc"/> from Rust.Data.dll. Rules: README.md.</summary>
internal sealed class Extractor
{
    private const string IProto = "SilentOrbit.ProtocolBuffers.IProto";
    private readonly Dictionary<string, TypeDefinition> _messages = new();
    private readonly Dictionary<string, TypeDefinition> _codecs = new();
    private readonly Dictionary<string, EnumDef> _enums = new();
    private readonly Dictionary<string, WrapperDef> _wrappers = new();

    public static SchemaDoc Run(string dll, string build)
    {
        var resolver = new DefaultAssemblyResolver();
        resolver.AddSearchDirectory(Path.GetDirectoryName(Path.GetFullPath(dll))!);
        using var module = ModuleDefinition.ReadModule(dll, new ReaderParameters { AssemblyResolver = resolver });
        var x = new Extractor();
        foreach (var t in module.GetTypes())
        {
            if (t.IsInterface) continue;
            if (t.Interfaces.Any(i => i.InterfaceType.FullName == IProto)) x._messages[t.FullName] = t;
            else if (CodecTarget(t) is { } target) x._codecs[target.FullName] = t;
        }
        var messages = x._messages.Values.Select(t => x.Message(t, t.FullName, t.IsValueType ? "struct" : "class", null))
            .Concat(x._codecs.Select(c => x.Message(c.Value, c.Key, "external", c.Value.FullName)))            .ToList();
        var sha = Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(dll))).ToLowerInvariant();
        return new SchemaDoc(build, Path.GetFileName(dll), sha, messages, x._enums.Values.ToList(), x._wrappers.Values.ToList()).Sorted();
    }

    /// <summary>A static `XSerialized` class whose Serialize(BufferStream, T) writes a foreign value type T.</summary>
    private static TypeReference? CodecTarget(TypeDefinition t) =>
        t.IsClass && !t.IsValueType && t.Methods.FirstOrDefault(m => m.IsStatic && m.Name == "Serialize" && m.Parameters.Count == 2
            && m.Parameters[0].ParameterType.Name == Il.BufferStream) is { } s && s.Parameters[1].ParameterType.FullName != t.FullName
            ? s.Parameters[1].ParameterType
            : null;

    private MessageDef Message(TypeDefinition t, string owner, string kind, string? codec)
    {
        var decode = DecodeScanner.Scan(Method(t, "Deserialize", 3, owner), owner);
        var serBlocks = EncodeScanner.Scan(Method(t, "Serialize", 2, owner), owner);
        var deltaBlocks = EncodeScanner.Scan(Method(t, "SerializeDelta", 3, owner), owner);
        if (!serBlocks.Select(b => b.Field).SequenceEqual(deltaBlocks.Select(b => b.Field)))
            throw new ShapeException($"{owner}: Serialize and SerializeDelta write fields in different orders");
        var writeOrder = serBlocks.Select((b, i) => (b.Field, i)).ToDictionary(p => p.Field, p => p.i);
        var ser = serBlocks.ToDictionary(b => b.Field);
        var delta = deltaBlocks.ToDictionary(b => b.Field);
        var defaults = decode.Arms.Where(a => a.FieldNo == null).ToList();
        if (defaults.Count != 1 || !defaults[0].Skips || !defaults[0].Repeated)
            throw new ShapeException($"{owner}: expected exactly one repeated default skip arm, got {defaults.Count}");

        var fields = new List<FieldDef>();
        foreach (var group in decode.Arms.Where(a => a.FieldNo != null).GroupBy(a => a.FieldNo!.Value))
        {
            var reads = group.Where(a => !a.Skips).ToList();
            var skipArms = group.Where(a => a.Skips).ToList();
            if (reads.Count != 1) throw new ShapeException($"{owner}: field {group.Key} has {reads.Count} read arms");
            var arm = reads[0];
            var f = arm.Target ?? throw new ShapeException($"{owner}: field {group.Key} reads into no field");
            var name = f.Name;
            if (!ser.Remove(name, out var s) || !delta.Remove(name, out var d))
                throw new ShapeException($"{owner}.{name}: decoded but not written by Serialize and SerializeDelta");
            var field = Field(owner, group.Key, arm, skipArms, f, s, d);
            if (decode.Resets.Remove(name, out var def))
            {
                var zero = def is "0" or "null" or "zero";
                if (!zero && (field.Repeated || field.Ser == "nonDefault" && !s.GuardConsts.Contains(def)))
                    throw new ShapeException($"{owner}.{name}: decode default {def} is not what Serialize compares against");
                field = field with { Default = def };
            }
            fields.Add(field);
        }
        if (ser.Count + delta.Count + decode.Resets.Count > 0)
            throw new ShapeException($"{owner}: written or reset but never decoded: {string.Join(", ", ser.Keys.Concat(delta.Keys).Concat(decode.Resets.Keys).Distinct())}");
        var byWrite = fields.OrderBy(f => writeOrder[f.Name]).Select(f => f.No);
        if (!byWrite.SequenceEqual(fields.Select(f => f.No).Order()))
            fields = fields.Select(f => f with { Emit = writeOrder[f.Name] }).ToList();
        return new MessageDef(owner, kind, codec, fields);
    }

    private FieldDef Field(string owner, int no, DecodeArm arm, List<DecodeArm> skipArms, Member f, EncodeBlock s, EncodeBlock d)
    {
        var where = $"{owner}.{f.Name}";
        var repeated = DecoderTypes.IsList(f.FieldType);
        if (arm.Repeated != repeated || arm.ConsumesRepeated != repeated || s.InLoop != repeated || d.InLoop != repeated)
            throw new ShapeException($"{where}: repeated-ness disagrees between field type, decode and encode");
        var elem = repeated ? ((GenericInstanceType)f.FieldType).GenericArguments[0] : f.FieldType;
        var (type, reference, wrapper) = DecoderTypes.Map(elem, arm, where, this);
        var wire = DecoderTypes.WireOf(type);

        // Keys < 16 fit the first-byte switch and get a skip arm for a wrong wire type; larger keys
        // are matched on key.Field and read only when the wire type matches (otherwise nothing is consumed).
        if (no < 16 ? skipArms.Count != 1 || skipArms[0].Repeated != repeated || arm.WireCheck != null
                    : skipArms.Count != 0 || arm.WireCheck != wire)
            throw new ShapeException($"{where}: arm layout does not match field number {no}");
        if (s.Key() != (no, wire) || d.Key() != (no, wire))
            throw new ShapeException($"{where}: tag bytes {string.Join(",", s.TagBytes)} disagree with decoded field {no} wire {wire}");
        if (s.Reserve != d.Reserve || (s.Reserve != null) != (type == "message"))
            throw new ShapeException($"{where}: length reserve {s.Reserve}/{d.Reserve} unexpected for {type}");

        var required = s.Guard == "required";
        if (required != (d.Guard == "required") || required && repeated)
            throw new ShapeException($"{where}: required disagrees between Serialize and SerializeDelta");
        string Presence(EncodeBlock b) => repeated ? "each" : required ? "always" : b.Guard;
        return new FieldDef(no, f.Name, type, reference, wrapper, wire, repeated, required, Presence(s), Presence(d), s.Reserve, d.DeltaPrev, Default: null);
    }

    private static MethodDefinition Method(TypeDefinition t, string name, int arity, string owner) =>
        t.Methods.SingleOrDefault(m => m.IsStatic && m.Name == name && m.Parameters.Count == arity
            && m.Parameters[0].ParameterType.Name == Il.BufferStream && m.Parameters[1].ParameterType.GetElementType().FullName == owner)
        ?? throw new ShapeException($"{owner}: no static {name}/{arity}");

    public bool IsMessage(string name) => _messages.ContainsKey(name);
    public bool HasCodec(string name, string codec) => _codecs.TryGetValue(name, out var c) && c.FullName == codec;

    public void AddEnum(TypeDefinition e)
    {
        if (_enums.ContainsKey(e.FullName)) return;
        var underlying = e.Fields.Single(f => !f.IsStatic).FieldType;
        var values = e.Fields.Where(f => f.IsStatic && f.HasConstant)
            .Select(f => new EnumValue(f.Name, Convert.ToInt64(f.Constant))).ToList();
        _enums[e.FullName] = new EnumDef(e.FullName, DecoderTypes.ScalarOf(underlying.FullName, e.FullName), values);
    }

    public void AddWrapper(TypeDefinition w, string field) => _wrappers.TryAdd(w.FullName, new WrapperDef(w.FullName, field));
}
