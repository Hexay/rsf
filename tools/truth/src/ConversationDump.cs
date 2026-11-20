using System.Collections.Generic;
using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// conversations.json: every manifest NPCTalking prefab's <c>conversations</c> (by asset name, in
    /// array order: <c>GetConversationFor</c> picks by index) and each ConversationData's graph as
    /// the server walks it: entry point, speech nodes (index = the client's node index) with their
    /// responses and conditions, control nodes (branches, action events). No text: phrases are the
    /// client's. Node arrays are <c>[SerializeReference]</c>, so each node carries its <c>$type</c>.
    /// </summary>
    internal static class ConversationDump
    {
        public static void Conversations(Out o)
        {
            var providers = new List<object>();
            var graphs = new SortedDictionary<string, object>(System.StringComparer.Ordinal);
            foreach (var path in GameManifest.Current.entities.OrderBy(p => p, System.StringComparer.Ordinal))
            {
                var go = GameManager.server.FindPrefab(path);
                var npc = go != null ? go.GetComponent<NPCTalking>() : null;
                if (npc == null) continue;
                var names = new List<object>();
                foreach (var c in npc.conversations ?? new ConversationData[0])
                {
                    names.Add(c != null ? c.name : null);
                    if (c != null && !graphs.ContainsKey(c.name)) graphs[c.name] = Graph(c);
                }
                providers.Add(new SortedDictionary<string, object>
                {
                    ["prefab"] = path.ToLowerInvariant(),
                    ["type"] = npc.GetType().Name,
                    ["conversations"] = names,
                });
            }
            var root = Out.Obj();
            root["providers"] = providers;
            root["conversations"] = graphs;
            o.Write("conversations.json", root, graphs.Count);
        }

        private static object Graph(ConversationData c) => new SortedDictionary<string, object>
        {
            ["shortname"] = c.shortname,
            ["canBeCancelled"] = c.canBeCancelled,
            ["entryPoint"] = c.entryPoint == null ? null : new SortedDictionary<string, object>
            {
                ["guid"] = c.entryPoint.Guid,
                ["resultingNode"] = c.entryPoint.resultingNode,
            },
            ["speechNodes"] = (c.speechNodes ?? new ConversationData.AbstractSpeechNodeData[0]).Select(Speech).ToList(),
            ["controlNodes"] = (c.controlNodes ?? new ConversationData.AbstractConversationNodeData[0]).Select(Control).ToList(),
        };

        private static object Speech(ConversationData.AbstractSpeechNodeData n)
        {
            if (n == null) return null;
            var d = new SortedDictionary<string, object>
            {
                ["$type"] = n.GetType().Name,
                ["guid"] = n.Guid,
                ["responses"] = (n.responses ?? new ConversationData.ResponseNode[0]).Select(Response).ToList(),
            };
            if (n is ConversationData.SpeechNodeData s) d["shortname"] = s.shortname;
            return d;
        }

        private static object Response(ConversationData.ResponseNode r) => r == null ? null : new SortedDictionary<string, object>
        {
            ["actionType"] = r.actionType.ToString(),
            ["actionString"] = r.actionString,
            ["actionMission"] = r.actionMission != null ? (object)r.actionMission.shortname : null,
            ["resultingSpeechNode"] = r.resultingSpeechNode,
            ["conditions"] = (r.conditions ?? new ConversationData.ConversationCondition[0]).Select(Condition).ToList(),
        };

        private static object Condition(ConversationData.ConversationCondition c) => c == null ? null : new SortedDictionary<string, object>
        {
            ["conditionType"] = (int)c.conditionType,
            ["conditionAmount"] = c.conditionAmount,
            ["conditionString"] = c.conditionString,
            ["conditionMission"] = c.conditionMission != null ? (object)c.conditionMission.id : null,
            ["inverse"] = c.inverse,
            ["failedSpeechNode"] = c.failedSpeechNode,
        };

        private static object Control(ConversationData.AbstractConversationNodeData n)
        {
            if (n == null) return null;
            var d = new SortedDictionary<string, object> { ["$type"] = n.GetType().Name, ["guid"] = n.Guid };
            switch (n)
            {
                case ConversationData.BranchNodeData b:
                    d["condition"] = Condition(b.condition);
                    d["trueResultingNode"] = b.trueResultingNode;
                    d["falseResultingNode"] = b.falseResultingNode;
                    break;
                case ConversationData.AbstractActionEventNodeData a:
                    d["resultingNode"] = a.resultingNode;
                    break;
            }
            return d;
        }
    }
}
