using System;
using System.Collections.Generic;
using System.Linq;

/// Item definitions as data: RsfHost fills ItemManager's lists from truth items.json at boot
/// (RsfHost/TruthData.cs). No items exist yet (Item/ItemContainer still throw).
public partial class ItemDefinition
{
    public int itemid { get; set; }
    public string shortname { get; set; }
    public Translate.Phrase displayName { get; set; }
    public Translate.Phrase displayDescription { get; set; }
    public ItemCategory category { get; set; }
    public int stackable { get; set; }
    public int maxDraggable { get; set; }
    public bool hidden { get; set; }
    public ItemDefinition.Flag flags { get; set; }
}

public static partial class Translate
{
    public partial class Phrase
    {
        public string english { get => _english; set => _english = value; }
        public virtual string translated => english;
        public bool IsValid() => !string.IsNullOrEmpty(token);
        public bool IsEmpty() => string.IsNullOrEmpty(english);
    }
}

public partial class ItemManager
{
    public static ItemDefinition FindItemDefinition(int itemID) =>
        itemDictionary != null && itemDictionary.TryGetValue(itemID, out var d) ? d : null;

    public static ItemDefinition FindItemDefinition(string shortName) =>
        itemDictionaryByName != null && itemDictionaryByName.TryGetValue(shortName ?? "", out var d) ? d : null;

    public static ItemDefinition FindDefinitionByPartialName(string strName) =>
        FindItemDefinition(strName) ?? itemList?.FirstOrDefault(d => d.shortname.Contains(strName, StringComparison.OrdinalIgnoreCase));

    public static List<ItemDefinition> GetItemDefinitions() => itemList ??= new List<ItemDefinition>();
    // TODO: blueprints from truth blueprints.json (ItemBlueprint is a MonoBehaviour proxy).
    public static List<ItemBlueprint> GetBlueprints() => bpList ??= new List<ItemBlueprint>();
}

public partial class StringPool
{
    public static string Get(uint i) => toString != null && toString.TryGetValue(i, out var s) ? s : "";
    public static bool TryGet(uint i, out string str) { str = Get(i); return str.Length > 0; }
    public static uint Get(string str) => toNumber != null && toNumber.TryGetValue(str ?? "", out var n) ? n : 0u;
}
