using System.Buffers.Binary;

namespace Rsre.Surface;

internal enum Fit { Exact, Short, Trailing, Opaque }

/// <summary>Replays an <c>args</c> sequence over a recorded payload (NetRead's wire format: little-endian, u32-length strings).</summary>
internal static class Payload
{
    private static readonly Dictionary<string, int> Fixed = new()
    {
        ["Int8"] = 1, ["UInt8"] = 1, ["Bool"] = 1, ["Bit"] = 1, ["PacketID"] = 1, ["Int16"] = 2, ["UInt16"] = 2,
        ["Int32"] = 4, ["UInt32"] = 4, ["Float"] = 4, ["GroupID"] = 4, ["Color32"] = 4, ["Int64"] = 8, ["UInt64"] = 8,
        ["Double"] = 8, ["EntityID"] = 8, ["ItemID"] = 8, ["ItemContainerID"] = 8, ["Vector3"] = 12,
        ["Quaternion"] = 16, ["Color"] = 16, ["Ray"] = 24,
    };

    private static readonly HashSet<string> Sized = new()
    {
        "String", "StringMultiLine", "StringRaw", "BytesWithSize", "BytesSegmentWithSize", "TemporaryBytesWithSize",
    };

    /// <summary>
    /// Static reads must fit; dynamic ones are taken once each while they fit (optional trailing
    /// reads). An unresolved helper (<c>"?"</c>) makes the rest opaque.
    /// </summary>
    public static (Fit Fit, int Used) Match(IReadOnlyList<Arg> args, ReadOnlySpan<byte> data)
    {
        var pos = 0;
        foreach (var a in args)
        {
            if (a.Read == "?") return (Fit.Opaque, pos);
            var used = Read(a.Read, data[pos..]);
            if (used < 0)
            {
                if (a.Dynamic == true) break;
                return (Fit.Short, pos);
            }
            pos += used;
        }
        return (pos == data.Length ? Fit.Exact : Fit.Trailing, pos);
    }

    /// <summary>Bytes one read consumes, or -1 when the payload is too short.</summary>
    private static int Read(string read, ReadOnlySpan<byte> d)
    {
        if (Fixed.TryGetValue(read, out var size)) return d.Length >= size ? size : -1;
        if (Sized.Contains(read))
        {
            if (d.Length < 4) return -1;
            var len = BinaryPrimitives.ReadUInt32LittleEndian(d);
            return len <= (uint)(d.Length - 4) ? 4 + (int)len : -1;
        }
        return read switch
        {
            "VarUInt32" => Varint(d, out _),
            "Proto" => Proto(d),
            _ => -1,
        };
    }

    /// <summary>Generated <c>Deserialize(stream)</c>: fields until a 0 byte (consumed) or the end of the stream.</summary>
    private static int Proto(ReadOnlySpan<byte> d)
    {
        var pos = 0;
        while (pos < d.Length)
        {
            if (d[pos] == 0) return pos + 1;
            var k = Varint(d[pos..], out var key);
            if (k < 0) return -1;
            pos += k;
            int field;
            switch (key & 7)
            {
                case 0: field = Varint(d[pos..], out _); break;
                case 1: field = d.Length - pos >= 8 ? 8 : -1; break;
                case 5: field = d.Length - pos >= 4 ? 4 : -1; break;
                case 2:
                    var l = Varint(d[pos..], out var len);
                    field = l < 0 || len > (ulong)(d.Length - pos - l) ? -1 : l + (int)len;
                    break;
                default: return -1;
            }
            if (field < 0) return -1;
            pos += field;
        }
        return pos;
    }

    private static int Varint(ReadOnlySpan<byte> d, out ulong value)
    {
        value = 0;
        for (var i = 0; i < d.Length && i < 10; i++)
        {
            value |= (ulong)(d[i] & 0x7f) << (7 * i);
            if ((d[i] & 0x80) == 0) return i + 1;
        }
        return -1;
    }
}
