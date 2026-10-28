// Stand-ins for NetRead and handler shapes, walked by SurfaceTests.
#pragma warning disable CS0649

namespace Network
{
    public class NetRead
    {
        public int Unread => 0;
        public int Int32() => 0;
        public uint UInt32() => 0;
        public ushort UInt16() => 0;
        public ulong UInt64() => 0;
        public float Float() => 0;
        public ulong EntityID() => 0;
    }
}

public class SurfaceFixture
{
    public static bool Closed;
    public int Stored;

    private static void Use(params object[] values) => System.GC.KeepAlive(values);

    public void Straight(Network.NetRead r)
    {
        var a = r.Int32();
        var b = r.Float();
        Use(a, b);
    }

    public void GuardExit(Network.NetRead r)
    {
        if (Closed) return;
        Stored = r.Int32();
        Use(r.UInt32());
    }

    public void OptionalTrailing(Network.NetRead r)
    {
        var a = r.Int32();
        var b = r.Unread > 0 ? r.UInt64() : 0;
        Use(a, b);
    }

    public void Loop(Network.NetRead r)
    {
        int n = r.UInt16();
        for (var i = 0; i < n; i++) Use(r.EntityID());
    }

    public void ViaHelper(Network.NetRead r)
    {
        var a = r.Int32();
        Helper(r);
        Use(a);
    }

    private static void Helper(Network.NetRead r) => Use(r.Float());
}
