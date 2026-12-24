using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace Rsf.Tap
{
    /// <summary>
    /// An `rsf.call` RPCMessage argument, `<player>[|s:<string>|i:<int>|u:<uint>|f:<float>|b:<bool>|I:<item>]`:
    /// sent by the tagged player, its body the typed values in order in NetWrite's layout
    /// (little-endian; a string is a u32 byte count + UTF-8; an item, as `Scenario.FindItem` names it, its uid, 0 when
    /// there is none). Ours: `scenario::rpc_arg` (no `I:`).
    /// </summary>
    internal static class ScenarioRpcBody
    {
        public static BaseEntity.RPCMessage Message(string token)
        {
            var parts = token.Split('|');
            var p = Scenario.Find(parts[0]) as BasePlayer;
            var msg = new BaseEntity.RPCMessage { connection = p?.net?.connection, player = p };
            if (parts.Length > 1) msg.read = ScenarioTalk.Read(Body(parts));
            return msg;
        }

        private static byte[] Body(string[] parts)
        {
            var body = new List<byte>();
            for (var i = 1; i < parts.Length; i++)
            {
                var v = parts[i].Length >= 2 && parts[i][1] == ':' ? parts[i].Substring(2) : parts[i];
                switch (parts[i][0])
                {
                    case 's':
                        var b = Encoding.UTF8.GetBytes(v);
                        body.AddRange(BitConverter.GetBytes((uint)b.Length));
                        body.AddRange(b);
                        break;
                    case 'i': body.AddRange(BitConverter.GetBytes(int.Parse(v, CultureInfo.InvariantCulture))); break;
                    case 'u': body.AddRange(BitConverter.GetBytes(uint.Parse(v, CultureInfo.InvariantCulture))); break;
                    case 'f': body.AddRange(BitConverter.GetBytes(float.Parse(v, CultureInfo.InvariantCulture))); break;
                    case 'b': body.Add(v == "1" || v.Equals("true", StringComparison.OrdinalIgnoreCase) ? (byte)1 : (byte)0); break;
                    case 'I': body.AddRange(BitConverter.GetBytes(Scenario.FindItem(v)?.uid.Value ?? 0UL)); break;
                    default: throw new ArgumentException("rpc body field " + parts[i]);
                }
            }
            return body.ToArray();
        }
    }
}
