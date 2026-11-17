namespace WebSocketSharp
{
    /// websocket-sharp's string extensions plugins bind to with `using WebSocketSharp;` (GUIShop,
    /// ServerArmour, XPerience): upstream Oxide.References merges websocket-sharp, the stand-in only
    /// carries its closure types.
    public static partial class Ext
    {
        public static bool IsNullOrEmpty(this string value) => value == null || value.Length == 0;
    }
}
