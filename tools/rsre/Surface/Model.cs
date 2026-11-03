using System.Text.Json.Serialization;

namespace Rsre.Surface;

/// <summary>surface.json (docs/design/BOTFARM.md § surface.json). Optional fields are omitted when unset.</summary>
internal sealed record SurfaceFile(
    [property: JsonPropertyName("build")] long Build,
    [property: JsonPropertyName("summary")] Summary Summary,
    [property: JsonPropertyName("messages")] List<MessageEntry> Messages,
    [property: JsonPropertyName("rpcs")] List<RpcEntry> Rpcs,
    [property: JsonPropertyName("console")] List<ConsoleEntry> Console);

internal sealed record Arg(
    [property: JsonPropertyName("read")] string Read,
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("dynamic")] bool? Dynamic,
    [property: JsonPropertyName("guarded")] bool? Guarded,
    [property: JsonPropertyName("proto")] string? Proto,
    [property: JsonPropertyName("via")] string? Via)
{
    public static List<Arg> From(IEnumerable<ReadOp> ops) =>
        ops.Select(o => new Arg(o.Read, o.Name, o.Dynamic ? true : null, o.Guarded ? true : null, o.Proto, o.Via)).ToList();
}

internal sealed record RpcEntry(
    [property: JsonPropertyName("type")] string Type,
    [property: JsonPropertyName("method")] string Method,
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("id")] uint Id,
    [property: JsonPropertyName("guards")] List<List<object>> Guards,
    [property: JsonPropertyName("args")] List<Arg> Args,
    [property: JsonPropertyName("proto")] string? Proto,
    [property: JsonPropertyName("async")] bool? Async)
{
    [JsonIgnore] public bool Static => Args.All(a => a.Dynamic != true);
}

internal sealed record ConsoleEntry(
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("admin")] bool Admin,
    [property: JsonPropertyName("var")] bool Var,
    [property: JsonPropertyName("args")] List<string> Args,
    [property: JsonPropertyName("dynamic")] bool? Dynamic,
    [property: JsonPropertyName("method")] string? Method,
    [property: JsonPropertyName("global")] bool? Global);

internal sealed record MessageEntry(
    [property: JsonPropertyName("type")] string Type,
    [property: JsonPropertyName("id")] int Id,
    [property: JsonPropertyName("wire")] int Wire,
    [property: JsonPropertyName("handler")] string Handler,
    [property: JsonPropertyName("args")] List<Arg> Args,
    [property: JsonPropertyName("proto")] string? Proto);

internal sealed record Summary(
    [property: JsonPropertyName("messages")] int Messages,
    [property: JsonPropertyName("rpcs")] int Rpcs,
    [property: JsonPropertyName("rpcs_static")] int RpcsStatic,
    [property: JsonPropertyName("rpcs_static_pct")] double RpcsStaticPct,
    [property: JsonPropertyName("rpcs_no_args")] int RpcsNoArgs,
    [property: JsonPropertyName("rpcs_proto")] int RpcsProto,
    [property: JsonPropertyName("console")] int Console,
    [property: JsonPropertyName("console_user")] int ConsoleUser,
    [property: JsonPropertyName("console_vars")] int ConsoleVars,
    [property: JsonPropertyName("console_dynamic")] int ConsoleDynamic);
